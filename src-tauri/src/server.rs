//! HTTP/HTTPS WebDAV server: axum routing, authentication, mount dispatch,
//! streaming request handling, stats and lifecycle control.

use crate::auth::{find_user, verify_password, LockoutTracker};
use crate::config::{Config, MountConfig, UserConfig};
use crate::filesystem::{DavCreds, GuardedMountFs, PathLocks};
use crate::logstore::{LogEntry, LogStore};
use crate::rules::{self, CompiledRule, IpFilter};
use axum::body::Body as AxumBody;
use axum::extract::{ConnectInfo, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Request, Response, StatusCode};
use axum::Router;
use base64::prelude::BASE64_STANDARD;
use base64::Engine;
use dav_server::davpath::DavPath;
use dav_server::localfs::LocalFs;
use dav_server::memls::MemLs;
use dav_server::{DavHandler, DavOptionHide};
use futures_util::StreamExt;
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

// ---------------------------------------------------------------------------
// Statistics
// ---------------------------------------------------------------------------

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ActivityPoint {
    pub bucket_epoch: i64,
    pub label: String,
    pub reads: u64,
    pub writes: u64,
    pub errors: u64,
}

#[derive(Clone, Debug, Default)]
pub struct ByteBucket {
    pub epoch_sec: i64,
    pub read_bytes: u64,
    pub write_bytes: u64,
}

#[derive(Default)]
pub struct Stats {
    pub total_requests: AtomicU64,
    pub read_requests: AtomicU64,
    pub write_requests: AtomicU64,
    pub error_requests: AtomicU64,
    pub auth_failures: AtomicU64,
    pub bytes_read: AtomicU64,
    pub bytes_written: AtomicU64,
    pub byte_buckets: Mutex<VecDeque<ByteBucket>>,
    pub history: Mutex<VecDeque<ActivityPoint>>,
    pub mount_hits: Mutex<HashMap<String, u64>>,
}

impl Stats {
    pub fn record_bytes(&self, is_write: bool, len: u64) {
        if len == 0 {
            return;
        }
        if is_write {
            self.bytes_written.fetch_add(len, Ordering::Relaxed);
        } else {
            self.bytes_read.fetch_add(len, Ordering::Relaxed);
        }
        let sec = chrono::Utc::now().timestamp();
        let mut buckets = self.byte_buckets.lock().unwrap();
        if let Some(last) = buckets.back_mut() {
            if last.epoch_sec == sec {
                if is_write {
                    last.write_bytes += len;
                } else {
                    last.read_bytes += len;
                }
                return;
            }
        }
        while buckets.len() >= 10 {
            buckets.pop_front();
        }
        buckets.push_back(ByteBucket {
            epoch_sec: sec,
            read_bytes: if is_write { 0 } else { len },
            write_bytes: if is_write { len } else { 0 },
        });
    }

    /// Average read/write speed in bytes/sec over the last 3 seconds.
    pub fn current_speeds(&self) -> (u64, u64) {
        let now = chrono::Utc::now().timestamp();
        let buckets = self.byte_buckets.lock().unwrap();
        let mut r = 0u64;
        let mut w = 0u64;
        for b in buckets.iter() {
            if now - b.epoch_sec >= 0 && now - b.epoch_sec < 3 {
                r = r.saturating_add(b.read_bytes);
                w = w.saturating_add(b.write_bytes);
            }
        }
        (r / 3, w / 3)
    }
    pub fn record_bucket(&self, is_read: bool, is_write: bool, is_error: bool) {
        let now = chrono::Local::now();
        let bucket = now.timestamp() / 5;
        let label = now.format("%H:%M:%S").to_string();
        let mut hist = self.history.lock().unwrap();
        if let Some(last) = hist.back_mut() {
            if last.bucket_epoch == bucket {
                if is_read {
                    last.reads += 1;
                }
                if is_write {
                    last.writes += 1;
                }
                if is_error {
                    last.errors += 1;
                }
                return;
            }
        }
        if hist.len() >= 24 {
            hist.pop_front();
        }
        hist.push_back(ActivityPoint {
            bucket_epoch: bucket,
            label,
            reads: u64::from(is_read),
            writes: u64::from(is_write),
            errors: u64::from(is_error),
        });
    }

    pub fn snapshot_history(&self) -> Vec<ActivityPoint> {
        let now_ts = chrono::Local::now().timestamp();
        let current_bucket = now_ts / 5;
        let hist = self.history.lock().unwrap();
        let by_bucket: HashMap<i64, &ActivityPoint> =
            hist.iter().map(|p| (p.bucket_epoch, p)).collect();
        let mut out = Vec::with_capacity(24);
        for offset in (0..24).rev() {
            let b = current_bucket - offset;
            if let Some(existing) = by_bucket.get(&b) {
                out.push((*existing).clone());
            } else {
                let ts = b * 5;
                let label = chrono::DateTime::from_timestamp(ts, 0)
                    .map(|dt| dt.with_timezone(&chrono::Local).format("%H:%M:%S").to_string())
                    .unwrap_or_default();
                out.push(ActivityPoint {
                    bucket_epoch: b,
                    label,
                    reads: 0,
                    writes: 0,
                    errors: 0,
                });
            }
        }
        out
    }

    pub fn record_mount_hit(&self, mount_id: &str) {
        let mut hits = self.mount_hits.lock().unwrap();
        *hits.entry(mount_id.to_string()).or_insert(0) += 1;
    }

    pub fn snapshot_mount_hits(&self) -> HashMap<String, u64> {
        self.mount_hits.lock().unwrap().clone()
    }
}

// ---------------------------------------------------------------------------
// Live configuration snapshot
// ---------------------------------------------------------------------------

pub struct LiveSnapshot {
    pub config: Config,
    pub rules: Arc<Vec<CompiledRule>>,
    pub ip_filter: IpFilter,
}

impl LiveSnapshot {
    pub fn from_config(config: Config) -> Self {
        let rules = Arc::new(rules::compile_rules(&config.ext_rules));
        let ip_filter = IpFilter::from_settings(&config.server);
        Self {
            config,
            rules,
            ip_filter,
        }
    }
}

/// State shared between the Tauri app layer and the HTTP server task.
pub struct ServerShared {
    /// Always holds the latest saved configuration.
    pub live: Arc<RwLock<Arc<LiveSnapshot>>>,
    pub logstore: Arc<LogStore>,
    pub lockout: Arc<Mutex<LockoutTracker>>,
    pub locks: Arc<PathLocks>,
    pub stats: Arc<Stats>,
    pub mem_ls: MemLs,
}

impl ServerShared {
    pub fn new(live: Arc<RwLock<Arc<LiveSnapshot>>>, logstore: Arc<LogStore>) -> Self {
        Self {
            live,
            logstore,
            lockout: Arc::new(Mutex::new(LockoutTracker::new())),
            locks: Arc::new(PathLocks::new(256)),
            stats: Arc::new(Stats::default()),
            mem_ls: *MemLs::new(),
        }
    }

    pub fn snapshot(&self) -> Arc<LiveSnapshot> {
        self.live.read().unwrap().clone()
    }
}

// ---------------------------------------------------------------------------
// Axum application
// ---------------------------------------------------------------------------

pub fn build_router(shared: Arc<ServerShared>) -> Router {
    Router::new()
        .fallback(handle_request)
        .with_state(shared)
}

const AUTH_CHALLENGE: &str = "Basic realm=\"WebDAV\", charset=\"UTF-8\"";

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn text_response(status: StatusCode, msg: &str, extra: &[(&str, String)]) -> Response<AxumBody> {
    let mut resp = Response::new(AxumBody::from(msg.to_string()));
    *resp.status_mut() = status;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    for (k, v) in extra {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            resp.headers_mut().insert(name, value);
        }
    }
    resp.headers_mut()
        .insert("MS-Author-Via", HeaderValue::from_static("DAV"));
    resp
}

fn unauthorized(msg: &str, locked_seconds: Option<u64>) -> Response<AxumBody> {
    if let Some(secs) = locked_seconds {
        return text_response(
            StatusCode::TOO_MANY_REQUESTS,
            msg,
            &[
                ("WWW-Authenticate", AUTH_CHALLENGE.to_string()),
                ("Retry-After", secs.to_string()),
            ],
        );
    }
    text_response(
        StatusCode::UNAUTHORIZED,
        msg,
        &[("WWW-Authenticate", AUTH_CHALLENGE.to_string())],
    )
}

#[allow(clippy::too_many_arguments)]
fn record_access(
    shared: &ServerShared,
    ip: &str,
    username: &str,
    method: &str,
    path: &str,
    status: u16,
    started: Instant,
    message: &str,
    mount_id: Option<&str>,
) {
    let duration_ms = started.elapsed().as_millis() as u64;
    shared.stats.total_requests.fetch_add(1, Ordering::Relaxed);
    let mut is_read = false;
    let mut is_write = false;
    match method {
        "GET" | "HEAD" | "PROPFIND" | "OPTIONS" => {
            shared.stats.read_requests.fetch_add(1, Ordering::Relaxed);
            is_read = true;
        }
        "PUT" | "DELETE" | "MKCOL" | "MOVE" | "COPY" | "PROPPATCH" | "LOCK" | "UNLOCK"
        | "POST" | "PATCH" => {
            shared.stats.write_requests.fetch_add(1, Ordering::Relaxed);
            is_write = true;
        }
        _ => {}
    }
    let is_error = status >= 400;
    if is_error {
        shared.stats.error_requests.fetch_add(1, Ordering::Relaxed);
    }
    shared.stats.record_bucket(is_read, is_write, is_error);
    if let Some(mid) = mount_id {
        shared.stats.record_mount_hit(mid);
    }
    let level = if status >= 500 {
        "ERROR"
    } else if status >= 400 {
        "WARN"
    } else {
        "INFO"
    };
    let entry = LogEntry {
        time: crate::config::now_string(),
        level: level.to_string(),
        client_ip: ip.to_string(),
        username: username.to_string(),
        method: method.to_string(),
        path: path.to_string(),
        status,
        duration_ms,
        message: message.to_string(),
        kind: "access".to_string(),
    };
    shared.logstore.push(entry);
}

fn extract_basic(headers: &HeaderMap) -> Option<Result<(String, String), ()>> {
    let value = headers.get(header::AUTHORIZATION)?;
    let Ok(text) = value.to_str() else {
        return Some(Err(()));
    };
    let trimmed = text.trim();
    let Some((scheme, rest)) = trimmed.split_once(' ') else {
        return Some(Err(()));
    };
    if !scheme.eq_ignore_ascii_case("basic") {
        return Some(Err(()));
    }
    let decoded = match BASE64_STANDARD.decode(rest.trim()) {
        Ok(d) => d,
        Err(_) => return Some(Err(())),
    };
    let Ok(utf8) = String::from_utf8(decoded) else {
        return Some(Err(()));
    };
    match utf8.split_once(':') {
        Some((u, p)) => Some(Ok((u.to_string(), p.to_string()))),
        None => Some(Err(())),
    }
}

fn root_html_page(mounts: &[&MountConfig]) -> String {
    let mut items = String::new();
    for m in mounts.iter().copied() {
        let href = format!("{}/", m.url_path);
        let badge = if m.read_only { "只读" } else { "读写" };
        items.push_str(&format!(
            "<li><a href=\"{}\"><span class=\"path\">{}</span><span class=\"meta\"><span class=\"name\">{}</span><span class=\"badge\">{}</span></span></a></li>",
            html_escape(&href),
            html_escape(&m.url_path),
            html_escape(if m.name.is_empty() { "共享目录" } else { &m.name }),
            badge,
        ));
    }
    if items.is_empty() {
        items.push_str("<li class=\"empty\">暂无可访问的挂载点</li>");
    }
    format!(
        "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<title>WebDAV Studio</title>\
<style>:root{{color-scheme:light dark}}*{{box-sizing:border-box}}body{{font-family:\"Segoe UI\",\"Microsoft YaHei UI\",system-ui,sans-serif;margin:0;padding:48px 24px;color:#0f172a;background:#f7f9fc}}\
.wrap{{max-width:680px;margin:0 auto}}.eyebrow{{font:500 12px/1 ui-monospace,monospace;letter-spacing:.12em;color:#2563eb;text-transform:uppercase;margin-bottom:10px}}\
h1{{font-size:28px;font-weight:600;letter-spacing:-.02em;margin:0 0 8px}}p{{color:#64748b;font-size:14px;margin:0 0 28px}}\
ul{{list-style:none;padding:0;margin:0;display:flex;flex-direction:column;gap:10px}}\
li a{{display:flex;align-items:center;justify-content:space-between;gap:16px;background:#fff;border:1px solid rgba(15,23,42,.08);border-radius:14px;padding:16px 20px;text-decoration:none;color:inherit;transition:border-color .15s,transform .15s,box-shadow .15s}}\
li a:hover{{border-color:#2563eb;transform:translateY(-1px);box-shadow:0 8px 24px -12px rgba(37,99,235,.22)}}\
.path{{font:600 15px/1.4 ui-monospace,monospace;color:#2563eb}}.meta{{display:flex;align-items:center;gap:10px}}\
.name{{color:#475569;font-size:13px}}.badge{{font-size:12px;padding:2px 8px;border-radius:999px;background:#eff6ff;color:#1d4ed8}}\
.empty{{background:#fff;border:1px dashed rgba(15,23,42,.15);border-radius:14px;padding:28px;text-align:center;color:#94a3b8;font-size:14px}}\
@media(prefers-color-scheme:dark){{body{{background:#0b0f17;color:#e2e8f0}}li a,.empty{{background:#121826;border-color:rgba(255,255,255,.08)}}.path{{color:#60a5fa}}.name{{color:#94a3b8}}.badge{{background:rgba(59,130,246,.15);color:#93c5fd}}}}</style></head>\
<body><div class=\"wrap\"><div class=\"eyebrow\">WEBDAV SERVICE</div><h1>共享目录索引</h1><p>当前账号可访问的 WebDAV 挂载点如下，建议使用支持 WebDAV 的客户端挂载。</p><ul>{}</ul></div></body></html>",
        items
    )
}

fn root_propfind_xml(mounts: &[&MountConfig]) -> String {
    let mut body = String::new();
    for m in mounts.iter().copied() {
        let href = format!("{}/", m.url_path);
        body.push_str(&format!(
            "<D:response><D:href>{}</D:href><D:propstat><D:prop>\
<D:resourcetype><D:collection/></D:resourcetype>\
<D:displayname>{}</D:displayname>\
</D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>",
            html_escape(&href),
            html_escape(&m.name),
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
<D:multistatus xmlns:D=\"DAV:\">{}</D:multistatus>",
        body
    )
}

async fn handle_request(
    State(shared): State<Arc<ServerShared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    req: Request<AxumBody>,
) -> Response<AxumBody> {
    let started = Instant::now();
    let ip = addr.ip();
    let ip_str = ip.to_string();
    let method = req.method().as_str().to_string();
    let raw_path = req.uri().path().to_string();
    let username_for_log = Arc::new(Mutex::new(String::from("-")));
    let mount_for_log = Arc::new(Mutex::new(None::<String>));

    let stats_in = shared.stats.clone();
    let req = req.map(move |body| {
        AxumBody::from_stream(body.into_data_stream().map(move |chunk| {
            if let Ok(ref b) = chunk {
                stats_in.record_bytes(true, b.len() as u64);
            }
            chunk
        }))
    });

    let response = handle_inner(
        shared.clone(),
        ip,
        req,
        &method,
        &username_for_log,
        &mount_for_log,
    )
    .await;

    let username = username_for_log.lock().unwrap().clone();
    let mount_id = mount_for_log.lock().unwrap().clone();
    let message = response
        .headers()
        .get("X-WebDAV-Log-Message")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .unwrap_or_default();
    let mut response = response;
    response.headers_mut().remove("X-WebDAV-Log-Message");
    // Credentials are never logged: the log entry only carries method/path/status.
    response
        .headers_mut()
        .insert("MS-Author-Via", HeaderValue::from_static("DAV"));
    record_access(
        &shared,
        &ip_str,
        &username,
        &method,
        &raw_path,
        response.status().as_u16(),
        started,
        &message,
        mount_id.as_deref(),
    );
    let stats_out = shared.stats.clone();
    response.map(move |body| {
        AxumBody::from_stream(body.into_data_stream().map(move |chunk| {
            if let Ok(ref b) = chunk {
                stats_out.record_bytes(false, b.len() as u64);
            }
            chunk
        }))
    })
}

async fn handle_inner(
    shared: Arc<ServerShared>,
    ip: IpAddr,
    req: Request<AxumBody>,
    method: &str,
    username_for_log: &Arc<Mutex<String>>,
    mount_for_log: &Arc<Mutex<Option<String>>>,
) -> Response<AxumBody> {
    let snapshot = shared.snapshot();
    let cfg = &snapshot.config;

    // --- IP filtering -----------------------------------------------------
    if !snapshot.ip_filter.is_allowed(ip) {
        return text_response(
            StatusCode::FORBIDDEN,
            "访问被 IP 过滤策略拒绝",
            &[("X-WebDAV-Log-Message", "IP 被过滤".to_string())],
        );
    }

    // --- Path normalization ------------------------------------------------
    let dav_path = match DavPath::new(req.uri().path()) {
        Ok(p) => p,
        Err(e) => {
            use dav_server::davpath::ParseError;
            let (status, msg) = match e {
                ParseError::ForbiddenPath => (StatusCode::FORBIDDEN, "禁止的路径"),
                _ => (StatusCode::BAD_REQUEST, "无效的路径"),
            };
            return text_response(
                status,
                msg,
                &[("X-WebDAV-Log-Message", format!("路径解析失败: {:?}", e))],
            );
        }
    };
    let normalized = String::from_utf8_lossy(dav_path.as_bytes()).to_string();
    let norm_bytes = normalized.as_bytes().to_vec();

    let is_root = normalized == "/" || normalized.is_empty();

    // --- Root OPTIONS (protocol discovery, safe to answer without auth) ----
    if is_root && method == "OPTIONS" {
        return text_response(
            StatusCode::OK,
            "",
            &[
                ("DAV", "1, 2".to_string()),
                ("Allow", "OPTIONS, GET, HEAD, PROPFIND".to_string()),
                ("X-WebDAV-Log-Message", "根资源 OPTIONS".to_string()),
            ],
        );
    }

    // --- Authentication (independent of mount so mount names cannot be probed)
    let mut user: Option<UserConfig> = None;
    match extract_basic(req.headers()) {
        Some(Ok((uname, password))) => {
            let policy = &cfg.server.auth;
            if policy.lockout_enabled {
                let tracker = shared.lockout.lock().unwrap();
                if tracker.is_locked(&uname, policy.lockout_minutes) {
                    let secs = tracker.remaining_lock_secs(&uname);
                    drop(tracker);
                    shared.stats.auth_failures.fetch_add(1, Ordering::Relaxed);
                    return unauthorized("账号已锁定，请稍后重试", Some(secs));
                }
            }
            let candidate = find_user(cfg, &uname).cloned();
            // Verify hash outside any lock (Argon2 is intentionally slow).
            let ok = match &candidate {
                Some(u) => verify_password(&password, &u.password_hash),
                None => {
                    // Equalize work with a real Argon2 verification so unknown
                    // usernames cannot be distinguished by timing.
                    verify_password(&password, crate::auth::dummy_password_hash());
                    false
                }
            };
            if policy.lockout_enabled {
                let mut tracker = shared.lockout.lock().unwrap();
                if ok {
                    tracker.record_success(&uname);
                } else {
                    tracker.record_failure(&uname, policy.max_attempts, policy.lockout_minutes);
                }
            }
            if ok {
                if let Some(u) = candidate {
                    user = Some(u);
                }
            } else {
                shared.stats.auth_failures.fetch_add(1, Ordering::Relaxed);
                return unauthorized("用户名或密码错误", None);
            }
        }
        Some(Err(())) => {
            shared.stats.auth_failures.fetch_add(1, Ordering::Relaxed);
            return unauthorized("不支持的认证方式", None);
        }
        None => {}
    }
    if let Some(u) = &user {
        *username_for_log.lock().unwrap() = u.username.clone();
    } else {
        *username_for_log.lock().unwrap() = "(anonymous)".to_string();
    }

    // --- Root resource -----------------------------------------------------
    if is_root {
        if user.is_none() && !cfg.server.anonymous.enabled {
            shared.stats.auth_failures.fetch_add(1, Ordering::Relaxed);
            return unauthorized("需要登录", None);
        }
        // Only list mounts this principal is allowed to see.
        let visible: Vec<&MountConfig> = cfg
            .mounts
            .iter()
            .filter(|m| {
                m.enabled
                    && match &user {
                        Some(u) => rules::user_can_access_mount(Some(u), &m.id),
                        None => rules::anonymous_can_access(&cfg.server, &m.id),
                    }
            })
            .collect();
        if method == "GET" || method == "HEAD" {
            let html = root_html_page(&visible);
            let mut resp = Response::new(if method == "HEAD" {
                AxumBody::empty()
            } else {
                AxumBody::from(html.clone())
            });
            *resp.status_mut() = StatusCode::OK;
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            );
            if let Ok(v) = HeaderValue::from_str(&html.len().to_string()) {
                resp.headers_mut().insert(header::CONTENT_LENGTH, v);
            }
            return resp;
        }
        if method == "PROPFIND" {
            let xml = root_propfind_xml(&visible);
            let mut resp = Response::new(AxumBody::from(xml.clone()));
            *resp.status_mut() = StatusCode::MULTI_STATUS;
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/xml; charset=utf-8"),
            );
            if let Ok(v) = HeaderValue::from_str(&xml.len().to_string()) {
                resp.headers_mut().insert(header::CONTENT_LENGTH, v);
            }
            return resp;
        }
        return text_response(
            StatusCode::METHOD_NOT_ALLOWED,
            "根资源仅支持 OPTIONS / GET / HEAD / PROPFIND",
            &[
                ("Allow", "OPTIONS, GET, HEAD, PROPFIND".to_string()),
                ("X-WebDAV-Log-Message", "根资源不支持的方法".to_string()),
            ],
        );
    }

    // --- Mount selection ---------------------------------------------------
    // Longest matching URL prefix wins so nested mount paths (e.g. /team/docs)
    // work and cannot be shadowed by a shorter mount like /team.
    let mount: Option<MountConfig> = cfg
        .mounts
        .iter()
        .filter(|m| {
            let p = m.url_path.as_bytes();
            p.len() > 1
                && norm_bytes.len() >= p.len()
                && norm_bytes[..p.len()].eq_ignore_ascii_case(p)
                && (norm_bytes.len() == p.len() || norm_bytes[p.len()] == b'/')
        })
        .max_by_key(|m| m.url_path.len())
        .cloned();
    let mount = match mount {
        Some(m) => {
            *mount_for_log.lock().unwrap() = Some(m.id.clone());
            m
        }
        None => {
            return text_response(
                StatusCode::NOT_FOUND,
                "未找到对应的挂载点",
                &[("X-WebDAV-Log-Message", "挂载点不存在".to_string())],
            );
        }
    };
    if !mount.enabled {
        return text_response(
            StatusCode::NOT_FOUND,
            "挂载点已禁用",
            &[("X-WebDAV-Log-Message", "挂载点已禁用".to_string())],
        );
    }

    // --- Authorization -----------------------------------------------------
    match &user {
        Some(u) => {
            if !rules::user_can_access_mount(Some(u), &mount.id) {
                return text_response(
                    StatusCode::FORBIDDEN,
                    "当前账号无权访问该挂载点",
                    &[("X-WebDAV-Log-Message", "账号无挂载点权限".to_string())],
                );
            }
        }
        None => {
            if !rules::anonymous_can_access(&cfg.server, &mount.id) {
                shared.stats.auth_failures.fetch_add(1, Ordering::Relaxed);
                return unauthorized("需要登录", None);
            }
        }
    }

    // --- Mount directory presence -----------------------------------------
    let base_dir = std::path::PathBuf::from(mount.local_path.trim());
    if !base_dir.is_dir() {
        return text_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "挂载点目录不存在或磁盘不可用",
            &[("X-WebDAV-Log-Message", "挂载点目录缺失".to_string())],
        );
    }

    // --- Build WebDAV handler ---------------------------------------------
    let creds = match &user {
        Some(u) => DavCreds::from_mount(
            u.username.clone(),
            u.id.clone(),
            mount.read_only,
            u.read_only,
            &mount.permissions,
        ),
        None => DavCreds::anonymous(),
    };
    let principal = match &user {
        Some(u) => format!("/principals/{}", u.username),
        None => "/principals/anonymous".to_string(),
    };

    let max_upload_bytes = if cfg.server.max_upload_mb > 0 {
        Some(cfg.server.max_upload_mb.saturating_mul(1024 * 1024))
    } else {
        None
    };

    let local = *LocalFs::new(&base_dir, false, false, false);
    let fs = GuardedMountFs::new(
        local,
        base_dir.clone(),
        mount.id.clone(),
        snapshot.rules.clone(),
        cfg.server.hide_dot_files,
        max_upload_bytes,
        shared.locks.clone(),
    );
    let lock_system = shared.mem_ls.clone();
    // Use the request's actual casing for the mount prefix so DavPath's
    // case-sensitive prefix check succeeds on case-insensitive Windows clients.
    let actual_prefix = String::from_utf8_lossy(&norm_bytes[..mount.url_path.len()]).to_string();
    let handler: DavHandler<DavCreds> = DavHandler::builder()
        .filesystem(Box::new(fs))
        .locksystem(Box::new(lock_system))
        .strip_prefix(actual_prefix)
        .autoindex(true)
        .indexfile("index.html")
        .hide_symlinks(true)
        .hide_dot_prefix(DavOptionHide::Never)
        .build_handler();

    let dav_resp = handler.handle_guarded(req, principal, creds).await;
    let (parts, body) = dav_resp.into_parts();
    let mut resp: Response<AxumBody> = Response::from_parts(parts, AxumBody::new(body));
    resp.headers_mut()
        .insert("MS-Author-Via", HeaderValue::from_static("DAV"));
    resp
}

// ---------------------------------------------------------------------------
// URL helpers
// ---------------------------------------------------------------------------

pub fn compute_urls(host: &str, port: u16, https: bool) -> Vec<String> {
    let scheme = if https { "https" } else { "http" };
    let h = host.trim();
    if h.is_empty() || h == "0.0.0.0" || h == "::" {
        let mut urls = Vec::new();
        urls.push(format!("{}://127.0.0.1:{}", scheme, port));
        // Group IPv4 addresses first (loopback already first, then LAN IPv4),
        // and only append IPv6 addresses afterwards so IPv4 is always preferred.
        let mut v4_urls = Vec::new();
        let mut v6_urls = Vec::new();
        if let Ok(ifaces) = if_addrs::get_if_addrs() {
            for iface in ifaces {
                match iface.addr {
                    if_addrs::IfAddr::V4(v4) => {
                        if !v4.ip.is_loopback() && !v4.ip.is_link_local() && !v4.ip.is_unspecified() {
                            let s = format!("{}://{}:{}", scheme, v4.ip, port);
                            if !urls.contains(&s) && !v4_urls.contains(&s) {
                                v4_urls.push(s);
                            }
                        }
                    }
                    if_addrs::IfAddr::V6(v6) => {
                        if !v6.ip.is_loopback() && !v6.ip.is_unspecified() {
                            let s = format!("{}://[{}]:{}", scheme, v6.ip, port);
                            if !urls.contains(&s) && !v6_urls.contains(&s) {
                                v6_urls.push(s);
                            }
                        }
                    }
                }
            }
        }
        urls.extend(v4_urls);
        urls.extend(v6_urls);
        urls
    } else if h == "localhost" {
        vec![format!("{}://127.0.0.1:{}", scheme, port)]
    } else if h.contains(':') {
        vec![format!("{}://[{}]:{}", scheme, h, port)]
    } else {
        vec![format!("{}://{}:{}", scheme, h, port)]
    }
}

pub fn bind_listener(host: &str, port: u16) -> Result<std::net::TcpListener, String> {
    let host = host.trim();
    let bind_host = if host.eq_ignore_ascii_case("localhost") {
        "127.0.0.1"
    } else {
        host
    };
    let addr = format!("{}:{}", bind_host, port);
    std::net::TcpListener::bind(&addr).map_err(|e| match e.kind() {
        std::io::ErrorKind::AddrInUse => format!("端口 {} 已被占用: {}", port, e),
        std::io::ErrorKind::AddrNotAvailable => format!("监听地址 {} 不可用: {}", host, e),
        std::io::ErrorKind::PermissionDenied => format!("无权限监听端口 {}: {}", port, e),
        _ => format!("监听 {} 失败: {}", addr, e),
    })
}

/// Rebuild and swap the live configuration snapshot.
pub fn replace_live(live: &Arc<RwLock<Arc<LiveSnapshot>>>, config: Config) {
    let snap = Arc::new(LiveSnapshot::from_config(config));
    *live.write().unwrap() = snap;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_computation() {
        let urls = compute_urls("127.0.0.1", 9876, false);
        assert_eq!(urls, vec!["http://127.0.0.1:9876"]);
        let urls = compute_urls("localhost", 443, true);
        assert_eq!(urls, vec!["https://127.0.0.1:443"]);
    }
}

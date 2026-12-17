//! Tauri IPC commands exposed to the frontend.

use crate::auth::{self, LockedAccountInfo};
use crate::config::{
    self, Config, ExtRule, MountConfig, RuleAction, RuleScope, ServerSettings, UserConfig,
};
use crate::lifecycle::RuntimeStatus;
use crate::rules::{self, AccessKind, Pattern};
use crate::sandbox;
use crate::server::ActivityPoint;
use crate::tls;
use crate::{system_log, AppState};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use tauri::State;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

struct AppGuard<'a>(&'a AppState);

impl<'a> AppGuard<'a> {
    /// Persist the given config and hot-swap the live snapshot.
    fn persist(&self, cfg: &Config) -> Result<(), String> {
        config::validate_config(cfg)?;
        config::save_config_atomic(&self.0.config_path, cfg)?;
        crate::server::replace_live(&self.0.live, cfg.clone());
        Ok(())
    }
}

fn now() -> String {
    config::now_string()
}

// ---------------------------------------------------------------------------
// Basic state / status
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> Config {
    state.snapshot_config()
}

#[tauri::command]
pub fn get_startup_warning(state: State<'_, AppState>) -> Option<String> {
    state.startup_warning.lock().unwrap().clone()
}

#[tauri::command]
pub fn dismiss_startup_warning(state: State<'_, AppState>) {
    *state.startup_warning.lock().unwrap() = None;
}

#[tauri::command]
pub fn get_server_status(state: State<'_, AppState>) -> RuntimeStatus {
    state.manager.status()
}

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StatsSnapshot {
    pub total_requests: u64,
    pub read_requests: u64,
    pub write_requests: u64,
    pub error_requests: u64,
    pub auth_failures: u64,
    pub bytes_read: u64,
    pub bytes_written: u64,
    pub read_bps: u64,
    pub write_bps: u64,
    pub uptime_seconds: u64,
    pub connections: usize,
    pub active_users: u32,
    pub active_mounts: u32,
    pub active_rules: u32,
    pub activity_history: Vec<ActivityPoint>,
    pub mount_hits: HashMap<String, u64>,
}

#[tauri::command]
pub fn get_stats(state: State<'_, AppState>) -> StatsSnapshot {
    let s = &state.shared.stats;
    let status = state.manager.status();
    let cfg = state.snapshot_config();
    let uptime = state.manager.uptime_seconds();
    let (read_bps, write_bps) = s.current_speeds();
    StatsSnapshot {
        total_requests: s.total_requests.load(Ordering::Relaxed),
        read_requests: s.read_requests.load(Ordering::Relaxed),
        write_requests: s.write_requests.load(Ordering::Relaxed),
        error_requests: s.error_requests.load(Ordering::Relaxed),
        auth_failures: s.auth_failures.load(Ordering::Relaxed),
        bytes_read: s.bytes_read.load(Ordering::Relaxed),
        bytes_written: s.bytes_written.load(Ordering::Relaxed),
        read_bps,
        write_bps,
        uptime_seconds: uptime,
        connections: status.connections,
        active_users: cfg.users.iter().filter(|u| u.enabled).count() as u32,
        active_mounts: cfg.mounts.iter().filter(|m| m.enabled).count() as u32,
        active_rules: cfg.ext_rules.iter().filter(|r| r.enabled).count() as u32,
        activity_history: s.snapshot_history(),
        mount_hits: s.snapshot_mount_hits(),
    }
}

// ---------------------------------------------------------------------------
// Server lifecycle
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn start_server(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    settings: Option<ServerSettings>,
) -> Result<RuntimeStatus, String> {
    if let Some(s) = settings {
        let mut cfg = state.snapshot_config();
        cfg.server = s;
        config::validate_config(&cfg)?;
        config::save_config_atomic(&state.config_path, &cfg)?;
        *state.config.lock().unwrap() = cfg.clone();
        crate::server::replace_live(&state.live, cfg);
    }
    let settings = state.snapshot_config().server;
    let result = state.manager.start(settings).await;
    match &result {
        Ok(status) => {
            use tauri::Emitter;
            let _ = app.emit("server-status", status);
            system_log(&app, "INFO", "服务启动成功");
        }
        Err(e) => {
            system_log(&app, "ERROR", &format!("服务启动失败: {}", e));
        }
    }
    result
}

#[tauri::command]
pub async fn stop_server(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<RuntimeStatus, String> {
    let status = state.manager.stop().await;
    use tauri::Emitter;
    let _ = app.emit("server-status", &status);
    system_log(&app, "INFO", "服务已停止");
    Ok(status)
}

#[tauri::command]
pub async fn restart_server(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<RuntimeStatus, String> {
    let settings = state.snapshot_config().server;
    let result = state.manager.restart(settings).await;
    match &result {
        Ok(status) => {
            use tauri::Emitter;
            let _ = app.emit("server-status", status);
            system_log(&app, "INFO", "服务已重启");
        }
        Err(e) => {
            system_log(&app, "ERROR", &format!("服务重启失败: {}", e));
        }
    }
    result
}

#[tauri::command]
pub fn save_settings(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    settings: ServerSettings,
) -> Result<Config, String> {
    let mut cfg = state.snapshot_config();
    cfg.server = settings;
    config::validate_config(&cfg)?;
    config::save_config_atomic(&state.config_path, &cfg)?;
    state.logstore.set_retention_days(cfg.server.log_retention_days);
    *state.config.lock().unwrap() = cfg.clone();
    crate::server::replace_live(&state.live, cfg.clone());
    system_log(&app, "INFO", "服务设置已保存");
    Ok(cfg)
}

// ---------------------------------------------------------------------------
// Network / filesystem test helpers
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceInfo {
    pub name: String,
    pub address: String,
    pub kind: String,
}

#[tauri::command]
pub fn list_interfaces() -> Vec<InterfaceInfo> {
    let mut out = Vec::new();
    out.push(InterfaceInfo {
        name: "本机回环".into(),
        address: "127.0.0.1".into(),
        kind: "loopback".into(),
    });
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            match iface.addr {
                if_addrs::IfAddr::V4(v4) => {
                    if v4.ip.is_loopback() {
                        continue;
                    }
                    out.push(InterfaceInfo {
                        name: iface.name.clone(),
                        address: v4.ip.to_string(),
                        kind: if v4.ip.is_link_local() {
                            "linklocal".into()
                        } else {
                            "ipv4".into()
                        },
                    });
                }
                if_addrs::IfAddr::V6(v6) => {
                    if v6.ip.is_loopback() || v6.ip.is_unspecified() {
                        continue;
                    }
                    out.push(InterfaceInfo {
                        name: iface.name.clone(),
                        address: v6.ip.to_string(),
                        kind: "ipv6".into(),
                    });
                }
            }
        }
    }
    out.push(InterfaceInfo {
        name: "全部网卡".into(),
        address: "0.0.0.0".into(),
        kind: "all".into(),
    });
    out
}

#[tauri::command]
pub async fn pick_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_clone
            .dialog()
            .file()
            .blocking_pick_folder()
            .and_then(|fp| fp.into_path().ok())
            .map(|p| p.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| format!("选择目录失败: {}", e))
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MountPathInfo {
    pub path: String,
    pub exists: bool,
    pub is_dir: bool,
    pub writable: bool,
    pub message: String,
}

#[tauri::command]
pub fn test_mount_path(path: String) -> MountPathInfo {
    let p = std::path::Path::new(path.trim());
    let exists = p.exists();
    let is_dir = p.is_dir();
    let writable = if is_dir {
        // try creating and removing a temp probe file
        let probe = p.join(format!(".webdav_write_test_{}", uuid::Uuid::new_v4()));
        match std::fs::write(&probe, b"ok") {
            Ok(_) => {
                let _ = std::fs::remove_file(&probe);
                true
            }
            Err(_) => false,
        }
    } else {
        false
    };
    let message = if path.trim().is_empty() {
        "路径为空".to_string()
    } else if !exists {
        "目录不存在".to_string()
    } else if !is_dir {
        "目标不是文件夹".to_string()
    } else if !writable {
        "文件夹不可写".to_string()
    } else {
        "目录可用且可写".to_string()
    };
    MountPathInfo {
        path: path.trim().to_string(),
        exists,
        is_dir,
        writable,
        message,
    }
}

#[cfg(windows)]
fn query_disk_space(path: &std::path::Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            lp_directory_name: *const u16,
            lp_free_bytes_available_to_caller: *mut u64,
            lp_total_number_of_bytes: *mut u64,
            lp_total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut avail = 0u64;
    let mut total = 0u64;
    let mut free = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free)
    };
    if ok != 0 && total > 0 {
        Some((avail, total))
    } else {
        None
    }
}

#[cfg(not(windows))]
fn query_disk_space(_path: &std::path::Path) -> Option<(u64, u64)> {
    None
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MountHealthInfo {
    pub id: String,
    pub exists: bool,
    pub is_dir: bool,
    pub writable: bool,
    pub free_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub message: String,
}

#[tauri::command]
pub fn get_mounts_health(state: State<'_, AppState>) -> Vec<MountHealthInfo> {
    let cfg = state.snapshot_config();
    cfg.mounts
        .into_iter()
        .map(|m| {
            let p = std::path::Path::new(m.local_path.trim());
            let exists = p.exists();
            let is_dir = p.is_dir();
            let (free_bytes, total_bytes) = if is_dir {
                match query_disk_space(p) {
                    Some((free, total)) => (Some(free), Some(total)),
                    None => (None, None),
                }
            } else {
                (None, None)
            };
            let writable = if is_dir {
                let probe = p.join(format!(".webdav_write_test_{}", uuid::Uuid::new_v4()));
                match std::fs::write(&probe, b"ok") {
                    Ok(_) => {
                        let _ = std::fs::remove_file(&probe);
                        true
                    }
                    Err(_) => false,
                }
            } else {
                false
            };
            let message = if !exists {
                "目录不存在".to_string()
            } else if !is_dir {
                "目标不是文件夹".to_string()
            } else if !writable {
                "文件夹不可写".to_string()
            } else {
                "目录可用且可写".to_string()
            };
            MountHealthInfo {
                id: m.id,
                exists,
                is_dir,
                writable,
                free_bytes,
                total_bytes,
                message,
            }
        })
        .collect()
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DirPreviewEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: String,
    pub list_visible: bool,
    pub can_read: bool,
    pub can_write: bool,
    pub rule_reason: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DirPreviewResult {
    pub mount_id: String,
    pub subpath: String,
    pub total_items: usize,
    pub truncated: bool,
    pub entries: Vec<DirPreviewEntry>,
}

#[tauri::command]
pub fn preview_mount_dir(
    state: State<'_, AppState>,
    mount_id: String,
    subpath: Option<String>,
    user_id: Option<String>,
) -> Result<DirPreviewResult, String> {
    let snap = state.shared.snapshot();
    let cfg = &snap.config;
    let mount = cfg
        .mounts
        .iter()
        .find(|m| m.id == mount_id)
        .ok_or_else(|| "挂载点不存在".to_string())?;
    let base_dir = std::path::PathBuf::from(mount.local_path.trim());
    if !base_dir.is_dir() {
        return Err("挂载点本地目录不存在或不可用".into());
    }

    let raw_sub = subpath.unwrap_or_default();
    let mut rel = std::path::PathBuf::new();
    let mut clean_segs = Vec::new();
    for seg in raw_sub.split(&['/', '\\'][..]) {
        let s = seg.trim();
        if s.is_empty() {
            continue;
        }
        sandbox::validate_segment(s).map_err(|_| format!("非法子路径: {}", s))?;
        rel.push(s);
        clean_segs.push(s.to_string());
    }

    let target = sandbox::check_no_reparse_points(&base_dir, &rel)
        .map_err(|_| "目标路径包含符号链接或越权路径".to_string())?;
    if !target.is_dir() {
        return Err("目标路径不是目录".into());
    }

    let rd = std::fs::read_dir(&target).map_err(|e| format!("读取目录失败: {}", e))?;
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let meta = match std::fs::symlink_metadata(entry.path()) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        let size = if is_dir { 0 } else { meta.len() };
        let modified = meta
            .modified()
            .ok()
            .map(|t| {
                let dt: chrono::DateTime<chrono::Local> = t.into();
                dt.format("%Y-%m-%d %H:%M").to_string()
            })
            .unwrap_or_default();

        let is_dot_hidden = cfg.server.hide_dot_files && name.starts_with('.');
        let list_act = rules::check_action(&snap.rules, &name, &mount.id, user_id.as_deref(), AccessKind::List);
        let read_act = rules::check_action(&snap.rules, &name, &mount.id, user_id.as_deref(), AccessKind::Read);
        let write_act = rules::check_action(&snap.rules, &name, &mount.id, user_id.as_deref(), AccessKind::Write);

        let list_visible = !is_dot_hidden && list_act.is_none();
        let can_read = !is_dot_hidden && read_act.is_none();
        let can_write = !is_dot_hidden && !mount.read_only && write_act.is_none();

        let rule_reason = if is_dot_hidden {
            Some("系统隐藏 (点开头文件)".to_string())
        } else {
            let act = list_act.or(read_act).or(write_act);
            act.map(|a| match a {
                RuleAction::Hide => "规则: 隐藏 (404)".to_string(),
                RuleAction::DenyRead => "规则: 禁止读取 (403)".to_string(),
                RuleAction::DenyWrite => "规则: 禁止写入 (403)".to_string(),
                RuleAction::DenyAll => "规则: 禁止读写 (403)".to_string(),
            })
        };

        items.push(DirPreviewEntry {
            name,
            is_dir,
            size,
            modified,
            list_visible,
            can_read,
            can_write,
            rule_reason,
        });
    }

    items.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let total_items = items.len();
    let truncated = total_items > 150;
    items.truncate(150);

    Ok(DirPreviewResult {
        mount_id: mount.id.clone(),
        subpath: clean_segs.join("/"),
        total_items,
        truncated,
        entries: items,
    })
}

#[tauri::command]
pub fn open_local_folder(app: tauri::AppHandle, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = std::path::Path::new(path.trim());
    if !p.is_dir() {
        return Err("目录不存在或不可访问".into());
    }
    app.opener()
        .open_path(p.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| format!("打开文件夹失败: {}", e))
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MatchedRuleSummary {
    pub id: String,
    pub pattern: String,
    pub action: RuleAction,
    pub scope: RuleScope,
    pub scope_id: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RulePipelinePreview {
    pub filename: String,
    pub hidden_by_dot_rule: bool,
    pub list_visible: bool,
    pub can_read: bool,
    pub can_write: bool,
    pub http_status_read: u16,
    pub http_status_write: u16,
    pub matched_rules: Vec<MatchedRuleSummary>,
}

#[tauri::command]
pub fn evaluate_rules_preview(
    state: State<'_, AppState>,
    filename: String,
    mount_id: Option<String>,
    user_id: Option<String>,
) -> RulePipelinePreview {
    let snap = state.shared.snapshot();
    let cfg = &snap.config;
    let name = filename.trim().to_string();
    let mid = mount_id.as_deref().unwrap_or("");
    let uid = user_id.as_deref();
    let hidden_by_dot_rule = cfg.server.hide_dot_files && name.starts_with('.');

    let mut matched_rules = Vec::new();
    for r in &cfg.ext_rules {
        if !r.enabled {
            continue;
        }
        let scope_ok = match r.scope {
            RuleScope::Global => true,
            RuleScope::Mount => mount_id.as_deref().is_some_and(|m| r.scope_id.as_deref() == Some(m)),
            RuleScope::User => user_id.as_deref().is_some_and(|u| r.scope_id.as_deref() == Some(u)),
        };
        if !scope_ok {
            continue;
        }
        if let Some(p) = Pattern::new(&r.pattern) {
            if p.matches(&name) {
                matched_rules.push(MatchedRuleSummary {
                    id: r.id.clone(),
                    pattern: r.pattern.clone(),
                    action: r.action,
                    scope: r.scope,
                    scope_id: r.scope_id.clone(),
                });
            }
        }
    }

    let list_act = rules::check_action(&snap.rules, &name, mid, uid, AccessKind::List);
    let read_act = rules::check_action(&snap.rules, &name, mid, uid, AccessKind::Read);
    let write_act = rules::check_action(&snap.rules, &name, mid, uid, AccessKind::Write);

    let list_visible = !hidden_by_dot_rule && list_act.is_none();
    let can_read = !hidden_by_dot_rule && read_act.is_none();
    let can_write = !hidden_by_dot_rule && write_act.is_none();

    let http_status_read = if hidden_by_dot_rule || matches!(read_act, Some(RuleAction::Hide)) {
        404
    } else if read_act.is_some() {
        403
    } else {
        200
    };
    let http_status_write = if hidden_by_dot_rule || write_act.is_some() {
        403
    } else {
        201
    };

    RulePipelinePreview {
        filename: name,
        hidden_by_dot_rule,
        list_visible,
        can_read,
        can_write,
        http_status_read,
        http_status_write,
        matched_rules,
    }
}

#[tauri::command]
pub fn get_lockouts(state: State<'_, AppState>) -> Vec<LockedAccountInfo> {
    state.shared.lockout.lock().unwrap().locked_accounts()
}

#[tauri::command]
pub fn unlock_user(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    username: String,
) -> bool {
    let unlocked = state.shared.lockout.lock().unwrap().unlock(&username);
    if unlocked {
        system_log(&app, "INFO", &format!("手动解除账号锁定: {}", username));
    }
    unlocked
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TestPatternArgs {
    pub pattern: String,
    pub filename: String,
}

#[tauri::command]
pub fn test_pattern(args: TestPatternArgs) -> Result<bool, String> {
    rules::validate_pattern(&args.pattern)?;
    match Pattern::new(&args.pattern) {
        Some(p) => Ok(p.matches(args.filename.trim())),
        None => Err("无效的匹配模式".into()),
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RuleTemplate {
    pub id: String,
    pub name: String,
    pub description: String,
    pub patterns: Vec<String>,
    pub action: RuleAction,
}

#[tauri::command]
pub fn get_templates() -> Vec<RuleTemplate> {
    vec![
        RuleTemplate {
            id: "temp".into(),
            name: "临时文件".into(),
            description: "隐藏常见的临时文件与缓存文件".into(),
            patterns: vec![
                "*.tmp".into(),
                "*.temp".into(),
                "*.bak".into(),
                "*.swp".into(),
                "~$*".into(),
                "*.part".into(),
            ],
            action: RuleAction::Hide,
        },
        RuleTemplate {
            id: "system".into(),
            name: "系统文件".into(),
            description: "隐藏 Windows / macOS 系统自动生成的文件".into(),
            patterns: vec![
                "Thumbs.db".into(),
                "desktop.ini".into(),
                ".DS_Store".into(),
                "*.lnk".into(),
                "pagefile.sys".into(),
                "hiberfil.sys".into(),
            ],
            action: RuleAction::Hide,
        },
        RuleTemplate {
            id: "backup".into(),
            name: "备份文件".into(),
            description: "隐藏备份与日志类文件".into(),
            patterns: vec!["*.log".into(), "*.old".into(), "*.orig".into(), "*.backup".into()],
            action: RuleAction::Hide,
        },
        RuleTemplate {
            id: "executable".into(),
            name: "可执行文件（禁止写入）".into(),
            description: "禁止通过 WebDAV 上传可执行文件".into(),
            patterns: vec!["*.exe".into(), "*.dll".into(), "*.bat".into(), "*.cmd".into(), "*.ps1".into(), "*.msi".into()],
            action: RuleAction::DenyWrite,
        },
    ]
}

// ---------------------------------------------------------------------------
// Users
// ---------------------------------------------------------------------------

fn validate_and_normalize_mounts(cfg: &Config, mounts: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for m in mounts {
        let t = m.trim();
        if t == "*" {
            if !out.iter().any(|x| x == "*") {
                out.push("*".to_string());
            }
            continue;
        }
        if cfg.mounts.iter().any(|mc| mc.id == t) && !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    }
    // Empty selection is preserved: the account can access no mounts.
    out
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct NewUserArgs {
    pub username: String,
    pub password: String,
    pub read_only: bool,
    pub enabled: Option<bool>,
    pub mounts: Option<Vec<String>>,
}

#[tauri::command]
pub fn add_user(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    args: NewUserArgs,
) -> Result<Config, String> {
    let username = config::validate_username(&args.username)?;
    let mut cfg = state.snapshot_config();
    if cfg
        .users
        .iter()
        .any(|u| config::normalize_username_key(&u.username) == config::normalize_username_key(&username))
    {
        return Err(format!("用户名已存在: {}", username));
    }
    auth::validate_password(&cfg, &args.password)?;
    let hash = auth::hash_password(&args.password)?;
    let mounts = match args.mounts.as_deref() {
        Some(list) => validate_and_normalize_mounts(&cfg, list),
        None => vec!["*".to_string()],
    };
    cfg.users.push(UserConfig {
        id: uuid::Uuid::new_v4().to_string(),
        username,
        password_hash: hash,
        read_only: args.read_only,
        enabled: args.enabled.unwrap_or(true),
        mounts,
        created_at: now(),
    });
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(&app, "INFO", &format!("新增账号: {}", args.username));
    Ok(cfg)
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateUserArgs {
    pub id: String,
    pub username: String,
    pub read_only: bool,
    pub enabled: bool,
    pub mounts: Option<Vec<String>>,
}

#[tauri::command]
pub fn update_user(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    args: UpdateUserArgs,
) -> Result<Config, String> {
    let username = config::validate_username(&args.username)?;
    let mut cfg = state.snapshot_config();
    let pos = cfg
        .users
        .iter()
        .position(|u| u.id == args.id)
        .ok_or_else(|| "账号不存在".to_string())?;
    if cfg
        .users
        .iter()
        .enumerate()
        .any(|(i, u)| {
            i != pos
                && config::normalize_username_key(&u.username)
                    == config::normalize_username_key(&username)
        })
    {
        return Err(format!("用户名已存在: {}", username));
    }
    let mounts = match args.mounts.as_deref() {
        Some(list) => validate_and_normalize_mounts(&cfg, list),
        None => cfg.users[pos].mounts.clone(),
    };
    cfg.users[pos].username = username;
    cfg.users[pos].read_only = args.read_only;
    cfg.users[pos].enabled = args.enabled;
    cfg.users[pos].mounts = mounts;
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(&app, "INFO", &format!("更新账号: {}", cfg.users[pos].username));
    Ok(cfg)
}

#[tauri::command]
pub fn delete_user(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Config, String> {
    let mut cfg = state.snapshot_config();
    let name = cfg
        .users
        .iter()
        .find(|u| u.id == id)
        .map(|u| u.username.clone())
        .ok_or_else(|| "账号不存在".to_string())?;
    cfg.users.retain(|u| u.id != id);
    cfg.ext_rules
        .retain(|r| !(r.scope == RuleScope::User && r.scope_id.as_deref() == Some(id.as_str())));
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(&app, "INFO", &format!("删除账号: {}", name));
    Ok(cfg)
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SetPasswordArgs {
    pub id: String,
    pub password: String,
}

#[tauri::command]
pub fn set_user_password(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    args: SetPasswordArgs,
) -> Result<Config, String> {
    let mut cfg = state.snapshot_config();
    auth::validate_password(&cfg, &args.password)?;
    let hash = auth::hash_password(&args.password)?;
    let pos = cfg
        .users
        .iter()
        .position(|u| u.id == args.id)
        .ok_or_else(|| "账号不存在".to_string())?;
    let name = cfg.users[pos].username.clone();
    cfg.users[pos].password_hash = hash;
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(&app, "INFO", &format!("修改密码: {}", name));
    Ok(cfg)
}

// ---------------------------------------------------------------------------
// Mounts
// ---------------------------------------------------------------------------

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MountArgs {
    pub id: Option<String>,
    pub name: String,
    pub url_path: String,
    pub local_path: String,
    pub read_only: bool,
    pub enabled: Option<bool>,
    pub permissions: Option<crate::config::MountPermissions>,
}

fn validate_mount_args(cfg: &Config, args: &MountArgs, current_id: Option<&str>) -> Result<(String, String), String> {
    let url_path = config::validate_url_path(&args.url_path)?;
    if cfg.mounts.iter().any(|m| {
        Some(m.id.as_str()) != current_id && m.url_path.eq_ignore_ascii_case(&url_path)
    }) {
        return Err(format!("URL 路径已被其他挂载点占用: {}", url_path));
    }
    let local = args.local_path.trim().to_string();
    if local.is_empty() {
        return Err("本地路径不能为空".into());
    }
    let p = std::path::Path::new(&local);
    if !p.exists() {
        return Err(format!("本地路径不存在: {}", local));
    }
    if !p.is_dir() {
        return Err(format!("本地路径不是文件夹: {}", local));
    }
    let name = if args.name.trim().is_empty() {
        url_path.trim_start_matches('/').to_string()
    } else {
        args.name.trim().to_string()
    };
    Ok((name, url_path))
}

#[tauri::command]
pub fn add_mount(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    args: MountArgs,
) -> Result<Config, String> {
    let mut cfg = state.snapshot_config();
    let (name, url_path) = validate_mount_args(&cfg, &args, None)?;
    cfg.mounts.push(MountConfig {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        url_path: url_path.clone(),
        local_path: args.local_path.trim().to_string(),
        read_only: args.read_only,
        enabled: args.enabled.unwrap_or(true),
        permissions: args.permissions.unwrap_or_default(),
        created_at: now(),
    });
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(&app, "INFO", &format!("新增挂载点: {}", url_path));
    Ok(cfg)
}

#[tauri::command]
pub fn update_mount(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    args: MountArgs,
) -> Result<Config, String> {
    let id = args.id.clone().ok_or_else(|| "缺少挂载点 ID".to_string())?;
    let mut cfg = state.snapshot_config();
    let pos = cfg
        .mounts
        .iter()
        .position(|m| m.id == id)
        .ok_or_else(|| "挂载点不存在".to_string())?;
    let (name, url_path) = validate_mount_args(&cfg, &args, Some(&id))?;
    cfg.mounts[pos].name = name;
    cfg.mounts[pos].url_path = url_path.clone();
    cfg.mounts[pos].local_path = args.local_path.trim().to_string();
    cfg.mounts[pos].read_only = args.read_only;
    if let Some(en) = args.enabled {
        cfg.mounts[pos].enabled = en;
    }
    if let Some(perms) = args.permissions {
        cfg.mounts[pos].permissions = perms;
    }
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(&app, "INFO", &format!("更新挂载点: {}", url_path));
    Ok(cfg)
}

#[tauri::command]
pub fn delete_mount(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Config, String> {
    let mut cfg = state.snapshot_config();
    let name = cfg
        .mounts
        .iter()
        .find(|m| m.id == id)
        .map(|m| m.url_path.clone())
        .ok_or_else(|| "挂载点不存在".to_string())?;
    cfg.mounts.retain(|m| m.id != id);
    cfg.ext_rules
        .retain(|r| !(r.scope == RuleScope::Mount && r.scope_id.as_deref() == Some(id.as_str())));
    for u in &mut cfg.users {
        // Never escalate a restricted account to "all mounts" by deleting a mount:
        // an empty list simply means no mount access remains.
        u.mounts.retain(|m| m != &id);
    }
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(&app, "INFO", &format!("删除挂载点: {}", name));
    Ok(cfg)
}

#[tauri::command]
pub fn toggle_mount(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<Config, String> {
    let mut cfg = state.snapshot_config();
    let m = cfg
        .mounts
        .iter_mut()
        .find(|m| m.id == id)
        .ok_or_else(|| "挂载点不存在".to_string())?;
    m.enabled = enabled;
    let path = m.url_path.clone();
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(
        &app,
        "INFO",
        &format!("{}挂载点: {}", if enabled { "启用" } else { "禁用" }, path),
    );
    Ok(cfg)
}

// ---------------------------------------------------------------------------
// Extension rules
// ---------------------------------------------------------------------------

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RuleArgs {
    pub id: Option<String>,
    pub pattern: String,
    pub action: RuleAction,
    pub scope: RuleScope,
    pub scope_id: Option<String>,
    pub enabled: Option<bool>,
    pub note: Option<String>,
}

fn validate_rule(cfg: &Config, args: &RuleArgs, current_id: Option<&str>) -> Result<(String, Option<String>), String> {
    rules::validate_pattern(&args.pattern)?;
    let pattern = args.pattern.trim().to_string();
    let scope_id = match args.scope {
        RuleScope::Global => None,
        RuleScope::Mount => {
            let id = args
                .scope_id
                .clone()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "请选择规则作用的挂载点".to_string())?;
            if !cfg.mounts.iter().any(|m| m.id == id) {
                return Err("指定的挂载点不存在".into());
            }
            Some(id)
        }
        RuleScope::User => {
            let id = args
                .scope_id
                .clone()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "请选择规则作用的账号".to_string())?;
            if !cfg.users.iter().any(|u| u.id == id) {
                return Err("指定的账号不存在".into());
            }
            Some(id)
        }
    };
    // Duplicate check: same pattern + same scope + same scope id
    if cfg.ext_rules.iter().any(|r| {
        Some(r.id.as_str()) != current_id
            && r.pattern.eq_ignore_ascii_case(&pattern)
            && r.scope == args.scope
            && r.scope_id == scope_id
    }) {
        return Err(format!("已存在相同的规则: {}", pattern));
    }
    Ok((pattern, scope_id))
}

#[tauri::command]
pub fn add_rule(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    args: RuleArgs,
) -> Result<Config, String> {
    let mut cfg = state.snapshot_config();
    let (pattern, scope_id) = validate_rule(&cfg, &args, None)?;
    cfg.ext_rules.push(ExtRule {
        id: uuid::Uuid::new_v4().to_string(),
        pattern: pattern.clone(),
        action: args.action,
        scope: args.scope,
        scope_id,
        enabled: args.enabled.unwrap_or(true),
        note: args.note.unwrap_or_default(),
    });
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(&app, "INFO", &format!("新增后缀规则: {}", pattern));
    Ok(cfg)
}

#[tauri::command]
pub fn update_rule(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    args: RuleArgs,
) -> Result<Config, String> {
    let id = args.id.clone().ok_or_else(|| "缺少规则 ID".to_string())?;
    let mut cfg = state.snapshot_config();
    let pos = cfg
        .ext_rules
        .iter()
        .position(|r| r.id == id)
        .ok_or_else(|| "规则不存在".to_string())?;
    let (pattern, scope_id) = validate_rule(&cfg, &args, Some(&id))?;
    cfg.ext_rules[pos].pattern = pattern.clone();
    cfg.ext_rules[pos].action = args.action;
    cfg.ext_rules[pos].scope = args.scope;
    cfg.ext_rules[pos].scope_id = scope_id;
    if let Some(en) = args.enabled {
        cfg.ext_rules[pos].enabled = en;
    }
    if let Some(note) = args.note {
        cfg.ext_rules[pos].note = note;
    }
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(&app, "INFO", &format!("更新后缀规则: {}", pattern));
    Ok(cfg)
}

#[tauri::command]
pub fn delete_rule(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Config, String> {
    let mut cfg = state.snapshot_config();
    let pattern = cfg
        .ext_rules
        .iter()
        .find(|r| r.id == id)
        .map(|r| r.pattern.clone())
        .ok_or_else(|| "规则不存在".to_string())?;
    cfg.ext_rules.retain(|r| r.id != id);
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(&app, "INFO", &format!("删除后缀规则: {}", pattern));
    Ok(cfg)
}

#[tauri::command]
pub fn toggle_rule(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<Config, String> {
    let mut cfg = state.snapshot_config();
    let r = cfg
        .ext_rules
        .iter_mut()
        .find(|r| r.id == id)
        .ok_or_else(|| "规则不存在".to_string())?;
    r.enabled = enabled;
    let pattern = r.pattern.clone();
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(
        &app,
        "INFO",
        &format!("{}后缀规则: {}", if enabled { "启用" } else { "禁用" }, pattern),
    );
    Ok(cfg)
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AddTemplateArgs {
    pub template_id: String,
    pub scope: Option<RuleScope>,
    pub scope_id: Option<String>,
}

#[tauri::command]
pub fn add_rule_from_template(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    args: AddTemplateArgs,
) -> Result<Config, String> {
    let templates = get_templates();
    let tpl = templates
        .iter()
        .find(|t| t.id == args.template_id)
        .ok_or_else(|| "模板不存在".to_string())?;
    let mut cfg = state.snapshot_config();
    let scope = args.scope.unwrap_or(RuleScope::Global);
    let scope_id = match scope {
        RuleScope::Global => None,
        RuleScope::Mount => {
            let id = args.scope_id.clone().ok_or_else(|| "请选择挂载点".to_string())?;
            if !cfg.mounts.iter().any(|m| m.id == id) {
                return Err("指定的挂载点不存在".into());
            }
            Some(id)
        }
        RuleScope::User => {
            let id = args.scope_id.clone().ok_or_else(|| "请选择账号".to_string())?;
            if !cfg.users.iter().any(|u| u.id == id) {
                return Err("指定的账号不存在".into());
            }
            Some(id)
        }
    };
    let mut added = 0usize;
    for pat in &tpl.patterns {
        if rules::validate_pattern(pat).is_err() {
            continue;
        }
        let exists = cfg.ext_rules.iter().any(|r| {
            r.pattern.eq_ignore_ascii_case(pat) && r.scope == scope && r.scope_id == scope_id
        });
        if exists {
            continue;
        }
        cfg.ext_rules.push(ExtRule {
            id: uuid::Uuid::new_v4().to_string(),
            pattern: pat.clone(),
            action: tpl.action,
            scope,
            scope_id: scope_id.clone(),
            enabled: true,
            note: format!("模板: {}", tpl.name),
        });
        added += 1;
    }
    if added == 0 {
        return Err("模板中的所有规则均已存在".into());
    }
    let guard = AppGuard(&state);
    guard.persist(&cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    system_log(
        &app,
        "INFO",
        &format!("从模板「{}」添加 {} 条规则", tpl.name, added),
    );
    Ok(cfg)
}

// ---------------------------------------------------------------------------
// Config import / export
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn export_config(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let app_clone = app.clone();
    let dest = tauri::async_runtime::spawn_blocking(move || {
        app_clone
            .dialog()
            .file()
            .add_filter("JSON", &["json"])
            .set_file_name("webdav-server-config.json")
            .blocking_save_file()
            .and_then(|fp| fp.into_path().ok())
    })
    .await
    .map_err(|e| format!("保存对话框失败: {}", e))?;
    let Some(dest) = dest else {
        return Ok(None);
    };
    let cfg = state.snapshot_config();
    let json = serde_json::to_string_pretty(&cfg).map_err(|e| format!("序列化失败: {}", e))?;
    std::fs::write(&dest, json).map_err(|e| format!("写入失败: {}", e))?;
    system_log(
        &app,
        "INFO",
        &format!("配置已导出: {}", dest.display()),
    );
    Ok(Some(dest.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn import_config(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Config, String> {
    use tauri_plugin_dialog::DialogExt;
    let app_clone = app.clone();
    let src = tauri::async_runtime::spawn_blocking(move || {
        app_clone
            .dialog()
            .file()
            .add_filter("JSON", &["json"])
            .blocking_pick_file()
            .and_then(|fp| fp.into_path().ok())
    })
    .await
    .map_err(|e| format!("打开对话框失败: {}", e))?;
    let Some(src) = src else {
        return Ok(state.snapshot_config());
    };
    let text = std::fs::read_to_string(&src).map_err(|e| format!("读取配置文件失败: {}", e))?;
    let new_cfg: Config =
        serde_json::from_str(&text).map_err(|e| format!("配置文件格式无效: {}", e))?;
    // Ensure IDs exist for imported legacy configs before validating.
    let mut new_cfg = new_cfg;
    for u in &mut new_cfg.users {
        if u.id.trim().is_empty() {
            u.id = uuid::Uuid::new_v4().to_string();
        }
        if u.created_at.trim().is_empty() {
            u.created_at = now();
        }
    }
    for m in &mut new_cfg.mounts {
        if m.id.trim().is_empty() {
            m.id = uuid::Uuid::new_v4().to_string();
        }
        if m.created_at.trim().is_empty() {
            m.created_at = now();
        }
    }
    for r in &mut new_cfg.ext_rules {
        if r.id.trim().is_empty() {
            r.id = uuid::Uuid::new_v4().to_string();
        }
    }
    config::validate_config(&new_cfg)?;
    let was_running = state.manager.is_running();
    config::save_config_atomic(&state.config_path, &new_cfg)?;
    state.logstore.set_retention_days(new_cfg.server.log_retention_days);
    *state.config.lock().unwrap() = new_cfg.clone();
    crate::server::replace_live(&state.live, new_cfg.clone());
    system_log(&app, "INFO", &format!("已导入配置: {}", src.display()));
    if was_running {
        let _ = state.manager.stop().await;
        let _ = state.manager.start(new_cfg.server.clone()).await;
    }
    Ok(new_cfg)
}

// ---------------------------------------------------------------------------
// Logs
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_logs(state: State<'_, AppState>, filter: Option<crate::logstore::LogFilter>) -> Vec<crate::logstore::LogEntry> {
    let f = filter.unwrap_or_default();
    state.logstore.query(&f)
}

#[tauri::command]
pub fn clear_logs(state: State<'_, AppState>) -> Result<(), String> {
    state.logstore.clear_memory();
    Ok(())
}

#[tauri::command]
pub async fn export_logs(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let app_clone = app.clone();
    let dest = tauri::async_runtime::spawn_blocking(move || {
        app_clone
            .dialog()
            .file()
            .add_filter("Log", &["log", "txt"])
            .set_file_name("webdav-server-logs.txt")
            .blocking_save_file()
            .and_then(|fp| fp.into_path().ok())
    })
    .await
    .map_err(|e| format!("保存对话框失败: {}", e))?;
    let Some(dest) = dest else {
        return Ok(None);
    };
    state.logstore.export_text(&dest)?;
    system_log(&app, "INFO", &format!("日志已导出: {}", dest.display()));
    Ok(Some(dest.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn export_diagnostics(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let app_clone = app.clone();
    let dest = tauri::async_runtime::spawn_blocking(move || {
        app_clone
            .dialog()
            .file()
            .add_filter("Zip", &["zip"])
            .set_file_name("webdav-server-diagnostics.zip")
            .blocking_save_file()
            .and_then(|fp| fp.into_path().ok())
    })
    .await
    .map_err(|e| format!("保存对话框失败: {}", e))?;
    let Some(dest) = dest else {
        return Ok(None);
    };
    state
        .logstore
        .export_diagnostic_bundle(&dest, &state.config_path)?;
    system_log(&app, "INFO", &format!("诊断包已导出: {}", dest.display()));
    Ok(Some(dest.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn open_log_dir(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = state.logstore.log_dir().to_path_buf();
    let _ = std::fs::create_dir_all(&dir);
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| format!("打开日志目录失败: {}", e))
}

#[tauri::command]
pub fn open_config_dir(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = state
        .config_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(config::default_data_dir);
    let _ = std::fs::create_dir_all(&dir);
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| format!("打开配置目录失败: {}", e))
}

// ---------------------------------------------------------------------------
// TLS
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn generate_self_signed_cert(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    dir: Option<String>,
    hostnames: Vec<String>,
) -> Result<tls::GeneratedCert, String> {
    let target_dir = dir.or_else(|| {
        state
            .config_path
            .parent()
            .map(|p| p.join("certs").to_string_lossy().to_string())
    });
    let res = tauri::async_runtime::spawn_blocking(move || tls::generate_self_signed(target_dir, hostnames))
        .await
        .map_err(|e| format!("生成证书失败: {}", e))??;
    system_log(&app, "INFO", "已生成自签名证书");
    Ok(res)
}

#[tauri::command]
pub async fn validate_tls_files(cert_path: String, key_path: String) -> Result<(), String> {
    tls::validate_tls_files(&cert_path, &key_path).await
}

// ---------------------------------------------------------------------------
// Window helpers
// ---------------------------------------------------------------------------


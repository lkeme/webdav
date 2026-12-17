//! Persistent configuration model, validation and atomic file storage.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const APP_DATA_FOLDER: &str = "WebDAVServer";
pub const CONFIG_FILE_NAME: &str = "config.json";

// ---------------------------------------------------------------------------
// Server settings
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct HttpsConfig {
    pub enabled: bool,
    pub cert_path: String,
    pub key_path: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AnonymousConfig {
    pub enabled: bool,
    /// URLs / mount ids accessible anonymously. `["*"]` means all mounts.
    pub mounts: Vec<String>,
}

impl Default for AnonymousConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mounts: vec!["*".to_string()],
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct IpFilterConfig {
    pub enabled: bool,
    /// "blacklist" or "whitelist"
    pub mode: String,
    pub entries: Vec<String>,
}

impl Default for IpFilterConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: "blacklist".to_string(),
            entries: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PasswordPolicy {
    pub min_length: u32,
    pub require_letter: bool,
    pub require_digit: bool,
}

impl Default for PasswordPolicy {
    fn default() -> Self {
        Self {
            min_length: 8,
            require_letter: true,
            require_digit: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AuthConfig {
    pub lockout_enabled: bool,
    pub max_attempts: u32,
    pub lockout_minutes: u32,
    pub password_policy: PasswordPolicy,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            lockout_enabled: true,
            max_attempts: 5,
            lockout_minutes: 5,
            password_policy: PasswordPolicy::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ServerSettings {
    pub host: String,
    pub port: u16,
    pub https: HttpsConfig,
    /// 0 means unlimited.
    pub max_upload_mb: u64,
    pub log_retention_days: u32,
    pub auto_start: bool,
    pub close_to_tray: bool,
    pub hide_dot_files: bool,
    pub anonymous: AnonymousConfig,
    pub ip_filter: IpFilterConfig,
    pub auth: AuthConfig,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            host: "0.0.0.0".to_string(),
            port: 9876,
            https: HttpsConfig::default(),
            max_upload_mb: 0,
            log_retention_days: 7,
            auto_start: false,
            close_to_tray: true,
            hide_dot_files: true,
            anonymous: AnonymousConfig::default(),
            ip_filter: IpFilterConfig::default(),
            auth: AuthConfig::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Users
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct UserConfig {
    pub id: String,
    pub username: String,
    pub password_hash: String,
    pub read_only: bool,
    pub enabled: bool,
    /// Allowed mount ids. `["*"]` means all mounts.
    pub mounts: Vec<String>,
    pub created_at: String,
}

impl Default for UserConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            username: String::new(),
            password_hash: String::new(),
            read_only: false,
            enabled: true,
            mounts: vec!["*".to_string()],
            created_at: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Mounts
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MountPermissions {
    pub upload: bool,
    pub mkcol: bool,
    pub delete: bool,
    pub r#move: bool,
    pub copy: bool,
}

impl Default for MountPermissions {
    fn default() -> Self {
        Self {
            upload: true,
            mkcol: true,
            delete: true,
            r#move: true,
            copy: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MountConfig {
    pub id: String,
    pub name: String,
    /// URL path without trailing slash, e.g. `/diskC`.
    pub url_path: String,
    pub local_path: String,
    pub read_only: bool,
    pub enabled: bool,
    pub permissions: MountPermissions,
    pub created_at: String,
}

impl Default for MountConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            url_path: String::new(),
            local_path: String::new(),
            read_only: false,
            enabled: true,
            permissions: MountPermissions::default(),
            created_at: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Extension rules
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RuleAction {
    /// Hidden from listings; direct access returns 404 and writes are rejected.
    Hide,
    /// Visible but reading is forbidden (403).
    DenyRead,
    /// Writing (upload / mkcol / delete / move / copy target) forbidden (403).
    DenyWrite,
    /// Both reading and writing forbidden.
    DenyAll,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RuleScope {
    Global,
    Mount,
    User,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ExtRule {
    pub id: String,
    pub pattern: String,
    pub action: RuleAction,
    pub scope: RuleScope,
    pub scope_id: Option<String>,
    pub enabled: bool,
    pub note: String,
}

impl Default for ExtRule {
    fn default() -> Self {
        Self {
            id: String::new(),
            pattern: String::new(),
            action: RuleAction::Hide,
            scope: RuleScope::Global,
            scope_id: None,
            enabled: true,
            note: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Root config
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub server: ServerSettings,
    pub users: Vec<UserConfig>,
    pub mounts: Vec<MountConfig>,
    pub ext_rules: Vec<ExtRule>,
}

// ---------------------------------------------------------------------------
// Path resolution / persistence
// ---------------------------------------------------------------------------

pub fn default_data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.trim().is_empty() {
            return PathBuf::from(appdata).join(APP_DATA_FOLDER);
        }
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".").join(APP_DATA_FOLDER);
        }
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(APP_DATA_FOLDER)
}

/// Resolve config path: `--config <path>` argument, `WEBDAV_SERVER_CONFIG` env,
/// or `%APPDATA%\WebDAVServer\config.json`.
pub fn resolve_config_path() -> PathBuf {
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--config" && i + 1 < args.len() {
            return PathBuf::from(&args[i + 1]);
        }
        if let Some(rest) = args[i].strip_prefix("--config=") {
            if !rest.is_empty() {
                return PathBuf::from(rest);
            }
        }
        i += 1;
    }
    if let Ok(p) = std::env::var("WEBDAV_SERVER_CONFIG") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    default_data_dir().join(CONFIG_FILE_NAME)
}

pub fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Load config, creating a default file if absent. On corrupt JSON, back up the
/// broken file and fall back to defaults (warning returned for the UI).
pub fn load_or_init(path: &Path) -> (Config, Option<String>) {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Config>(&text) {
            Ok(cfg) => (cfg, None),
            Err(err) => {
                let ts = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
                let backup = path.with_file_name(format!(
                    "{}.corrupt-{}",
                    path.file_name().and_then(|s| s.to_str()).unwrap_or(CONFIG_FILE_NAME),
                    ts
                ));
                let _ = fs::rename(path, &backup);
                let def = Config::default();
                let _ = save_config_atomic(path, &def);
                (
                    def,
                    Some(format!(
                        "配置文件解析失败（{}），原文件已备份为 {}，已恢复默认配置。",
                        err,
                        backup.display()
                    )),
                )
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let def = Config::default();
            let _ = save_config_atomic(path, &def);
            (def, None)
        }
        Err(e) => {
            let def = Config::default();
            (def, Some(format!("读取配置文件失败：{}，使用默认配置。", e)))
        }
    }
}

/// Serialize and write atomically (temp file + fsync + rename).
pub fn save_config_atomic(path: &Path, cfg: &Config) -> Result<(), String> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(p) = parent {
        fs::create_dir_all(p).map_err(|e| format!("创建配置目录失败: {}", e))?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| format!("序列化配置失败: {}", e))?;
    let tmp = path.with_file_name(format!(
        "{}.tmp",
        path.file_name().and_then(|s| s.to_str()).unwrap_or(CONFIG_FILE_NAME)
    ));
    {
        use std::io::Write;
        let mut f = fs::File::create(&tmp).map_err(|e| format!("写入临时配置文件失败: {}", e))?;
        f.write_all(json.as_bytes())
            .map_err(|e| format!("写入临时配置文件失败: {}", e))?;
        f.sync_all().map_err(|e| format!("同步配置文件失败: {}", e))?;
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("替换配置文件失败: {}", e)
    })
}

// ---------------------------------------------------------------------------
// Validation helpers
// ---------------------------------------------------------------------------

pub fn validate_username(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("用户名不能为空".into());
    }
    if n.chars().count() > 64 {
        return Err("用户名长度不能超过 64 个字符".into());
    }
    if n.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("用户名不能包含空白或控制字符".into());
    }
    Ok(n.to_string())
}

pub fn validate_url_path(raw: &str) -> Result<String, String> {
    let mut p = raw.trim().to_string();
    if p.is_empty() {
        return Err("URL 路径不能为空".into());
    }
    if !p.starts_with('/') {
        p.insert(0, '/');
    }
    while p.len() > 1 && p.ends_with('/') {
        p.pop();
    }
    if p == "/" {
        return Err("URL 路径不能是根路径 /".into());
    }
    for seg in p[1..].split('/') {
        if seg.is_empty() {
            return Err("URL 路径不能包含连续的斜杠".into());
        }
        if seg.len() > 64 {
            return Err("URL 路径单段长度不能超过 64".into());
        }
        if !seg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("URL 路径仅允许字母、数字、-、_ 与 /".into());
        }
    }
    Ok(p)
}

pub fn normalize_username_key(s: &str) -> String {
    s.trim().to_lowercase()
}

/// Validate entire config (used on import). Returns error string on first issue.
pub fn validate_config(cfg: &Config) -> Result<(), String> {
    validate_server_settings(&cfg.server)?;
    let mut seen_users = std::collections::HashSet::new();
    for u in &cfg.users {
        let uname = validate_username(&u.username)?;
        if !seen_users.insert(normalize_username_key(&uname)) {
            return Err(format!("用户名重复: {}", uname));
        }
        if u.password_hash.trim().is_empty() {
            return Err(format!("用户 {} 缺少密码哈希", uname));
        }
    }
    let mut seen_paths = std::collections::HashSet::new();
    let mount_ids: std::collections::HashSet<&str> =
        cfg.mounts.iter().map(|m| m.id.as_str()).collect();
    for m in &cfg.mounts {
        if m.id.trim().is_empty() {
            return Err("挂载点缺少 id".into());
        }
        let p = validate_url_path(&m.url_path)?;
        if !seen_paths.insert(p.to_lowercase()) {
            return Err(format!("URL 路径重复: {}", p));
        }
        if m.local_path.trim().is_empty() {
            return Err(format!("挂载点 {} 缺少本地路径", m.name));
        }
    }
    let user_ids: std::collections::HashSet<&str> =
        cfg.users.iter().map(|u| u.id.as_str()).collect();
    for r in &cfg.ext_rules {
        if r.pattern.trim().is_empty() {
            return Err("后缀规则的匹配模式不能为空".into());
        }
        match r.scope {
            RuleScope::Global => {}
            RuleScope::Mount => match r.scope_id.as_deref() {
                Some(id) if mount_ids.contains(id) => {}
                _ => return Err(format!("规则 {} 引用了不存在的挂载点", r.pattern)),
            },
            RuleScope::User => match r.scope_id.as_deref() {
                Some(id) if user_ids.contains(id) => {}
                _ => return Err(format!("规则 {} 引用了不存在的账号", r.pattern)),
            },
        }
    }
    Ok(())
}

pub fn validate_server_settings(s: &ServerSettings) -> Result<(), String> {
    let host = s.host.trim();
    if host.is_empty() {
        return Err("监听地址不能为空".into());
    }
    if host != "localhost" && host.parse::<std::net::IpAddr>().is_err() {
        return Err("监听地址必须是有效的 IP 地址".into());
    }
    if s.port == 0 {
        return Err("端口必须在 1-65535 之间".into());
    }
    if s.https.enabled {
        if s.https.cert_path.trim().is_empty() || s.https.key_path.trim().is_empty() {
            return Err("已启用 HTTPS，请先配置证书与私钥文件".into());
        }
        if !Path::new(s.https.cert_path.trim()).is_file() {
            return Err(format!("证书文件不存在: {}", s.https.cert_path));
        }
        if !Path::new(s.https.key_path.trim()).is_file() {
            return Err(format!("私钥文件不存在: {}", s.https.key_path));
        }
    }
    if s.log_retention_days < 1 || s.log_retention_days > 365 {
        return Err("日志保留天数需在 1-365 之间".into());
    }
    if s.auth.max_attempts < 1 || s.auth.max_attempts > 100 {
        return Err("登录失败锁定次数需在 1-100 之间".into());
    }
    if s.auth.lockout_minutes < 1 || s.auth.lockout_minutes > 1440 {
        return Err("锁定时长需在 1-1440 分钟之间".into());
    }
    if s.auth.password_policy.min_length < 4 || s.auth.password_policy.min_length > 128 {
        return Err("密码最小长度需在 4-128 之间".into());
    }
    if s.ip_filter.enabled {
        if s.ip_filter.mode != "blacklist" && s.ip_filter.mode != "whitelist" {
            return Err("IP 过滤模式无效".into());
        }
        for line in &s.ip_filter.entries {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            crate::rules::parse_ip_entry(t)
                .ok_or_else(|| format!("IP 过滤条目格式无效: {}", t))?;
        }
    }
    Ok(())
}

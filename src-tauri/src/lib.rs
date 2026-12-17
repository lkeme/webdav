//! WebDAV Server GUI — Tauri 2 backend entry point.

pub mod auth;
mod commands;
mod config;
mod filesystem;
mod lifecycle;
mod logstore;
mod rules;
mod sandbox;
mod server;
mod tls;

use config::{resolve_config_path, Config};
use lifecycle::ServerManager;
use logstore::LogStore;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use tauri::Manager;

static TRAY_HANDLES: Mutex<Option<TrayHandles>> = Mutex::new(None);

pub struct TrayHandles {
    pub status_item: tauri::menu::MenuItem<tauri::Wry>,
    pub start_item: tauri::menu::MenuItem<tauri::Wry>,
    pub stop_item: tauri::menu::MenuItem<tauri::Wry>,
}

pub struct AppState {
    pub config_path: PathBuf,
    pub config: Mutex<Config>,
    pub live: Arc<RwLock<Arc<server::LiveSnapshot>>>,
    pub shared: Arc<server::ServerShared>,
    pub manager: Arc<ServerManager>,
    pub logstore: Arc<LogStore>,
    pub startup_warning: Mutex<Option<String>>,
    pub is_exiting: std::sync::atomic::AtomicBool,
    pub tray_hint_shown: std::sync::atomic::AtomicBool,
}

impl AppState {
    pub fn snapshot_config(&self) -> Config {
        self.config.lock().unwrap().clone()
    }
}

/// Record a log entry; the store's installed emitter forwards it to the UI.
pub fn emit_log(_app: &tauri::AppHandle, store: &LogStore, entry: logstore::LogEntry) {
    let _ = store.push(entry);
}

pub fn system_log(app: &tauri::AppHandle, level: &str, message: &str) {
    if let Some(state) = app.try_state::<AppState>() {
        let entry = logstore::LogEntry {
            time: config::now_string(),
            level: level.to_string(),
            client_ip: String::new(),
            username: String::new(),
            method: String::new(),
            path: String::new(),
            status: 0,
            duration_ms: 0,
            message: message.to_string(),
            kind: "system".to_string(),
        };
        emit_log(app, &state.logstore, entry);
    }
    log::info!("[system:{}] {}", level, message);
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    register_app_user_model_id();
    let config_path = resolve_config_path();
    let (cfg, mut warning) = config::load_or_init(&config_path);

    let log_dir = config_path
        .parent()
        .map(|p| p.join("logs"))
        .unwrap_or_else(|| config::default_data_dir().join("logs"));
    let logstore = Arc::new(LogStore::new(log_dir.clone(), cfg.server.log_retention_days));

    let live = Arc::new(RwLock::new(Arc::new(server::LiveSnapshot::from_config(
        cfg.clone(),
    ))));
    let shared = Arc::new(server::ServerShared::new(live.clone(), logstore.clone()));
    let manager = Arc::new(ServerManager::new(shared.clone()));

    // First-run bootstrap: if there are no users at all, create a default admin
    // account with a random password so the server is secure by default.
    let mut cfg = cfg;
    if cfg.users.is_empty() {
        let pwd = generate_random_password(14);
        match auth::hash_password(&pwd) {
            Ok(hash) => {
                cfg.users.push(config::UserConfig {
                    id: uuid::Uuid::new_v4().to_string(),
                    username: "admin".to_string(),
                    password_hash: hash,
                    read_only: false,
                    enabled: true,
                    mounts: vec!["*".to_string()],
                    created_at: config::now_string(),
                });
                let _ = config::save_config_atomic(&config_path, &cfg);
                server::replace_live(&live, cfg.clone());
                let msg = format!(
                    "首次启动已创建默认管理员账号 admin，初始密码：{}（请在「账号管理」中及时修改）",
                    pwd
                );
                logstore.push(logstore::LogEntry {
                    time: config::now_string(),
                    level: "WARN".to_string(),
                    client_ip: String::new(),
                    username: String::new(),
                    method: String::new(),
                    path: String::new(),
                    status: 0,
                    duration_ms: 0,
                    message: msg.clone(),
                    kind: "system".to_string(),
                });
                warning = Some(match warning {
                    Some(w) => format!("{}；{}", w, msg),
                    None => msg,
                });
            }
            Err(e) => {
                warning = Some(match warning {
                    Some(w) => format!("{}；初始化管理员失败: {}", w, e),
                    None => format!("初始化管理员失败: {}", e),
                });
            }
        }
    }

    // Clean old log files once on startup.
    logstore.cleanup_old_logs();

    let state = AppState {
        config_path: config_path.clone(),
        config: Mutex::new(cfg.clone()),
        live: live.clone(),
        shared: shared.clone(),
        manager: manager.clone(),
        logstore: logstore.clone(),
        startup_warning: Mutex::new(warning),
        is_exiting: std::sync::atomic::AtomicBool::new(false),
        tray_hint_shown: std::sync::atomic::AtomicBool::new(false),
    };

    let auto_start_settings = cfg.server.clone();
    let manager_for_setup = manager.clone();
    let logstore_for_setup = logstore.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .setup(move |app| {
            let handle = app.handle().clone();

            // Forward every newly recorded entry (access + system) to the frontend.
            {
                let emit_handle = handle.clone();
                logstore_for_setup.set_emitter(Some(Box::new(move |entry| {
                    use tauri::Emitter;
                    let _ = emit_handle.emit("log-entry", entry);
                })));
            }

            // Auto-start server if enabled in config.
            if auto_start_settings.auto_start {
                let h = handle.clone();
                let mgr = manager_for_setup.clone();
                tauri::async_runtime::spawn(async move {
                    match mgr.start(auto_start_settings).await {
                        Ok(status) => {
                            use tauri::Emitter;
                            let _ = h.emit("server-status", &status);
                            system_log(&h, "INFO", "服务已按配置自动启动");
                        }
                        Err(e) => {
                            system_log(&h, "ERROR", &format!("自动启动失败: {}", e));
                            let _ = notify_error(&h, &format!("自动启动失败: {}", e));
                        }                    }
                });
            }

            // Create tray icon with menu.
            if let Err(e) = setup_tray(&handle) {
                log::warn!("创建托盘图标失败: {}", e);
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                if let Some(state) = app.try_state::<AppState>() {
                    // If exiting via tray "quit", allow the close.
                    if state.is_exiting.load(std::sync::atomic::Ordering::SeqCst) {
                        return;
                    }
                    let close_to_tray = state.config.lock().unwrap().server.close_to_tray;
                    if close_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                        if !state
                            .tray_hint_shown
                            .swap(true, std::sync::atomic::Ordering::SeqCst)
                        {
                            let _ = notify_error(
                                app,
                                "程序已最小化到托盘，服务继续在后台运行。单击托盘图标可重新打开。",
                            );
                        }
                    } else {
                        // Closing the window exits the app: stop the server.
                        state.is_exiting.store(true, std::sync::atomic::Ordering::SeqCst);
                        state.manager.signal_shutdown_blocking();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::get_startup_warning,
            commands::dismiss_startup_warning,
            commands::get_server_status,
            commands::get_stats,
            commands::start_server,
            commands::stop_server,
            commands::restart_server,
            commands::save_settings,
            commands::list_interfaces,
            commands::pick_folder,
            commands::test_mount_path,
            commands::get_mounts_health,
            commands::preview_mount_dir,
            commands::open_local_folder,
            commands::test_pattern,
            commands::evaluate_rules_preview,
            commands::get_templates,
            // users
            commands::add_user,
            commands::update_user,
            commands::delete_user,
            commands::set_user_password,
            commands::get_lockouts,
            commands::unlock_user,
            // mounts
            commands::add_mount,
            commands::update_mount,
            commands::delete_mount,
            commands::toggle_mount,
            // ext rules
            commands::add_rule,
            commands::update_rule,
            commands::delete_rule,
            commands::toggle_rule,
            commands::add_rule_from_template,
            // config io
            commands::export_config,
            commands::import_config,
            commands::export_logs,
            commands::export_diagnostics,
            commands::open_log_dir,
            commands::open_config_dir,
            commands::get_logs,
            commands::clear_logs,
            // tls
            commands::generate_self_signed_cert,
            commands::validate_tls_files,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

// On process exit the runtime tears down the server task; explicit stop is
// performed by tray "quit" / exit_app command before calling app.exit(0).

fn generate_random_password(len: usize) -> String {
    use rand_like::random_bytes;
    const LOWER: &[u8] = b"abcdefghjkmnpqrstuvwxyz";
    const UPPER: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ";
    const DIGITS: &[u8] = b"23456789";
    const ALL: &[u8] = b"abcdefghjkmnpqrstuvwxyzABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let mut out = Vec::with_capacity(len);
    // Guarantee at least one letter and one digit.
    out.push(LOWER[(random_bytes(1)[0] as usize) % LOWER.len()]);
    out.push(UPPER[(random_bytes(1)[0] as usize) % UPPER.len()]);
    out.push(DIGITS[(random_bytes(1)[0] as usize) % DIGITS.len()]);
    while out.len() < len.max(4) {
        out.push(ALL[(random_bytes(1)[0] as usize) % ALL.len()]);
    }
    // Shuffle
    let rand = random_bytes(out.len());
    for i in (1..out.len()).rev() {
        let j = (rand[i] as usize) % (i + 1);
        out.swap(i, j);
    }
    String::from_utf8(out).unwrap_or_else(|_| "Webdav12345".to_string())
}

/// Minimal OS CSPRNG wrapper using getrandom through uuid v4 as entropy source
/// for the fallback shuffle (password generation). We use a tiny helper to
/// avoid an extra dependency: UUID v4 is drawn from the OS CSPRNG.
mod rand_like {
    pub fn random_bytes(len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len.max(16));
        while out.len() < len {
            let u = uuid::Uuid::new_v4();
            out.extend_from_slice(u.as_bytes());
        }
        out.truncate(len);
        out
    }
}

/// Windows AppUserModelID used to attribute toast notifications to this app.
const APP_USER_MODEL_ID: &str = "WebDAVServer.Desktop";

/// Register the AppUserModelID under HKCU so Windows shows our app name and icon
/// on toast notifications even for a portable single-file exe (no installer).
/// Idempotent; silently ignored on non-Windows or on registry failure.
fn register_app_user_model_id() {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegCreateKeyW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, REG_SZ,
        };

        fn wide(s: &str) -> Vec<u16> {
            s.encode_utf16().chain(std::iter::once(0)).collect()
        }

        let subkey = wide(&format!(
            "Software\\Classes\\AppUserModelId\\{}",
            APP_USER_MODEL_ID
        ));
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, subkey.as_ptr(), &mut hkey) };
        if rc != ERROR_SUCCESS {
            return;
        }
        let set = |name: &str, value: &str| {
            let n = wide(name);
            let v = wide(value);
            unsafe {
                RegSetValueExW(
                    hkey,
                    n.as_ptr(),
                    0,
                    REG_SZ,
                    v.as_ptr() as *const u8,
                    (v.len() * 2) as u32,
                );
            }
        };
        set("DisplayName", "WebDAV Server");
        // Windows needs a real PNG/ICO file for IconUri. The app is distributed as a
        // single exe, so extract the embedded 128x128 icon into the data dir once.
        if let Some(icon) = extract_notification_icon() {
            set("IconUri", &icon.to_string_lossy());
        }
        unsafe { RegCloseKey(hkey) };
    }
}

/// Write the embedded notification icon into the data dir and return its path.
#[cfg(target_os = "windows")]
fn extract_notification_icon() -> Option<std::path::PathBuf> {
    const ICON_PNG: &[u8] = include_bytes!("../icons/128x128.png");
    let dir = config::default_data_dir().join("icons");
    let path = dir.join("app.png");
    let up_to_date = std::fs::metadata(&path)
        .map(|m| m.len() == ICON_PNG.len() as u64)
        .unwrap_or(false);
    if !up_to_date {
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::write(&path, ICON_PNG).ok()?;
    }
    Some(path)
}

/// Show a native toast notification, attributed to this app on Windows.
#[cfg(target_os = "windows")]
fn notify_error(_app: &tauri::AppHandle, message: &str) -> Result<(), String> {
    tauri_winrt_notification::Toast::new(APP_USER_MODEL_ID)
        .title("WebDAV Server")
        .text1(message)
        .show()
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "windows"))]
fn notify_error(_app: &tauri::AppHandle, _message: &str) -> Result<(), String> {
    Ok(())
}

fn setup_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let status_item = MenuItem::with_id(app, "tray-status", "状态：已停止", false, None::<&str>)?;
    let start_item = MenuItem::with_id(app, "tray-start", "启动服务", true, None::<&str>)?;
    let stop_item = MenuItem::with_id(app, "tray-stop", "停止服务", false, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let show_item = MenuItem::with_id(app, "tray-show", "打开主界面", true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "tray-quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&status_item, &start_item, &stop_item, &sep1, &show_item, &sep2, &quit_item],
    )?;

    *TRAY_HANDLES.lock().unwrap() = Some(TrayHandles {
        status_item,
        start_item,
        stop_item,
    });

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("WebDAV Server · 已停止")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let id: &str = event.id().as_ref();
            match id {
                "tray-show" => {
                    show_main_window(app);
                }
                "tray-start" => {
                    let app = app.clone();
                    if let Some(state) = app.try_state::<AppState>() {
                        let mgr = state.manager.clone();
                        let settings = state.config.lock().unwrap().server.clone();
                        tauri::async_runtime::spawn(async move {
                            match mgr.start(settings).await {
                                Ok(status) => {
                                    use tauri::Emitter;
                                    let _ = app.emit("server-status", &status);
                                    system_log(&app, "INFO", "服务已启动（托盘）");
                                }
                                Err(e) => {
                                    system_log(&app, "ERROR", &format!("启动失败: {}", e));
                                }
                            }
                        });
                    }
                }
                "tray-stop" => {
                    let app = app.clone();
                    if let Some(state) = app.try_state::<AppState>() {
                        let mgr = state.manager.clone();
                        tauri::async_runtime::spawn(async move {
                            let status = mgr.stop().await;
                            use tauri::Emitter;
                            let _ = app.emit("server-status", &status);
                            system_log(&app, "INFO", "服务已停止（托盘）");
                        });
                    }
                }
                "tray-quit" => {
                    if let Some(state) = app.try_state::<AppState>() {
                        state.is_exiting.store(true, std::sync::atomic::Ordering::SeqCst);
                        let mgr = state.manager.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = mgr.stop().await;
                        });
                    }
                    // Give stop a moment, then exit.
                    let app_clone = app.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(1200));
                        app_clone.exit(0);
                    });
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;

    // Keep tray tooltip / menu / icon in sync with the live server status.
    let watcher_app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last_key = String::new();
        loop {
            let status = {
                match watcher_app.try_state::<AppState>() {
                    Some(state) => state.manager.status(),
                    None => break,
                }
            };
            let key = format!("{:?}|{}|{}", status.status, status.port, status.error.is_some());
            if key != last_key {
                last_key = key;
                apply_tray_status(&watcher_app, &status);
            }
            tokio::time::sleep(std::time::Duration::from_millis(700)).await;
        }
    });

    Ok(())
}

/// Update tray tooltip, icon status dot and menu items from the server status.
fn apply_tray_status(app: &tauri::AppHandle, status: &lifecycle::RuntimeStatus) {
    use lifecycle::ServerStatus;
    let running = status.status == ServerStatus::Running;
    let busy = matches!(status.status, ServerStatus::Starting | ServerStatus::Stopping);

    let (label, dot) = match status.status {
        ServerStatus::Running => (format!("运行中 · :{}", status.port), Some((52u8, 199u8, 130u8))),
        ServerStatus::Error => ("异常".to_string(), Some((232u8, 82u8, 82u8))),
        ServerStatus::Starting => ("启动中…".to_string(), Some((240u8, 180u8, 60u8))),
        ServerStatus::Stopping => ("停止中…".to_string(), Some((240u8, 180u8, 60u8))),
        ServerStatus::Stopped => ("已停止".to_string(), Some((148u8, 154u8, 170u8))),
    };

    if let Some(handles) = TRAY_HANDLES.lock().unwrap().as_ref() {
        let _ = handles.status_item.set_text(format!("状态：{}", label));
        let _ = handles.start_item.set_enabled(!running && !busy);
        let _ = handles.stop_item.set_enabled(running || busy);
    }
    if let Some(tray) = app.tray_by_id("main-tray") {
        let _ = tray.set_tooltip(Some(format!("WebDAV Server · {}", label)));
        if let Some(base) = app.default_window_icon() {
            let icon = with_status_dot(base, dot);
            let _ = tray.set_icon(Some(icon));
        }
    }
}

/// Paint a small status dot onto a copy of the tray icon.
fn with_status_dot(
    base: &tauri::image::Image<'_>,
    dot: Option<(u8, u8, u8)>,
) -> tauri::image::Image<'static> {
    let w = base.width();
    let h = base.height();
    let mut rgba = base.rgba().to_vec();
    if let Some((r, g, b)) = dot {
        let wf = w as f32;
        let hf = h as f32;
        let cx = wf * 0.76;
        let cy = hf * 0.76;
        let rad = (wf * 0.23).max(2.0);
        let border = (wf * 0.07).max(1.0);
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                if d <= rad + border {
                    let idx = ((y * w + x) * 4) as usize;
                    // outer ring: dark outline for contrast on any taskbar
                    let (sr, sg, sb, sa) = if d <= rad {
                        (r as f32, g as f32, b as f32, 1.0f32)
                    } else {
                        let a = ((rad + border - d) / border).clamp(0.0, 1.0);
                        (18.0, 18.0, 24.0, a * 0.85)
                    };
                    let da = rgba[idx + 3] as f32 / 255.0;
                    let oa = sa + da * (1.0 - sa);
                    if oa > 0.0 {
                        let mix = |s: f32, d: u8| -> u8 {
                            ((s * sa + d as f32 * da * (1.0 - sa)) / oa).round().clamp(0.0, 255.0) as u8
                        };
                        rgba[idx] = mix(sr, rgba[idx]);
                        rgba[idx + 1] = mix(sg, rgba[idx + 1]);
                        rgba[idx + 2] = mix(sb, rgba[idx + 2]);
                        rgba[idx + 3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }
    tauri::image::Image::new_owned(rgba, w, h)
}

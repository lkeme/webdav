//! Server lifecycle task: binds TCP listener (HTTP or HTTPS), serves axum router
//! with graceful shutdown, tracks connection count and exposes runtime status.

use crate::config::ServerSettings;
use crate::server::ServerShared;
use axum_server::tls_rustls::RustlsConfig;
use axum_server::Handle;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;

#[derive(Clone, serde::Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ServerStatus {
    Stopped,
    Starting,
    Running,
    Stopping,
    Error,
}

#[derive(Clone, serde::Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    pub status: ServerStatus,
    pub host: String,
    pub port: u16,
    pub https: bool,
    pub urls: Vec<String>,
    pub connections: usize,
    pub error: Option<String>,
    pub started_at: Option<String>,
}

impl RuntimeStatus {
    pub fn stopped() -> Self {
        Self {
            status: ServerStatus::Stopped,
            host: String::new(),
            port: 0,
            https: false,
            urls: Vec::new(),
            connections: 0,
            error: None,
            started_at: None,
        }
    }
}

struct RunningServer {
    shutdown_tx: Option<oneshot::Sender<()>>,
    control: axum_server::Control,
    task: tokio::task::JoinHandle<()>,
    alive: Arc<AtomicBool>,
    started_instant: std::time::Instant,
    host: String,
    port: u16,
    https: bool,
    urls: Vec<String>,
    started_at: String,
}

pub struct ServerManager {
    shared: Arc<ServerShared>,
    runtime: Mutex<Option<RunningServer>>,
    last_status: Arc<Mutex<RuntimeStatus>>,
    stopped_flag: AtomicBool,
}

impl ServerManager {
    pub fn new(shared: Arc<ServerShared>) -> Self {
        Self {
            shared,
            runtime: Mutex::new(None),
            last_status: Arc::new(Mutex::new(RuntimeStatus::stopped())),
            stopped_flag: AtomicBool::new(true),
        }
    }

    pub fn status(&self) -> RuntimeStatus {
        let guard = self.runtime.lock().unwrap();
        if let Some(r) = guard.as_ref() {
            // The serve task may have exited (e.g. accept loop error) while the
            // slot is still set; report Error instead of a phantom Running state.
            if !r.alive.load(Ordering::SeqCst) {
                let st = self.last_status.lock().unwrap().clone();
                if st.status != ServerStatus::Running && st.status != ServerStatus::Stopping {
                    return st;
                }
                return RuntimeStatus::stopped();
            }
            RuntimeStatus {
                status: ServerStatus::Running,
                host: r.host.clone(),
                port: r.port,
                https: r.https,
                urls: r.urls.clone(),
                connections: r.control.connection_count(),
                error: None,
                started_at: Some(r.started_at.clone()),
            }
        } else {
            drop(guard);
            self.last_status.lock().unwrap().clone()
        }
    }

    /// Seconds since the running server was started (0 when stopped).
    pub fn uptime_seconds(&self) -> u64 {
        let guard = self.runtime.lock().unwrap();
        match guard.as_ref() {
            Some(r) if r.alive.load(Ordering::SeqCst) => r.started_instant.elapsed().as_secs(),
            _ => 0,
        }
    }

    pub fn is_running(&self) -> bool {
        let guard = self.runtime.lock().unwrap();
        match guard.as_ref() {
            Some(r) => r.alive.load(Ordering::SeqCst),
            None => false,
        }
    }

    /// Start the server with the given settings. Returns status snapshot.
    pub async fn start(&self, settings: ServerSettings) -> Result<RuntimeStatus, String> {
        if self.is_running() {
            return Err("服务已在运行中".into());
        }
        crate::config::validate_server_settings(&settings)?;

        // Restore last_status to non-error before spawn? Clear stale error.
        {
            let mut s = self.last_status.lock().unwrap();
            *s = RuntimeStatus::stopped();
        }

        let listener = crate::server::bind_listener(&settings.host, settings.port)?;
        let urls = crate::server::compute_urls(&settings.host, settings.port, settings.https.enabled);
        let local_addr: SocketAddr = listener
            .local_addr()
            .map_err(|e| format!("获取监听地址失败: {}", e))?;

        let router = crate::server::build_router(self.shared.clone());
        let make = router.into_make_service_with_connect_info::<SocketAddr>();

        let control = axum_server::Control::new();
        let handle: Handle<SocketAddr> = Handle::with_control(control.clone());
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

        let https = settings.https.enabled;
        let tls_config = if https {
            let cert = std::fs::read(settings.https.cert_path.trim())
                .map_err(|e| format!("读取证书文件失败: {}", e))?;
            let key = std::fs::read(settings.https.key_path.trim())
                .map_err(|e| format!("读取私钥文件失败: {}", e))?;
            let cfg = RustlsConfig::from_pem(cert, key)
                .await
                .map_err(|e| format!("TLS 证书配置失败: {}", e))?;
            Some(cfg)
        } else {
            None
        };

        let shared_for_task = self.last_status.clone();
        let host_for_task = settings.host.clone();
        let port_for_task = settings.port;
        let alive = Arc::new(AtomicBool::new(true));
        let alive_for_task = alive.clone();
        let task = tokio::spawn(async move {
            // `graceful_shutdown` stops accepting immediately and lets active
            // connections finish (bounded by the grace period passed in stop()).
            let result = if let Some(tls) = tls_config {
                match axum_server::from_tcp_rustls(listener, tls) {
                    Ok(server) => server
                        .handle(handle.clone())
                        .serve(make)
                        .await
                        .map_err(|e| format!("HTTPS 服务错误: {}", e)),
                    Err(e) => Err(format!("创建 HTTPS 服务失败: {}", e)),
                }
            } else {
                match axum_server::from_tcp(listener) {
                    Ok(server) => server
                        .handle(handle.clone())
                        .serve(make)
                        .await
                        .map_err(|e| format!("HTTP 服务错误: {}", e)),
                    Err(e) => Err(format!("创建 HTTP 服务失败: {}", e)),
                }
            };
            drop(shutdown_rx);
            alive_for_task.store(false, Ordering::SeqCst);
            if let Err(err) = &result {
                log::error!("WebDAV server exited with error: {}", err);
                let mut st = shared_for_task.lock().unwrap();
                st.status = ServerStatus::Error;
                st.error = Some(err.clone());
                st.host = host_for_task;
                st.port = port_for_task;
                st.https = https;
            }
            let _ = local_addr;
        });

        {
            let mut guard = self.runtime.lock().unwrap();
            *guard = Some(RunningServer {
                shutdown_tx: Some(shutdown_tx),
                control,
                task,
                alive,
                started_instant: std::time::Instant::now(),
                host: settings.host.clone(),
                port: settings.port,
                https,
                urls: urls.clone(),
                started_at: crate::config::now_string(),
            });
        }
        self.stopped_flag.store(false, Ordering::SeqCst);

        // Give the accept loop a moment to come up and verify bind.
        tokio::time::sleep(Duration::from_millis(80)).await;
        let (startup_error, alive) = {
            let st = self.last_status.lock().unwrap().error.clone();
            let alive = self
                .runtime
                .lock()
                .unwrap()
                .as_ref()
                .map(|r| r.alive.load(Ordering::SeqCst))
                .unwrap_or(false);
            (st, alive)
        };
        if let Some(st) = startup_error {
            // Bind succeeded earlier so this is unexpected, surface it.
            let _ = self.stop().await;
            return Err(st);
        }
        if !alive {
            let _ = self.stop().await;
            return Err("服务启动后立即退出，请检查监听地址与端口".into());
        }

        Ok(RuntimeStatus {
            status: ServerStatus::Running,
            host: settings.host,
            port: settings.port,
            https,
            urls,
            connections: 0,
            error: None,
            started_at: Some(crate::config::now_string()),
        })
    }

    /// Stop the server gracefully. Waits up to 5 seconds then aborts.
    pub async fn stop(&self) -> RuntimeStatus {
        let taken = {
            let mut guard = self.runtime.lock().unwrap();
            guard.take()
        };
        if let Some(mut running) = taken {
            {
                let mut st = self.last_status.lock().unwrap();
                st.status = ServerStatus::Stopping;
            }
            // Trigger graceful shutdown: stop accepting, let connections finish
            // (5s grace), then force-close. When the task returns, the last_status
            // may carry an error recorded by the serving task.
            running.control.graceful_shutdown(Some(Duration::from_secs(5)));
            // Wait for the task to exit, bounded.
            let abort_handle = running.task.abort_handle();
            let joined = tokio::time::timeout(Duration::from_secs(6), running.task).await;
            if joined.is_err() {
                abort_handle.abort();
            }
            // Restore stopped status unless the serving task set an Error state.
            let mut st = self.last_status.lock().unwrap();
            if st.status != ServerStatus::Error {
                *st = RuntimeStatus::stopped();
            }
            if let Some(tx) = running.shutdown_tx.take() {
                let _ = tx.send(());
            }
        } else {
            let mut st = self.last_status.lock().unwrap();
            if st.status != ServerStatus::Error {
                *st = RuntimeStatus::stopped();
            }
        }
        self.stopped_flag.store(true, Ordering::SeqCst);
        self.status()
    }

    pub async fn restart(&self, settings: ServerSettings) -> Result<RuntimeStatus, String> {
        let _ = self.stop().await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        self.start(settings).await
    }

    /// Used on app exit: best-effort synchronous shutdown signal.
    pub fn signal_shutdown_blocking(&self) {
        if let Some(running) = self.runtime.lock().unwrap().as_ref() {
            running.control.graceful_shutdown(Some(Duration::from_millis(500)));
        }
    }
}


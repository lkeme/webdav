//! Structured access log + log file rotation + diagnostics bundle export.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub time: String,
    pub level: String,
    pub client_ip: String,
    pub username: String,
    pub method: String,
    pub path: String,
    pub status: u16,
    pub duration_ms: u64,
    pub message: String,
    pub kind: String, // "access" | "system"
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct LogFilter {
    pub level: Option<String>,
    pub keyword: Option<String>,
    pub limit: Option<usize>,
}

type LogEmitter = Box<dyn Fn(&LogEntry) + Send + Sync>;

pub struct LogStore {
    inner: Mutex<Inner>,
    log_dir: PathBuf,
    retention_days: AtomicU32,
    emitter: std::sync::RwLock<Option<LogEmitter>>,
}

struct Inner {
    ring: VecDeque<LogEntry>,
    cap: usize,
    current_date: String,
}

impl LogStore {
    pub fn new(log_dir: PathBuf, retention_days: u32) -> Self {
        let _ = fs::create_dir_all(&log_dir);
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        Self {
            inner: Mutex::new(Inner {
                ring: VecDeque::with_capacity(4096),
                cap: 4096,
                current_date: today,
            }),
            log_dir,
            retention_days: AtomicU32::new(retention_days.max(1)),
            emitter: std::sync::RwLock::new(None),
        }
    }

    /// Install the callback used to forward newly recorded entries to the UI.
    pub fn set_emitter(&self, emitter: Option<LogEmitter>) {
        *self.emitter.write().unwrap() = emitter;
    }

    /// Update the retention window at runtime and prune logs beyond it.
    pub fn set_retention_days(&self, days: u32) {
        let days = days.max(1);
        if self.retention_days.swap(days, Ordering::SeqCst) != days {
            self.cleanup_old_logs();
        }
    }

    pub fn log_dir(&self) -> &Path {
        &self.log_dir
    }

    pub fn push(&self, entry: LogEntry) -> LogEntry {
        let mut guard = self.inner.lock().unwrap();
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        if guard.current_date != today {
            guard.current_date = today.clone();
            drop(guard);
            self.cleanup_old_logs();
            guard = self.inner.lock().unwrap();
        }
        if guard.ring.len() >= guard.cap {
            guard.ring.pop_front();
        }
        guard.ring.push_back(entry.clone());
        // append to daily log file
        let path = self.log_dir.join(format!("access-{}.log", today));
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
            let line = serde_json::to_string(&entry).unwrap_or_default();
            let _ = writeln!(f, "{}", line);
        }
        drop(guard);
        if let Some(emitter) = self.emitter.read().unwrap().as_ref() {
            emitter(&entry);
        }
        entry
    }

    pub fn cleanup_old_logs(&self) {
        let keep = self.retention_days.load(Ordering::SeqCst) as i64;
        let cutoff = chrono::Local::now().date_naive() - chrono::Duration::days(keep);
        if let Ok(rd) = fs::read_dir(&self.log_dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if let Some(rest) = name.strip_prefix("access-") {
                    if let Some(date_part) = rest.strip_suffix(".log") {
                        if let Ok(d) = chrono::NaiveDate::parse_from_str(date_part, "%Y-%m-%d") {
                            if d < cutoff {
                                let _ = fs::remove_file(e.path());
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn query(&self, filter: &LogFilter) -> Vec<LogEntry> {
        let guard = self.inner.lock().unwrap();
        let kw = filter
            .keyword
            .as_ref()
            .map(|k| k.trim().to_lowercase())
            .filter(|k| !k.is_empty());
        let lvl = filter
            .level
            .as_ref()
            .map(|l| l.trim().to_uppercase())
            .filter(|l| !l.is_empty() && l != "ALL");
        let mut out: Vec<LogEntry> = guard
            .ring
            .iter()
            .rev()
            .filter(|e| {
                if let Some(l) = &lvl {
                    if e.level.to_uppercase() != *l {
                        return false;
                    }
                }
                if let Some(k) = &kw {
                    let hay = format!(
                        "{} {} {} {} {} {} {}",
                        e.client_ip, e.username, e.method, e.path, e.status, e.message, e.kind
                    )
                    .to_lowercase();
                    if !hay.contains(k.as_str()) {
                        return false;
                    }
                }
                true
            })
            .take(filter.limit.unwrap_or(1000).min(5000))
            .cloned()
            .collect();
        // Return chronological ascending for UI display.
        out.reverse();
        out
    }

    pub fn clear_memory(&self) {
        let mut guard = self.inner.lock().unwrap();
        guard.ring.clear();
    }

    /// Export logs as a human-readable text file.
    pub fn export_text(&self, dest: &Path) -> Result<(), String> {
        let entries = self.query(&LogFilter {
            limit: Some(5000),
            ..Default::default()
        });
        let mut buf = String::new();
        for e in entries {
            buf.push_str(&format!(
                "{} [{}] {} {} {} {} {}ms {} {}\n",
                e.time, e.level, e.kind, e.client_ip, e.method, e.path, e.duration_ms, e.status, e.message
            ));
        }
        fs::write(dest, buf).map_err(|e| format!("导出日志失败: {}", e))
    }

    /// Export a diagnostic zip containing config (sanitized), logs and environment info.
    pub fn export_diagnostic_bundle(&self, dest: &Path, config_path: &Path) -> Result<(), String> {
        use std::io::Write as _;
        let file = fs::File::create(dest).map_err(|e| format!("创建诊断包失败: {}", e))?;
        let mut zip = zip::ZipWriter::new(file);
        let opts: zip::write::SimpleFileOptions =
            zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

        // environment info
        let info = format!(
            "WebDAV Server Diagnostic Bundle\nGenerated: {}\nOS: {}\nArch: {}\nApp Version: {}\n",
            chrono::Local::now().to_rfc3339(),
            std::env::consts::OS,
            std::env::consts::ARCH,
            env!("CARGO_PKG_VERSION")
        );
        zip.start_file("environment.txt", opts).map_err(|e| e.to_string())?;
        zip.write_all(info.as_bytes()).map_err(|e| e.to_string())?;

        // sanitized config: password hashes replaced
        if let Ok(text) = fs::read_to_string(config_path) {
            if let Ok(mut cfg) = serde_json::from_str::<crate::config::Config>(&text) {
                for u in &mut cfg.users {
                    u.password_hash = "<redacted>".to_string();
                }
                let safe = serde_json::to_string_pretty(&cfg).unwrap_or_default();
                zip.start_file("config.sanitized.json", opts).map_err(|e| e.to_string())?;
                zip.write_all(safe.as_bytes()).map_err(|e| e.to_string())?;
            }
        }

        // logs
        let entries = self.query(&LogFilter { limit: Some(5000), ..Default::default() });
        let mut logbuf = String::new();
        for e in entries {
            logbuf.push_str(&serde_json::to_string(&e).unwrap_or_default());
            logbuf.push('\n');
        }
        zip.start_file("access-recent.jsonl", opts).map_err(|e| e.to_string())?;
        zip.write_all(logbuf.as_bytes()).map_err(|e| e.to_string())?;

        zip.finish().map_err(|e| format!("写入诊断包失败: {}", e))?;
        Ok(())
    }
}

//! Authentication (HTTP Basic, Argon2id password hashing, lockout policy).

use crate::config::{Config, UserConfig};
use argon2::password_hash::phc::PasswordHash;
use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Hash a plain password using Argon2id (random salt).
pub fn hash_password(plain: &str) -> Result<String, String> {
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(plain.as_bytes())
        .map_err(|e| format!("密码哈希失败: {}", e))?;
    Ok(hash.to_string())
}

pub fn verify_password(plain: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default()
            .verify_password(plain.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

/// Validate a new password against the configured policy. Returns error message.
pub fn validate_password(cfg: &Config, plain: &str) -> Result<(), String> {
    let policy = &cfg.server.auth.password_policy;
    let len = plain.chars().count() as u32;
    if len < policy.min_length {
        return Err(format!("密码长度至少为 {} 位", policy.min_length));
    }
    if policy.require_letter && !plain.chars().any(|c| c.is_alphabetic()) {
        return Err("密码必须包含字母".into());
    }
    if policy.require_digit && !plain.chars().any(|c| c.is_ascii_digit()) {
        return Err("密码必须包含数字".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Lockout tracker
// ---------------------------------------------------------------------------

struct FailureEntry {
    count: u32,
    locked_until: Option<Instant>,
    last_failure: Instant,
}

#[derive(Default)]
pub struct LockoutTracker {
    entries: HashMap<String, FailureEntry>,
}

impl LockoutTracker {
    pub fn new() -> Self {
        Self::default()
    }

    fn key(username: &str) -> String {
        username.trim().to_lowercase()
    }

    fn window(lockout_minutes: u32) -> Duration {
        Duration::from_secs((lockout_minutes.max(1) as u64) * 60)
    }

    pub fn is_locked(&self, username: &str, _lockout_minutes: u32) -> bool {
        match self.entries.get(&Self::key(username)) {
            Some(e) => e.locked_until.is_some_and(|until| until > Instant::now()),
            None => false,
        }
    }

    /// Remaining lock time in seconds if locked.
    pub fn remaining_lock_secs(&self, username: &str) -> u64 {
        match self.entries.get(&Self::key(username)) {
            Some(e) => match e.locked_until {
                Some(until) if until > Instant::now() => {
                    until.duration_since(Instant::now()).as_secs().max(1)
                }
                _ => 0,
            },
            None => 0,
        }
    }

    /// Record one failed attempt. Returns true when the account is now locked.
    pub fn record_failure(&mut self, username: &str, max_attempts: u32, lockout_minutes: u32) -> bool {
        let now = Instant::now();
        let win = Self::window(lockout_minutes);
        // Bound memory against floods of random usernames: drop stale entries.
        if self.entries.len() > 4096 {
            let stale_window = Duration::from_secs(600);
            self.entries.retain(|_, e| {
                e.locked_until.is_some_and(|u| u > now)
                    || now.saturating_duration_since(e.last_failure) < stale_window
            });
        }
        let entry = self.entries.entry(Self::key(username)).or_insert(FailureEntry {
            count: 0,
            locked_until: None,
            last_failure: now,
        });
        if let Some(until) = entry.locked_until {
            if until > now {
                return true;
            }
            entry.locked_until = None;
            entry.count = 0;
        }
        // Sliding window: failures older than one lockout period decay.
        if now.saturating_duration_since(entry.last_failure) > win {
            entry.count = 0;
        }
        entry.count += 1;
        entry.last_failure = now;
        if entry.count >= max_attempts.max(1) {
            entry.count = 0;
            entry.locked_until = Some(now + win);
            true
        } else {
            false
        }
    }

    pub fn record_success(&mut self, username: &str) {
        self.entries.remove(&Self::key(username));
    }

    pub fn unlock(&mut self, username: &str) -> bool {
        self.entries.remove(&Self::key(username)).is_some()
    }

    pub fn locked_accounts(&self) -> Vec<LockedAccountInfo> {
        let now = Instant::now();
        let mut out: Vec<LockedAccountInfo> = self
            .entries
            .iter()
            .filter_map(|(username, entry)| match entry.locked_until {
                Some(until) if until > now => Some(LockedAccountInfo {
                    username: username.clone(),
                    remaining_seconds: until.duration_since(now).as_secs().max(1),
                }),
                _ => None,
            })
            .collect();
        out.sort_by(|a, b| a.username.cmp(&b.username));
        out
    }
}

#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LockedAccountInfo {
    pub username: String,
    pub remaining_seconds: u64,
}

/// A real Argon2 hash used to equalize timing for unknown usernames.
pub fn dummy_password_hash() -> &'static str {
    use std::sync::OnceLock;
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| {
        let random = uuid::Uuid::new_v4().to_string();
        hash_password(&random).unwrap_or_default()
    })
}

/// Look up an enabled account by username (case-insensitive, trimmed).
pub fn find_user<'a>(cfg: &'a Config, username: &str) -> Option<&'a UserConfig> {
    let k = username.trim().to_lowercase();
    cfg.users
        .iter()
        .find(|u| u.username.trim().to_lowercase() == k && u.enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_verify_roundtrip() {
        let h = hash_password("s3cretPass").unwrap();
        assert!(verify_password("s3cretPass", &h));
        assert!(!verify_password("wrong", &h));
    }

    #[test]
    fn lockout_after_max_attempts() {
        let mut t = LockoutTracker::new();
        assert!(!t.is_locked("alice", 5));
        for _ in 0..4 {
            assert!(!t.record_failure("alice", 5, 5));
        }
        assert!(t.record_failure("alice", 5, 5));
        assert!(t.is_locked("alice", 5));
        assert!(t.remaining_lock_secs("alice") > 0);
        t.record_success("alice");
        assert!(!t.is_locked("alice", 5));
    }
}

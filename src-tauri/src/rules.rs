//! Extension rules engine, filename matching, IP filter parsing and ACL helpers.

use crate::config::{ExtRule, RuleAction, RuleScope, ServerSettings, UserConfig};
use ipnet::IpNet;
use std::net::IpAddr;

/// Compiled pattern. Matching is case-insensitive over the whole file name.
#[derive(Debug, Clone)]
pub struct Pattern {
    glob: GlobPattern,
}

#[derive(Debug, Clone)]
enum GlobPattern {
    /// `*.ext` or `ext` -> suffix compare
    Suffix(String),
    /// `prefix*` -> prefix compare
    Prefix(String),
    /// contains `*` or `?`
    Wildcard { pattern: Vec<char> },
    /// `.DS_Store`, `Thumbs.db` -> exact name match
    Exact(String),
}

impl Pattern {
    pub fn new(raw: &str) -> Option<Self> {
        let mut s = raw.trim().to_string();
        if s.is_empty() {
            return None;
        }
        // Convert backslashes to forward slashes not needed for filenames; normalize lower case.
        s = s.to_lowercase();
        // If pattern has no wildcard and starts with '.', it is an exact filename like `.DS_Store`
        // or an extension-only spelling `.tmp`. Treat `.xxx` (no other dot) as suffix.
        let glob = if let Some(rest) = s.strip_prefix('*') {
            // `*.tmp`, `*foo`
            if rest.contains('*') || rest.contains('?') {
                GlobPattern::Wildcard { pattern: format!("*{rest}").chars().collect() }
            } else {
                GlobPattern::Suffix(rest.to_string())
            }
        } else if let Some(rest) = s.strip_suffix('*') {
            if rest.contains('*') || rest.contains('?') {
                GlobPattern::Wildcard { pattern: s.chars().collect() }
            } else {
                GlobPattern::Prefix(rest.to_string())
            }
        } else if s.contains('*') || s.contains('?') {
            GlobPattern::Wildcard { pattern: s.chars().collect() }
        } else if s.starts_with('.') && s.len() > 1 {
            // Dot-prefixed pattern: `.tmp` / `.tar.gz` (extension-style, originally
            // all lowercase) is treated as a suffix; mixed-case names like
            // `.DS_Store` are exact filenames.
            let original_trim = raw.trim();
            if original_trim.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c.is_ascii_digit()) {
                GlobPattern::Suffix(s.clone())
            } else {
                GlobPattern::Exact(s)
            }
        } else {
            GlobPattern::Exact(s)
        };
        Some(Self { glob })
    }

    pub fn matches(&self, name: &str) -> bool {
        let lower = name.to_lowercase();
        match &self.glob {
            GlobPattern::Suffix(sfx) => {
                if sfx.is_empty() {
                    return true;
                }
                lower.ends_with(sfx.as_str()) && lower.len() > sfx.len()
            }
            GlobPattern::Prefix(pfx) => lower.starts_with(pfx.as_str()),
            GlobPattern::Exact(e) => lower == *e,
            GlobPattern::Wildcard { pattern } => wildcard_match(pattern, &lower),
        }
    }

}


/// Wildcard matching supporting `*` (any sequence) and `?` (any single char).
fn wildcard_match(pattern: &[char], text: &str) -> bool {
    let t: Vec<char> = text.chars().collect();
    let (mut p, mut s) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut match_idx = 0usize;
    while s < t.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == t[s]) {
            p += 1;
            s += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            match_idx = s;
            p += 1;
        } else if let Some(st) = star {
            p = st + 1;
            match_idx += 1;
            s = match_idx;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessKind {
    Read,
    /// Create directory / modify existing file / delete / rename / copy target.
    Write,
    /// Listing visibility.
    List,
}

#[derive(Debug, Clone)]
pub struct CompiledRule {
    pub id: String,
    pub pattern: Pattern,
    pub action: RuleAction,
    pub scope: RuleScope,
    pub scope_id: Option<String>,
}

/// Evaluate rules for a given path name. `mount_id` and `user_id` may be `None`
/// when not applicable (e.g. anonymous access has no user id).
/// Returns `true` when access is allowed.
pub fn evaluate(
    rules: &[CompiledRule],
    name: &str,
    mount_id: &str,
    user_id: Option<&str>,
    kind: AccessKind,
) -> bool {
    check_action(rules, name, mount_id, user_id, kind).is_none()
}

/// Returns the first rule action that denies the requested access, if any.
/// `Hide` on Read/List reports as `Hide` so callers can map it to 404.
pub fn check_action(
    rules: &[CompiledRule],
    name: &str,
    mount_id: &str,
    user_id: Option<&str>,
    kind: AccessKind,
) -> Option<RuleAction> {
    for r in rules {
        if !rule_applies(r, mount_id, user_id) {
            continue;
        }
        if !r.pattern.matches(name) {
            continue;
        }
        let denied = match (r.action, kind) {
            (RuleAction::Hide, _) => true,
            (RuleAction::DenyRead, AccessKind::Read) => true,
            (RuleAction::DenyRead, AccessKind::List) => false,
            (RuleAction::DenyRead, AccessKind::Write) => false,
            (RuleAction::DenyWrite, AccessKind::Write) => true,
            (RuleAction::DenyWrite, AccessKind::Read) => false,
            (RuleAction::DenyWrite, AccessKind::List) => false,
            (RuleAction::DenyAll, _) => true,
        };
        if denied {
            return Some(r.action);
        }
    }
    None
}

fn rule_applies(r: &CompiledRule, mount_id: &str, user_id: Option<&str>) -> bool {
    match r.scope {
        RuleScope::Global => true,
        RuleScope::Mount => r.scope_id.as_deref() == Some(mount_id),
        RuleScope::User => match (user_id, r.scope_id.as_deref()) {
            (Some(u), Some(sid)) => u == sid,
            _ => false,
        },
    }
}

pub fn compile_rules(rules: &[ExtRule]) -> Vec<CompiledRule> {
    let mut out = Vec::new();
    for r in rules {
        if !r.enabled {
            continue;
        }
        if let Some(p) = Pattern::new(&r.pattern) {
            out.push(CompiledRule {
                id: r.id.clone(),
                pattern: p,
                action: r.action,
                scope: r.scope,
                scope_id: r.scope_id.clone(),
            });
        }
    }
    out
}

/// Validate pattern syntax (returns normalized error text).
pub fn validate_pattern(raw: &str) -> Result<(), String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("匹配模式不能为空".into());
    }
    if s.len() > 128 {
        return Err("匹配模式过长".into());
    }
    if s.contains('/') || s.contains('\\') || s.contains('\0') {
        return Err("匹配模式只能针对文件名，不能包含路径分隔符".into());
    }
    if s == "*" {
        return Err("匹配模式不能是单独的 *（会匹配所有文件）".into());
    }
    if !s.chars().any(|c| c.is_ascii_graphic() || !c.is_ascii()) {
        return Err("匹配模式包含无效字符".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// User / mount authorization helpers
// ---------------------------------------------------------------------------

/// Check whether user can access mount id. `user` None means anonymous.
pub fn user_can_access_mount(user: Option<&UserConfig>, mount_id: &str) -> bool {
    match user {
        None => true, // anonymous list handled by server-wide anonymous.enabled / mounts
        Some(u) => {
            if !u.enabled {
                return false;
            }
            u.mounts.iter().any(|m| m == "*" || m == mount_id)
        }
    }
}

/// Check whether user can access URL path (used when mount id is known).
pub fn anonymous_can_access(settings: &ServerSettings, mount_id: &str) -> bool {
    if !settings.anonymous.enabled {
        return false;
    }
    settings
        .anonymous
        .mounts
        .iter()
        .any(|m| m == "*" || m == mount_id)
}

// ---------------------------------------------------------------------------
// IP filter
// ---------------------------------------------------------------------------

/// Parse an IP entry: single address (`192.168.1.5`) or CIDR (`192.168.1.0/24`).
pub fn parse_ip_entry(s: &str) -> Option<IpNet> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    if t.contains('/') {
        IpNet::from_str_strict(t).ok()
    } else {
        t.parse::<IpAddr>().ok().map(IpNet::from)
    }
}

use std::str::FromStr;
trait IpNetExt {
    fn from_str_strict(s: &str) -> Result<IpNet, String>;
}
impl IpNetExt for IpNet {
    fn from_str_strict(s: &str) -> Result<IpNet, String> {
        IpNet::from_str(s).map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct IpFilter {
    pub enabled: bool,
    pub allow_mode: bool,
    pub nets: Vec<IpNet>,
}

impl IpFilter {
    pub fn from_settings(s: &ServerSettings) -> Self {
        let nets: Vec<IpNet> = s
            .ip_filter
            .entries
            .iter()
            .filter_map(|e| parse_ip_entry(e))
            .collect();
        Self {
            enabled: s.ip_filter.enabled,
            allow_mode: s.ip_filter.mode == "whitelist",
            nets,
        }
    }

    /// Returns true if the IP is permitted.
    pub fn is_allowed(&self, ip: IpAddr) -> bool {
        if !self.enabled {
            return true;
        }
        let matched = self.nets.iter().any(|n| n.contains(&ip));
        if self.allow_mode {
            matched
        } else {
            !matched
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{RuleAction, RuleScope};

    fn rule(p: &str, a: RuleAction) -> CompiledRule {
        CompiledRule {
            id: "r".into(),
            pattern: Pattern::new(p).unwrap(),
            action: a,
            scope: RuleScope::Global,
            scope_id: None,
        }
    }

    #[test]
    fn pattern_basics() {
        assert!(Pattern::new("*.tmp").unwrap().matches("a.TMP"));
        assert!(Pattern::new("*.tmp").unwrap().matches("foo.tmp"));
        assert!(!Pattern::new("*.tmp").unwrap().matches("foo.tmp.txt"));
        assert!(Pattern::new(".DS_Store").unwrap().matches(".ds_store"));
        assert!(Pattern::new("Thumbs.db").unwrap().matches("THUMBS.DB"));
        assert!(Pattern::new("*.tar.gz").unwrap().matches("x.tar.gz"));
        assert!(Pattern::new("~$*").unwrap().matches("~$doc.docx"));
        assert!(Pattern::new("*.log").unwrap().matches("x.log"));
    }

    #[test]
    fn rule_eval() {
        let rules = vec![
            rule("*.tmp", RuleAction::Hide),
            rule("*.exe", RuleAction::DenyWrite),
        ];
        assert!(!evaluate(&rules, "a.tmp", "m1", Some("u1"), AccessKind::List));
        assert!(!evaluate(&rules, "a.tmp", "m1", Some("u1"), AccessKind::Read));
        assert!(evaluate(&rules, "a.exe", "m1", Some("u1"), AccessKind::Read));
        assert!(!evaluate(&rules, "a.exe", "m1", Some("u1"), AccessKind::Write));
        assert!(evaluate(&rules, "a.txt", "m1", Some("u1"), AccessKind::Write));
    }
}

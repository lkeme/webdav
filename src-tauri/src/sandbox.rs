//! Path sandboxing: URL segment validation, lexical containment, and Windows
//! reparse-point (symlink/junction) escape detection.

use std::path::{Component, Path, PathBuf};

/// Validate one URL path segment decoded to an OS string.
/// Rejects `.` / `..`, NUL, path separators, drive prefixes and trailing dot/space tricks.
pub fn validate_segment(seg: &str) -> Result<(), &'static str> {
    if seg.is_empty() {
        return Err("empty");
    }
    if seg == "." || seg == ".." {
        return Err("dot");
    }
    if seg.contains('\0') || seg.contains('/') || seg.contains('\\') {
        return Err("separator");
    }
    if seg.contains(':') {
        return Err("colon");
    }
    if seg.chars().any(|c| c.is_control()) {
        return Err("control");
    }
    // Windows strips trailing dots/spaces silently → could alias another name.
    if seg.ends_with('.') || seg.ends_with(' ') {
        return Err("trailing");
    }
    // Reserved device names (CON, PRN, AUX, NUL, COM1-9, LPT1-9) with any extension.
    let stem = seg.split('.').next().unwrap_or(seg).trim_end().to_ascii_uppercase();
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
        "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem.as_str()) {
        return Err("reserved");
    }
    if seg.len() > 255 {
        return Err("too-long");
    }
    Ok(())
}

/// Walk every existing component under `base` and reject reparse points (symlinks / junctions).
/// Returns the resolved final path if all intermediate components are plain.
pub fn check_no_reparse_points(base: &Path, rel: &Path) -> Result<PathBuf, &'static str> {
    let mut cur = base.to_path_buf();
    for comp in rel.components() {
        let part = match comp {
            Component::Normal(p) => p,
            Component::CurDir => continue,
            _ => return Err("escape"),
        };
        cur.push(part);
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if is_reparse_or_symlink(&meta) {
                    return Err("reparse");
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // The rest of the path does not exist yet; nothing to resolve.
                return Ok(cur);
            }
            Err(_) => {
                // Other errors (e.g. not a directory in the middle): let OS call surface it.
                return Ok(cur);
            }
        }
    }
    Ok(cur)
}

fn is_reparse_or_symlink(meta: &std::fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

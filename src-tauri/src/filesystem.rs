//! Guarded local filesystem: path sandboxing, reparse-point protection,
//! extension rules enforcement, mount permissions, write locks and upload limits.

use crate::config::MountPermissions;
use crate::rules::{self, AccessKind, CompiledRule};
use crate::sandbox;
use bytes::Bytes;
use dav_server::davpath::DavPath;
use dav_server::fs::{
    DavDirEntry, DavFile, DavMetaData, FsError, FsFuture, FsResult, FsStream, GuardedFileSystem,
    OpenOptions, ReadDirMeta,
};
use dav_server::localfs::LocalFs;
use futures_util::stream::{self as fstream, StreamExt};
use std::collections::hash_map::DefaultHasher;
use std::fmt;
use std::future::Future;
use std::hash::{Hash, Hasher};
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::SystemTime;
use tokio::sync::{Mutex, OwnedMutexGuard};

/// Per-request credentials / authorization context.
#[derive(Clone, Debug)]
pub struct DavCreds {
    #[allow(dead_code)]
    pub username: String,
    pub user_id: Option<String>,
    pub read_only: bool,
    pub can_upload: bool,
    pub can_mkcol: bool,
    pub can_delete: bool,
    pub can_move: bool,
    pub can_copy: bool,
    #[allow(dead_code)]
    pub is_anonymous: bool,
}

impl DavCreds {
    pub fn anonymous() -> Self {
        Self {
            username: String::new(),
            user_id: None,
            read_only: true,
            can_upload: false,
            can_mkcol: false,
            can_delete: false,
            can_move: false,
            can_copy: false,
            is_anonymous: true,
        }
    }

    pub fn from_mount(
        username: String,
        user_id: String,
        mount_read_only: bool,
        user_read_only: bool,
        perms: &MountPermissions,
    ) -> Self {
        let read_only = mount_read_only || user_read_only;
        Self {
            username,
            user_id: Some(user_id),
            read_only,
            can_upload: !read_only && perms.upload,
            can_mkcol: !read_only && perms.mkcol,
            can_delete: !read_only && perms.delete,
            can_move: !read_only && perms.r#move,
            can_copy: !read_only && perms.copy,
            is_anonymous: false,
        }
    }
}

/// Striped async mutex table keyed by mount + lowercase relative path.
pub struct PathLocks {
    stripes: Vec<Arc<Mutex<()>>>,
}

impl PathLocks {
    pub fn new(stripes: usize) -> Self {
        let n = stripes.max(1);
        Self {
            stripes: (0..n).map(|_| Arc::new(Mutex::new(()))).collect(),
        }
    }

    fn index(&self, key: &str) -> usize {
        let mut h = DefaultHasher::new();
        key.to_lowercase().hash(&mut h);
        (h.finish() as usize) % self.stripes.len()
    }

    pub async fn lock(&self, key: &str) -> OwnedMutexGuard<()> {
        let i = self.index(key);
        self.stripes[i].clone().lock_owned().await
    }

    /// Lock two keys in a deterministic order to avoid deadlocks.
    pub async fn lock_pair(
        &self,
        a: &str,
        b: &str,
    ) -> (OwnedMutexGuard<()>, Option<OwnedMutexGuard<()>>) {
        let ia = self.index(a);
        let ib = self.index(b);
        if ia == ib {
            let g = self.stripes[ia].clone().lock_owned().await;
            (g, None)
        } else if ia < ib {
            let g1 = self.stripes[ia].clone().lock_owned().await;
            let g2 = self.stripes[ib].clone().lock_owned().await;
            (g1, Some(g2))
        } else {
            let g1 = self.stripes[ib].clone().lock_owned().await;
            let g2 = self.stripes[ia].clone().lock_owned().await;
            (g1, Some(g2))
        }
    }
}

#[derive(Clone)]
pub struct GuardedMountFs {
    inner: LocalFs,
    base_dir: PathBuf,
    mount_id: String,
    rules: Arc<Vec<CompiledRule>>,
    hide_dot_files: bool,
    max_upload_bytes: Option<u64>,
    locks: Arc<PathLocks>,
}

impl GuardedMountFs {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        inner: LocalFs,
        base_dir: PathBuf,
        mount_id: String,
        rules: Arc<Vec<CompiledRule>>,
        hide_dot_files: bool,
        max_upload_bytes: Option<u64>,
        locks: Arc<PathLocks>,
    ) -> Self {
        Self {
            inner,
            base_dir,
            mount_id,
            rules,
            hide_dot_files,
            max_upload_bytes,
            locks,
        }
    }

    fn check_rules(
        &self,
        segs: &[String],
        creds: &DavCreds,
        kind: AccessKind,
    ) -> FsResult<()> {
        let user_id = creds.user_id.as_deref();
        for seg in segs {
            if self.hide_dot_files && seg.starts_with('.') {
                return Err(match kind {
                    AccessKind::Write => FsError::Forbidden,
                    _ => FsError::NotFound,
                });
            }
            if let Some(action) =
                rules::check_action(&self.rules, seg, &self.mount_id, user_id, kind)
            {
                // Hide => 404 for read/list; DenyWrite/DenyRead/DenyAll => 403.
                let is_not_found = matches!(action, crate::config::RuleAction::Hide)
                    && !matches!(kind, AccessKind::Write);
                return Err(if is_not_found {
                    FsError::NotFound
                } else {
                    FsError::Forbidden
                });
            }
        }
        Ok(())
    }

    fn check_reparse(&self, rel: &Path, as_not_found: bool) -> FsResult<()> {
        match sandbox::check_no_reparse_points(&self.base_dir, rel) {
            Ok(_) => Ok(()),
            Err(_) => Err(if as_not_found {
                FsError::NotFound
            } else {
                FsError::Forbidden
            }),
        }
    }
}

/// Parse a (prefix-stripped) DavPath into validated segments and an OS relative path.
fn parse_rel(path: &DavPath) -> FsResult<(Vec<String>, PathBuf, String)> {
    let bytes = path.as_bytes();
    let s = std::str::from_utf8(bytes).map_err(|_| FsError::Forbidden)?;
    if s.is_empty() || s == "/" {
        return Ok((Vec::new(), PathBuf::new(), String::new()));
    }
    let trimmed = s.trim_start_matches('/').trim_end_matches('/');
    if trimmed.is_empty() {
        return Ok((Vec::new(), PathBuf::new(), String::new()));
    }
    let mut segs = Vec::new();
    let mut rel = PathBuf::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() {
            return Err(FsError::Forbidden);
        }
        sandbox::validate_segment(seg).map_err(|_| FsError::Forbidden)?;
        segs.push(seg.to_string());
        rel.push(seg);
    }
    let key = segs.join("/");
    Ok((segs, rel, key))
}

fn key_for(mount_id: &str, key: &str) -> String {
    format!("{}:{}", mount_id, key)
}

// ---------------------------------------------------------------------------
// Limited upload file wrapper
// ---------------------------------------------------------------------------

struct LimitedFile {
    inner: Option<Box<dyn DavFile>>,
    full_path: PathBuf,
    written: u64,
    max: Option<u64>,
    existed: bool,
    // Held until the upload finishes so concurrent writes to the same path serialize.
    _lock: Option<OwnedMutexGuard<()>>,
}

impl fmt::Debug for LimitedFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LimitedFile")
            .field("written", &self.written)
            .field("max", &self.max)
            .finish()
    }
}

impl LimitedFile {
    fn abort(&mut self) {
        self.inner.take();
        // Only remove files this upload created; never delete a pre-existing file.
        if !self.existed {
            let _ = std::fs::remove_file(&self.full_path);
        }
    }

    fn check_add(&mut self, n: u64) -> FsResult<()> {
        if let Some(max) = self.max {
            if self.written.saturating_add(n) > max {
                self.abort();
                return Err(FsError::TooLarge);
            }
        }
        self.written = self.written.saturating_add(n);
        Ok(())
    }
}

impl DavFile for LimitedFile {
    fn metadata(&'_ mut self) -> FsFuture<'_, Box<dyn DavMetaData>> {
        Box::pin(async move {
            match self.inner.as_mut() {
                Some(f) => f.metadata().await,
                None => Err(FsError::GeneralFailure),
            }
        })
    }

    fn write_bytes(&'_ mut self, buf: Bytes) -> FsFuture<'_, ()> {
        Box::pin(async move {
            self.check_add(buf.len() as u64)?;
            match self.inner.as_mut() {
                Some(f) => f.write_bytes(buf).await,
                None => Err(FsError::GeneralFailure),
            }
        })
    }

    fn write_buf(&'_ mut self, buf: Box<dyn bytes::Buf + Send>) -> FsFuture<'_, ()> {
        Box::pin(async move {
            self.check_add(buf.remaining() as u64)?;
            match self.inner.as_mut() {
                Some(f) => f.write_buf(buf).await,
                None => Err(FsError::GeneralFailure),
            }
        })
    }

    fn read_bytes(&'_ mut self, count: usize) -> FsFuture<'_, Bytes> {
        Box::pin(async move {
            match self.inner.as_mut() {
                Some(f) => f.read_bytes(count).await,
                None => Err(FsError::GeneralFailure),
            }
        })
    }

    fn seek(&'_ mut self, pos: SeekFrom) -> FsFuture<'_, u64> {
        Box::pin(async move {
            match self.inner.as_mut() {
                Some(f) => f.seek(pos).await,
                None => Err(FsError::GeneralFailure),
            }
        })
    }

    fn flush(&'_ mut self) -> FsFuture<'_, ()> {
        Box::pin(async move {
            match self.inner.as_mut() {
                Some(f) => f.flush().await,
                None => Err(FsError::GeneralFailure),
            }
        })
    }
}

// ---------------------------------------------------------------------------
// GuardedFileSystem implementation
// ---------------------------------------------------------------------------

impl GuardedFileSystem<DavCreds> for GuardedMountFs {
    fn open<'a>(
        &'a self,
        path: &'a DavPath,
        options: OpenOptions,
        credentials: &'a DavCreds,
    ) -> FsFuture<'a, Box<dyn DavFile>> {
        let this = self.clone();
        let creds = credentials.clone();
        Box::pin(async move {
            let (segs, rel, key) = parse_rel(path)?;
            let truncate = options.truncate;
            let is_write = options.write
                || options.create
                || truncate
                || options.append
                || options.create_new;
            if is_write {
                if creds.read_only || !creds.can_upload {
                    return Err(FsError::Forbidden);
                }
                this.check_rules(&segs, &creds, AccessKind::Write)?;
                this.check_reparse(&rel, false)?;
                if let Some(max) = this.max_upload_bytes {
                    if let Some(size) = options.size {
                        if size > max {
                            return Err(FsError::TooLarge);
                        }
                    }
                }
                let full_key = key_for(&this.mount_id, &key);
                let guard = this.locks.lock(&full_key).await;
                let full = this.base_dir.join(&rel);
                let existed = full.exists();
                let file = <LocalFs as GuardedFileSystem<()>>::open(
                    &this.inner, path, options, &(),
                )
                .await?;
                Ok(Box::new(LimitedFile {
                    inner: Some(file),
                    full_path: full,
                    written: 0,
                    max: this.max_upload_bytes,
                    existed: existed && !truncate,
                    _lock: Some(guard),
                }) as Box<dyn DavFile>)
            } else {
                this.check_rules(&segs, &creds, AccessKind::Read)?;
                this.check_reparse(&rel, true)?;
                <LocalFs as GuardedFileSystem<()>>::open(&this.inner, path, options, &()).await
            }
        })
    }

    fn read_dir<'a>(
        &'a self,
        path: &'a DavPath,
        meta: ReadDirMeta,
        credentials: &'a DavCreds,
    ) -> FsFuture<'a, FsStream<Box<dyn DavDirEntry>>> {
        let this = self.clone();
        let creds = credentials.clone();
        Box::pin(async move {
            let (segs, rel, _key) = parse_rel(path)?;
            this.check_rules(&segs, &creds, AccessKind::Read)?;
            this.check_reparse(&rel, true)?;
            let mut entries = <LocalFs as GuardedFileSystem<()>>::read_dir(
                &this.inner, path, meta, &(),
            )
            .await?;
            let mut out: Vec<Box<dyn DavDirEntry>> = Vec::new();
            while let Some(item) = entries.next().await {
                let entry = item?;
                let name_bytes = entry.name();
                let name = String::from_utf8_lossy(&name_bytes).to_string();
                if this.hide_dot_files && name.starts_with('.') {
                    continue;
                }
                if !rules::evaluate(
                    &this.rules,
                    &name,
                    &this.mount_id,
                    creds.user_id.as_deref(),
                    AccessKind::List,
                ) {
                    continue;
                }
                out.push(entry);
            }
            let iter = fstream::iter(out.into_iter().map(Ok::<Box<dyn DavDirEntry>, FsError>));
            Ok(Box::pin(iter) as FsStream<Box<dyn DavDirEntry>>)
        })
    }

    fn metadata<'a>(
        &'a self,
        path: &'a DavPath,
        credentials: &'a DavCreds,
    ) -> FsFuture<'a, Box<dyn DavMetaData>> {
        let this = self.clone();
        let creds = credentials.clone();
        Box::pin(async move {
            let (segs, rel, _key) = parse_rel(path)?;
            this.check_rules(&segs, &creds, AccessKind::Read)?;
            this.check_reparse(&rel, true)?;
            <LocalFs as GuardedFileSystem<()>>::metadata(&this.inner, path, &()).await
        })
    }

    fn symlink_metadata<'a>(
        &'a self,
        path: &'a DavPath,
        credentials: &'a DavCreds,
    ) -> FsFuture<'a, Box<dyn DavMetaData>> {
        let this = self.clone();
        let creds = credentials.clone();
        Box::pin(async move {
            let (segs, rel, _key) = parse_rel(path)?;
            this.check_rules(&segs, &creds, AccessKind::Read)?;
            this.check_reparse(&rel, true)?;
            <LocalFs as GuardedFileSystem<()>>::symlink_metadata(&this.inner, path, &()).await
        })
    }

    fn create_dir<'a>(
        &'a self,
        path: &'a DavPath,
        credentials: &'a DavCreds,
    ) -> FsFuture<'a, ()> {
        let this = self.clone();
        let creds = credentials.clone();
        Box::pin(async move {
            let (segs, rel, key) = parse_rel(path)?;
            if creds.read_only || !creds.can_mkcol {
                return Err(FsError::Forbidden);
            }
            this.check_rules(&segs, &creds, AccessKind::Write)?;
            this.check_reparse(&rel, false)?;
            let full_key = key_for(&this.mount_id, &key);
            let _guard = this.locks.lock(&full_key).await;
            <LocalFs as GuardedFileSystem<()>>::create_dir(&this.inner, path, &()).await
        })
    }

    fn remove_dir<'a>(
        &'a self,
        path: &'a DavPath,
        credentials: &'a DavCreds,
    ) -> FsFuture<'a, ()> {
        let this = self.clone();
        let creds = credentials.clone();
        Box::pin(async move {
            let (segs, rel, key) = parse_rel(path)?;
            if creds.read_only || !creds.can_delete {
                return Err(FsError::Forbidden);
            }
            this.check_rules(&segs, &creds, AccessKind::Write)?;
            this.check_reparse(&rel, false)?;
            let full_key = key_for(&this.mount_id, &key);
            let _guard = this.locks.lock(&full_key).await;
            <LocalFs as GuardedFileSystem<()>>::remove_dir(&this.inner, path, &()).await
        })
    }

    fn remove_file<'a>(
        &'a self,
        path: &'a DavPath,
        credentials: &'a DavCreds,
    ) -> FsFuture<'a, ()> {
        let this = self.clone();
        let creds = credentials.clone();
        Box::pin(async move {
            let (segs, rel, key) = parse_rel(path)?;
            if creds.read_only || !creds.can_delete {
                return Err(FsError::Forbidden);
            }
            this.check_rules(&segs, &creds, AccessKind::Write)?;
            this.check_reparse(&rel, false)?;
            let full_key = key_for(&this.mount_id, &key);
            let _guard = this.locks.lock(&full_key).await;
            <LocalFs as GuardedFileSystem<()>>::remove_file(&this.inner, path, &()).await
        })
    }

    fn rename<'a>(
        &'a self,
        from: &'a DavPath,
        to: &'a DavPath,
        credentials: &'a DavCreds,
    ) -> FsFuture<'a, ()> {
        let this = self.clone();
        let creds = credentials.clone();
        Box::pin(async move {
            let (fsegs, frel, fkey) = parse_rel(from)?;
            let (tsegs, trel, tkey) = parse_rel(to)?;
            if creds.read_only || !creds.can_move {
                return Err(FsError::Forbidden);
            }
            this.check_rules(&fsegs, &creds, AccessKind::Write)?;
            this.check_rules(&tsegs, &creds, AccessKind::Write)?;
            this.check_reparse(&frel, false)?;
            this.check_reparse(&trel, false)?;
            let fk = key_for(&this.mount_id, &fkey);
            let tk = key_for(&this.mount_id, &tkey);
            let (_g1, _g2) = this.locks.lock_pair(&fk, &tk).await;
            <LocalFs as GuardedFileSystem<()>>::rename(&this.inner, from, to, &()).await
        })
    }

    fn copy<'a>(
        &'a self,
        from: &'a DavPath,
        to: &'a DavPath,
        credentials: &'a DavCreds,
    ) -> FsFuture<'a, ()> {
        let this = self.clone();
        let creds = credentials.clone();
        Box::pin(async move {
            let (fsegs, frel, _fkey) = parse_rel(from)?;
            let (tsegs, trel, tkey) = parse_rel(to)?;
            if creds.read_only || !creds.can_copy {
                return Err(FsError::Forbidden);
            }
            this.check_rules(&fsegs, &creds, AccessKind::Read)?;
            this.check_rules(&tsegs, &creds, AccessKind::Write)?;
            this.check_reparse(&frel, true)?;
            this.check_reparse(&trel, false)?;
            let tk = key_for(&this.mount_id, &tkey);
            let _guard = this.locks.lock(&tk).await;
            <LocalFs as GuardedFileSystem<()>>::copy(&this.inner, from, to, &()).await
        })
    }

    fn set_modified<'a>(
        &'a self,
        path: &'a DavPath,
        tm: SystemTime,
        credentials: &'a DavCreds,
    ) -> FsFuture<'a, ()> {
        let this = self.clone();
        let creds = credentials.clone();
        Box::pin(async move {
            let (segs, rel, key) = parse_rel(path)?;
            if creds.read_only || !creds.can_upload {
                return Err(FsError::Forbidden);
            }
            this.check_rules(&segs, &creds, AccessKind::Write)?;
            this.check_reparse(&rel, false)?;
            let full_key = key_for(&this.mount_id, &key);
            let _guard = this.locks.lock(&full_key).await;
            <LocalFs as GuardedFileSystem<()>>::set_modified(&this.inner, path, tm, &()).await
        })
    }

    fn set_created<'a>(
        &'a self,
        path: &'a DavPath,
        tm: SystemTime,
        credentials: &'a DavCreds,
    ) -> FsFuture<'a, ()> {
        let this = self.clone();
        let creds = credentials.clone();
        Box::pin(async move {
            let (segs, rel, key) = parse_rel(path)?;
            if creds.read_only || !creds.can_upload {
                return Err(FsError::Forbidden);
            }
            this.check_rules(&segs, &creds, AccessKind::Write)?;
            this.check_reparse(&rel, false)?;
            let full_key = key_for(&this.mount_id, &key);
            let _guard = this.locks.lock(&full_key).await;
            <LocalFs as GuardedFileSystem<()>>::set_created(&this.inner, path, tm, &()).await
        })
    }

    fn have_props<'a>(
        &'a self,
        _path: &'a DavPath,
        _credentials: &'a DavCreds,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(async { false })
    }
}

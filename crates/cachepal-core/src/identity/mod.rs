//! Stable file identities used to close the scan-to-clean TOCTOU window.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct FileIdentity {
    pub dev: u64,
    pub inode: u64,
    pub size: i64,
    pub mtime_ns: i128,
    pub ctime_ns: i128,
    pub has_inode: bool,
}

impl FileIdentity {
    pub fn is_zero(self) -> bool {
        self == Self::default()
    }
}

pub fn capture(path: &Path) -> FileIdentity {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return FileIdentity::default();
    };
    let (dev, inode, has_inode) = inode(&meta);
    FileIdentity {
        dev,
        inode,
        size: meta.len() as i64,
        mtime_ns: timestamp(meta.modified()),
        ctime_ns: ctime(&meta),
        has_inode,
    }
}

pub fn verify(path: &Path, expected: FileIdentity) -> Result<(), String> {
    let live = capture(path);
    if live.is_zero() {
        return Err("path missing at execute time".into());
    }
    if expected.is_zero() {
        return Err("missing identity snapshot; refusing to delete unverified path".into());
    }
    if expected.has_inode && (live.dev != expected.dev || live.inode != expected.inode) {
        return Err("identity changed: file was replaced".into());
    }
    if live.size != expected.size {
        return Err("size changed: file was modified since scan".into());
    }
    if expected.mtime_ns != 0 && live.mtime_ns != expected.mtime_ns {
        return Err("mtime changed: file was modified since scan".into());
    }
    if expected.ctime_ns != 0 && live.ctime_ns != expected.ctime_ns {
        return Err("ctime changed: file metadata or content was modified since scan".into());
    }
    Ok(())
}

fn timestamp(value: std::io::Result<std::time::SystemTime>) -> i128 {
    value
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i128)
        .unwrap_or(0)
}
#[cfg(unix)]
fn inode(meta: &std::fs::Metadata) -> (u64, u64, bool) {
    use std::os::unix::fs::MetadataExt;
    (meta.dev(), meta.ino(), true)
}
#[cfg(not(unix))]
fn inode(_: &std::fs::Metadata) -> (u64, u64, bool) {
    (0, 0, false)
}
#[cfg(unix)]
fn ctime(meta: &std::fs::Metadata) -> i128 {
    use std::os::unix::fs::MetadataExt;
    let sec = meta.ctime();
    let nanos = meta.ctime_nsec();
    (sec as i128) * 1_000_000_000 + nanos as i128
}
#[cfg(not(unix))]
fn ctime(_: &std::fs::Metadata) -> i128 {
    0
}

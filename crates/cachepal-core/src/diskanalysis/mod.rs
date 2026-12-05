//! 磁盘空间分析：只读遍历、有界结果投影、快照与差异。
//! 语义对齐 Go：allocated bytes、硬链接去重、符号链接不跟随、跨挂载点不深入。

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, UNIX_EPOCH};

pub const VISIBLE_ENTRY_LIMIT: usize = 500;
pub const REMAINDER_PAGE_SIZE: usize = 200;
mod cache;
mod extra;
mod native;
pub use extra::*;

pub const SNAPSHOT_DIRS_LIMIT: usize = 200_000;
pub const DIFF_MAX_DELTAS: usize = 500;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Coverage {
    #[serde(default)]
    pub permission_denied: i64,
    #[serde(default)]
    pub read_errors: i64,
    #[serde(default)]
    pub link_or_mount: i64,
    #[serde(default, rename = "quickPath")]
    pub quick_path: bool,
}

impl Coverage {
    pub fn total(&self) -> i64 {
        self.permission_denied + self.read_errors + self.link_or_mount
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub bytes: i64,
    pub file_count: i64,
    pub is_dir: bool,
    pub modified_at: i64,
    #[serde(skip)]
    pub logical_size: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirNode {
    pub name: String,
    pub path: String,
    pub bytes: i64,
    pub file_count: i64,
    pub children: Vec<DirNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirRecord {
    pub path: String,
    pub bytes: i64,
    pub file_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResult {
    pub scan_id: String,
    pub root: String,
    pub scanned_at: String,
    pub total_bytes: i64,
    pub total_entry_count: i64,
    pub skipped_count: i64,
    pub coverage: Coverage,
    pub entries: Vec<Entry>,
    pub hierarchy: Option<DirNode>,
    #[serde(default)]
    pub dirs: Vec<DirRecord>,
    #[serde(default)]
    pub dirs_truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub schema_version: u32,
    pub id: String,
    pub root: String,
    pub scanned_at: String,
    pub total_bytes: i64,
    pub total_entry_count: i64,
    pub truncated: bool,
    pub dirs: Vec<DirRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotMeta {
    pub id: String,
    pub root: String,
    pub scanned_at: String,
    pub total_bytes: i64,
    pub total_entry_count: i64,
    pub truncated: bool,
}

impl Snapshot {
    pub fn from_result(result: &ScanResult, id: String) -> Self {
        Self {
            schema_version: 1,
            id,
            root: result.root.clone(),
            scanned_at: result.scanned_at.clone(),
            total_bytes: result.total_bytes,
            total_entry_count: result.total_entry_count,
            truncated: result.dirs_truncated,
            dirs: result.dirs.clone(),
        }
    }

    pub fn meta(&self) -> SnapshotMeta {
        SnapshotMeta {
            id: self.id.clone(),
            root: self.root.clone(),
            scanned_at: self.scanned_at.clone(),
            total_bytes: self.total_bytes,
            total_entry_count: self.total_entry_count,
            truncated: self.truncated,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScanOptions {
    pub shallow: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CancelToken(pub Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

use std::sync::Arc;

struct Agg {
    bytes: i64,
    files: i64,
    node: DirNode,
}
type ProgressCallback = Box<dyn Fn(&Progress) + Send>;

struct Walker {
    root_dev: u64,
    cancel: CancelToken,
    coverage: Coverage,
    links: HashSet<(u64, u64)>,
    files_checked: i64,
    bytes_scanned: i64,
    last_emit: Option<Instant>,
    started: Instant,
    root_entries: Vec<Entry>,
    emit: Option<ProgressCallback>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub current_path: String,
    pub files_checked: i64,
    pub bytes_scanned: i64,
    pub elapsed_ms: i64,
    pub finished: bool,
}

pub(crate) fn allocated(meta: &std::fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let blocks = meta.blocks();
        if blocks > 0 {
            return blocks.saturating_mul(512);
        }
    }
    meta.len()
}

pub(crate) fn modified_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

#[cfg(unix)]
fn identity(meta: &std::fs::Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (meta.dev(), meta.ino())
}
#[cfg(not(unix))]
fn identity(meta: &std::fs::Metadata) -> (u64, u64) {
    (0, meta.len())
}

#[cfg(unix)]
fn device(meta: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.dev()
}
#[cfg(not(unix))]
fn device(_: &std::fs::Metadata) -> u64 {
    0
}

impl Walker {
    fn progress(&mut self, path: &Path, start: Instant, finished: bool) {
        let now = Instant::now();
        if !finished
            && self
                .last_emit
                .is_some_and(|t| now.duration_since(t).as_millis() < 100)
        {
            return;
        }
        self.last_emit = Some(now);
        if let Some(emit) = &self.emit {
            emit(&Progress {
                current_path: path.to_string_lossy().into_owned(),
                files_checked: self.files_checked,
                bytes_scanned: self.bytes_scanned,
                elapsed_ms: start.elapsed().as_millis() as i64,
                finished,
            });
        }
    }

    fn walk(
        &mut self,
        dir: &Path,
        depth: usize,
        records: &mut Vec<DirRecord>,
    ) -> std::io::Result<Agg> {
        let name = dir
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| dir.to_string_lossy().into_owned());
        let mut agg = Agg {
            bytes: 0,
            files: 0,
            node: DirNode {
                name,
                path: dir.to_string_lossy().into_owned(),
                bytes: 0,
                file_count: 0,
                children: Vec::new(),
            },
        };
        let record_index = records.len();
        if record_index < SNAPSHOT_DIRS_LIMIT {
            records.push(DirRecord {
                path: agg.node.path.clone(),
                bytes: 0,
                file_count: 0,
            });
        }
        let rd = match std::fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(e) => {
                self.skip(&e);
                if let Some(r) = records.get_mut(record_index) {
                    r.bytes = agg.bytes;
                    r.file_count = agg.files;
                }
                return Ok(agg);
            }
        };
        let mut children: Vec<_> = match rd.collect() {
            Ok(v) => v,
            Err(e) => {
                self.skip(&e);
                Vec::new()
            }
        };
        children.sort_by_key(|e| e.file_name());
        for entry in children {
            if self.cancel.is_cancelled() {
                break;
            }
            let path = entry.path();
            let meta = match std::fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(e) => {
                    self.skip(&e);
                    continue;
                }
            };
            if meta.file_type().is_symlink() {
                self.coverage.link_or_mount += 1;
                continue;
            }
            let is_dir = meta.is_dir();
            if is_dir && device(&meta) != self.root_dev {
                self.coverage.link_or_mount += 1;
                continue;
            }
            let child = if is_dir {
                self.walk(&path, depth + 1, records)?
            } else {
                let id = identity(&meta);
                if id != (0, 0) && !self.links.insert(id) {
                    continue;
                }
                let bytes = allocated(&meta) as i64;
                self.files_checked += 1;
                self.bytes_scanned += bytes;
                self.progress(&path, self.started, false);
                Agg {
                    bytes,
                    files: 1,
                    node: DirNode {
                        name: path
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        path: path.to_string_lossy().into_owned(),
                        bytes,
                        file_count: 1,
                        children: Vec::new(),
                    },
                }
            };
            agg.bytes += child.bytes;
            agg.files += child.files;
            // The public top-level projection lists files and directories that
            // have measurable content. Empty directories are not entries; the
            // hierarchy/dir records retain their structural information.
            if depth == 0 && child.files > 0 {
                self.root_entries.push(Entry {
                    name: child.node.name.clone(),
                    path: child.node.path.clone(),
                    bytes: child.bytes,
                    file_count: child.files,
                    is_dir,
                    modified_at: modified_ms(&meta),
                    logical_size: meta.len() as i64,
                });
            }
            if depth < 6 && agg.node.children.len() < 64 {
                agg.node.children.push(child.node);
            }
        }
        agg.node.bytes = agg.bytes;
        agg.node.file_count = agg.files;
        // 每个目录入队时已分配唯一槽位，直接按索引回填；不要线性扫描 records。
        if record_index < SNAPSHOT_DIRS_LIMIT {
            if let Some(r) = records.get_mut(record_index) {
                r.bytes = agg.bytes;
                r.file_count = agg.files;
            }
        }
        self.progress(dir, self.started, false);
        Ok(agg)
    }

    fn skip(&mut self, error: &std::io::Error) {
        if error.kind() == std::io::ErrorKind::PermissionDenied {
            self.coverage.permission_denied += 1;
        } else {
            self.coverage.read_errors += 1;
        }
    }
}

pub fn scan(
    root: &Path,
    options: &ScanOptions,
    cancel: &CancelToken,
    emit: Option<ProgressCallback>,
) -> std::io::Result<ScanResult> {
    let start = Instant::now();
    let root = std::fs::canonicalize(root)?;
    let meta = std::fs::symlink_metadata(&root)?;
    if !meta.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "分析目标不是目录",
        ));
    }
    if let Some(cached) = cache::try_reuse(&root, options) {
        return Ok(cached);
    }
    let change_token = cache::capture_token(&root);

    // 原生批量读取（macOS getattrlistbulk / Windows 目录布局流）自带并行 worker。
    // shallow 语义由服务层投影，这里只走可移植遍历。
    if !options.shallow {
        if let Some(result) = native::scan_native(&root, cancel, emit.as_ref()) {
            let result = result?;
            if let Some(emit) = &emit {
                emit(&Progress {
                    current_path: result.root.clone(),
                    files_checked: result.total_entry_count,
                    bytes_scanned: result.total_bytes,
                    elapsed_ms: start.elapsed().as_millis() as i64,
                    finished: true,
                });
            }
            cache::publish(&root, &result, options, change_token.clone());
            return Ok(result);
        }
    }
    let mut walker = Walker {
        root_dev: device(&meta),
        cancel: cancel.clone(),
        coverage: Coverage::default(),
        links: HashSet::new(),
        files_checked: 0,
        bytes_scanned: 0,
        last_emit: None,
        emit,
        started: start,
        root_entries: Vec::new(),
    };
    let mut records = Vec::new();
    // The current portable implementation measures direct children fully in
    // both modes. `shallow` changes the result contract at the service layer,
    // while retaining accurate child sizes and coverage accounting here.
    let root_agg = walker.walk(&root, 0, &mut records)?;
    walker.progress(&root, start, true);
    let mut entries = walker.root_entries;
    entries.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.path.cmp(&b.path)));
    let dirs_truncated = records.len() >= SNAPSHOT_DIRS_LIMIT;
    records.truncate(SNAPSHOT_DIRS_LIMIT);
    let result = ScanResult {
        scan_id: String::new(),
        root: root.to_string_lossy().into_owned(),
        scanned_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        total_bytes: root_agg.bytes,
        total_entry_count: root_agg.files,
        skipped_count: walker.coverage.total(),
        coverage: walker.coverage,
        entries,
        hierarchy: Some(root_agg.node),
        dirs: records,
        dirs_truncated,
    };
    cache::publish(&root, &result, options, change_token);
    Ok(result)
}

#[derive(Debug, Clone, Serialize)]
pub struct DirDelta {
    pub path: String,
    pub bytes_a: i64,
    pub bytes_b: i64,
    pub delta_bytes: i64,
    pub files_a: i64,
    pub files_b: i64,
    pub added: bool,
    pub removed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Diff {
    pub root: String,
    pub scanned_at_a: String,
    pub scanned_at_b: String,
    pub total_bytes_a: i64,
    pub total_bytes_b: i64,
    pub total_delta_bytes: i64,
    pub changed_count: i64,
    pub added_count: i64,
    pub removed_count: i64,
    pub truncated: bool,
    pub dirs: Vec<DirDelta>,
}

pub fn diff_snapshots(a: &Snapshot, b: &Snapshot) -> Option<Diff> {
    if a.schema_version != 1 || b.schema_version != 1 || a.root != b.root {
        return None;
    }
    let mut am: HashMap<&str, &DirRecord> = a.dirs.iter().map(|d| (d.path.as_str(), d)).collect();
    let mut bm: HashMap<&str, &DirRecord> = b.dirs.iter().map(|d| (d.path.as_str(), d)).collect();
    let mut keys: Vec<&str> = am.keys().chain(bm.keys()).copied().collect();
    keys.sort_unstable();
    keys.dedup();
    let mut dirs = Vec::new();
    let (mut changed, mut added, mut removed) = (0, 0, 0);
    for path in keys {
        if path == a.root {
            continue;
        }
        let x = am.remove(path);
        let y = bm.remove(path);
        if x.is_some_and(|x| {
            x.bytes == y.map(|y| y.bytes).unwrap_or(-1)
                && x.file_count == y.map(|y| y.file_count).unwrap_or(-1)
        }) {
            continue;
        }
        let delta = DirDelta {
            path: path.to_string(),
            bytes_a: x.map(|v| v.bytes).unwrap_or(0),
            bytes_b: y.map(|v| v.bytes).unwrap_or(0),
            delta_bytes: y.map(|v| v.bytes).unwrap_or(0) - x.map(|v| v.bytes).unwrap_or(0),
            files_a: x.map(|v| v.file_count).unwrap_or(0),
            files_b: y.map(|v| v.file_count).unwrap_or(0),
            added: x.is_none(),
            removed: y.is_none(),
        };
        added += i64::from(delta.added);
        removed += i64::from(delta.removed);
        changed += i64::from(!delta.added && !delta.removed);
        dirs.push(delta);
    }
    dirs.sort_by(|x, y| {
        y.delta_bytes
            .abs()
            .cmp(&x.delta_bytes.abs())
            .then(x.path.cmp(&y.path))
    });
    dirs.truncate(DIFF_MAX_DELTAS);
    Some(Diff {
        root: b.root.clone(),
        scanned_at_a: a.scanned_at.clone(),
        scanned_at_b: b.scanned_at.clone(),
        total_bytes_a: a.total_bytes,
        total_bytes_b: b.total_bytes,
        total_delta_bytes: b.total_bytes - a.total_bytes,
        changed_count: changed,
        added_count: added,
        removed_count: removed,
        truncated: a.truncated || b.truncated,
        dirs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cp-disk-core-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
            std::thread::current().name().unwrap_or("test")
        ));
        std::fs::create_dir_all(p.join("a/b")).unwrap();
        std::fs::write(p.join("root.bin"), vec![3u8; 4096]).unwrap();
        std::fs::write(p.join("a/one.bin"), vec![4u8; 8192]).unwrap();
        std::fs::write(p.join("a/b/two.bin"), vec![5u8; 2048]).unwrap();
        p
    }

    #[test]
    fn scans_real_tree_and_counts_skipped_symlink() {
        let root = fixture();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("root.bin"), root.join("link")).unwrap();
        let result = scan(&root, &ScanOptions::default(), &CancelToken::new(), None).unwrap();
        assert_eq!(result.entries.len(), 2);
        assert_eq!(
            result.coverage.link_or_mount,
            if cfg!(unix) { 1 } else { 0 }
        );
        assert_eq!(result.dirs.len(), 3);
        assert!(result.total_bytes > 0);
        assert!(result.hierarchy.is_some());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancel_stops_scan_without_failure() {
        let root = fixture();
        let token = CancelToken::new();
        token.cancel();
        let result = scan(&root, &ScanOptions::default(), &token, None).unwrap();
        assert_eq!(result.files_checked_if_any(), 0);
        assert_eq!(result.total_entry_count, 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn snapshot_diff_detects_added_removed_and_changed() {
        let root = fixture();
        scan(&root, &ScanOptions::default(), &CancelToken::new(), None).unwrap();
        std::fs::create_dir(root.join("old-dir")).unwrap();
        std::fs::write(root.join("old-dir/old.bin"), vec![0u8; 256]).unwrap();
        let r1b = scan(&root, &ScanOptions::default(), &CancelToken::new(), None).unwrap();
        let a = Snapshot::from_result(&r1b, "a".into());
        std::fs::remove_dir_all(root.join("old-dir")).unwrap();
        std::fs::create_dir(root.join("new-dir")).unwrap();
        std::fs::write(root.join("new-dir/new.bin"), vec![0u8; 512]).unwrap();
        std::fs::remove_file(root.join("root.bin")).unwrap();
        let r2 = scan(&root, &ScanOptions::default(), &CancelToken::new(), None).unwrap();
        let b = Snapshot::from_result(&r2, "b".into());
        let d = diff_snapshots(&a, &b).unwrap();
        assert_eq!(d.added_count, 1);
        assert_eq!(d.removed_count, 1);
        assert_eq!(d.total_delta_bytes, b.total_bytes - a.total_bytes);
        std::fs::remove_dir_all(root).unwrap();
    }

    impl ScanResult {
        fn files_checked_if_any(&self) -> i64 {
            self.total_entry_count
        }
    }
}

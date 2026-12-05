//! 真实扫描引擎：遍历规则路径、统计体积/文件数、安全闸门、取消令牌。
//! 与 Go internal/core/scan 对齐；输出 Candidate 供 clean 与 DTO 使用。

pub mod config;

use crate::identity::FileIdentity;
use crate::rule::{PathMode, Registry, Risk, Rule};
use crate::safety::{Policy, Verdict};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    pub rule_id: String,
    pub name: String,
    pub risk: Risk,
    pub kind: crate::rule::Kind,
    pub category: String,
    pub vendor: String,
    /// 展示用的路径根。
    pub paths: Vec<String>,
    /// 权威删除集合。contents 模式为扫描时展开的安全子项。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub execute_paths: Vec<String>,
    /// Whether `execute_paths` is authoritative, including when it is empty.
    /// This preserves the distinction between a contents rule with no safe
    /// children and legacy candidates that did not carry an execution set.
    #[serde(default)]
    pub execution_paths_authoritative: bool,
    pub path_mode: PathMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub command: Vec<String>,
    pub size_bytes: i64,
    pub item_count: i64,
    pub regenerable: bool,
    pub impact: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub impact_warning: String,
    #[serde(default)]
    pub selectable: bool,
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub needs_review: bool,
    #[serde(default)]
    pub path_sizes: Vec<PathSize>,
    #[serde(default)]
    pub guide: Vec<String>,
    #[serde(default)]
    pub no_path_delete: bool,
    #[serde(default)]
    pub min_age_days: i64,
    #[serde(default)]
    pub hook: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub identities: Vec<FileIdentity>,
}

impl Candidate {
    pub fn execution_paths(&self) -> Vec<PathBuf> {
        let raw = if self.execution_paths_authoritative {
            &self.execute_paths
        } else if self.execute_paths.is_empty() {
            &self.paths
        } else {
            &self.execute_paths
        };
        raw.iter().map(PathBuf::from).collect()
    }
}
impl Candidate {
    /// 构造一个只含默认值的候选（用于需要显式列出字段的场景）。
    pub fn empty() -> Self {
        Self {
            rule_id: String::new(),
            name: String::new(),
            risk: crate::rule::Risk::Safe,
            kind: crate::rule::Kind::Other,
            category: String::new(),
            vendor: String::new(),
            paths: Vec::new(),
            execute_paths: Vec::new(),
            execution_paths_authoritative: false,
            path_mode: crate::rule::PathMode::Contents,
            command: Vec::new(),
            size_bytes: 0,
            item_count: 0,
            regenerable: false,
            impact: String::new(),
            impact_warning: String::new(),
            selectable: false,
            selected: false,
            needs_review: false,
            path_sizes: Vec::new(),
            guide: Vec::new(),
            no_path_delete: false,
            min_age_days: 0,
            hook: String::new(),
            identities: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathSize {
    pub path: String,
    pub bytes: i64,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Child {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: i64,
    pub item_count: i64,
    pub modified: Option<String>,
}

/// 只列出安全策略允许的直接子项；offset/limit 用于 UI 分页。
pub fn list_children(policy: &Policy, root: &Path, offset: usize, limit: usize) -> Vec<Child> {
    if policy.check(root).is_err() || !root.is_dir() {
        return Vec::new();
    }
    let mut children = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return children;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if policy.check(&path).is_err() {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let (dir_bytes, item_count) = if meta.is_dir() {
            let progress = ScanProgressState::new(0, None);
            // list_children 是单次按需查询，不参与批量扫描的 IO 预算竞争，
            // 给一个保守的目录并行度即可。
            measure_path(
                &path,
                policy,
                &SeenFiles::default(),
                &CancelToken::default(),
                &progress,
                2,
            )
            .map(|(bytes, count, _)| (bytes, count))
            .unwrap_or((0, 0))
        } else {
            (meta.len() as i64, 1)
        };
        children.push(Child {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: path.to_string_lossy().into_owned(),
            is_dir: meta.is_dir(),
            size_bytes: dir_bytes,
            item_count,
            modified: meta
                .modified()
                .ok()
                .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339()),
        });
    }
    children.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.name.cmp(&b.name))
    });
    children.into_iter().skip(offset).take(limit).collect()
}

/// 将本次真实测量结果写入目录索引。调用方可以在确认文件系统事件后复用。
pub fn update_dirindex(index: &mut crate::dirindex::Index, path: &Path, bytes: i64, count: i64) {
    let modified_ms = std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0);
    index.mark_changed(crate::dirindex::DirEntry {
        path: path.to_string_lossy().into_owned(),
        bytes,
        count,
        modified_ms,
    });
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skipped {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Measured {
    pub rule_id: String,
    pub name: String,
    pub bytes: i64,
    pub items: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Plan {
    pub candidates: Vec<Candidate>,
    pub measured: Vec<Measured>,
    pub total_bytes: i64,
    pub total_selected: i64,
    pub skipped: Vec<Skipped>,
    pub skipped_counts: std::collections::BTreeMap<String, i64>,
}

impl Plan {
    /// Recomputes selection totals after the UI or a caller changes the
    /// candidate selection set. Measurement totals remain independent.
    pub fn recompute_selection_totals(&mut self) {
        self.total_bytes = self
            .candidates
            .iter()
            .filter(|candidate| candidate.selected)
            .map(|candidate| candidate.size_bytes)
            .sum();
        self.total_selected = self
            .candidates
            .iter()
            .filter(|candidate| candidate.selected)
            .count() as i64;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanReason {
    PermissionDenied,
    ReadErrors,
    Excluded,
    Cancelled,
}

impl ScanReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PermissionDenied => "permissionDenied",
            Self::ReadErrors => "readErrors",
            Self::Excluded => "excluded",
            Self::Cancelled => "cancelled",
        }
    }
}

/// 协作式取消令牌。
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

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

/// 扫描进度事件 payload（字段名与 bindings ScanProgressDTO 对齐）。
#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub current: String,
    pub done: i64,
    pub total: i64,
    pub files_checked: i64,
    pub bytes_scanned: i64,
}

pub type ProgressFn = dyn Fn(Progress) + Send + Sync;

/// 与 CachePal 的 ProgressTracker 同口径：高频遍历按 100ms 合并，
/// 步骤完成/扫描结束时强制发布，既保证动效连续又不淹没 IPC。
const PROGRESS_INTERVAL_MS: u128 = 100;

/// 跨并发 worker 共享的进度状态。计数用原子操作，节流用 Mutex，
/// 回调只拿到不可变快照，避免高频遍历把 IPC 打满。
struct ScanProgressState<'a> {
    done: AtomicI64,
    total: i64,
    files_checked: AtomicI64,
    bytes_scanned: AtomicI64,
    started: Instant,
    last_emit_ms: AtomicU64,
    callback: Option<&'a ProgressFn>,
}

impl<'a> ScanProgressState<'a> {
    fn new(total: i64, callback: Option<&'a ProgressFn>) -> Self {
        Self {
            done: AtomicI64::new(0),
            total,
            files_checked: AtomicI64::new(0),
            bytes_scanned: AtomicI64::new(0),
            started: Instant::now(),
            last_emit_ms: AtomicU64::new(0),
            callback,
        }
    }

    fn report(&self, current: &str, force: bool) {
        let Some(callback) = self.callback else {
            return;
        };
        let now_ms = self.started.elapsed().as_millis() as u64;
        let last = self.last_emit_ms.load(Ordering::Relaxed);
        if !force && now_ms.saturating_sub(last) < PROGRESS_INTERVAL_MS as u64 {
            return;
        }
        // 高频遍历里每个文件都会调用本函数：仅用原子 CAS 节流，不上锁。
        if self
            .last_emit_ms
            .compare_exchange_weak(last, now_ms, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        callback(Progress {
            current: current.to_owned(),
            done: self.done.load(Ordering::Relaxed),
            total: self.total,
            files_checked: self.files_checked.load(Ordering::Relaxed),
            bytes_scanned: self.bytes_scanned.load(Ordering::Relaxed),
        });
    }
}

/// 测量一个路径的递归体积；返回 (bytes, count)。
/// 受安全闸门约束：受保护路径、symlink、deny glob 都跳过。
///
/// 硬链接去重集合。按 (dev, ino) 的哈希分片成多把锁：目录级并行时多个 worker
/// 会同时插入，全局单锁会成为明确的竞争点（每文件一次加锁）。
///
/// 刻意不用「worker 本地集合 + 收尾合并」——那会破坏去重语义：同一个 inode
/// 出现在两个 worker 的子树里时，两边都已把字节数计入 local_bytes，
/// 事后合并无法撤销重复计数。分片锁保持语义逐字节不变，只降低竞争。
const SEEN_SHARDS: usize = 16;

struct SeenFiles {
    shards: [Mutex<std::collections::HashSet<(u64, u64)>>; SEEN_SHARDS],
}

impl Default for SeenFiles {
    fn default() -> Self {
        Self {
            shards: std::array::from_fn(|_| Mutex::new(std::collections::HashSet::new())),
        }
    }
}

impl SeenFiles {
    /// 首次见到返回 true；已见过（硬链接的另一路径）返回 false。
    fn insert(&self, key: (u64, u64)) -> bool {
        // ino 分布通常比 dev 均匀，混入 dev 避免同 ino 跨设备聚集到同一分片。
        let hash = (key.0 ^ key.1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let shard = (hash >> 60) as usize % SEEN_SHARDS;
        self.shards[shard]
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(key)
    }
}

/// IO 线程预算：规则级与目录级并行共享同一个总额。
///
/// 两层各自 `clamp(1, 4)` 会相乘成 16 线程（8 核机器），而磁盘元数据扫描是
/// IO 密集型——线程数超过设备队列深度后只增加上下文切换与锁竞争。
/// 因此先定总预算，再按「规则数 × 目录 worker ≤ 预算」拆分。
#[derive(Debug, Clone, Copy)]
struct IoBudget {
    rule_workers: usize,
    dir_workers: usize,
}

impl IoBudget {
    fn compute(rule_count: usize) -> Self {
        let total = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .clamp(1, 8);
        // 规则级最多 4 条并发：再多也只是让多个规则同时压同一块磁盘。
        let rule_workers = rule_count.clamp(1, 4).min(total);
        // 剩余预算均分给每条规则内部的目录遍历，至少 1（否则单条大规则退化成串行）。
        let dir_workers = (total / rule_workers).max(1);
        Self {
            rule_workers,
            dir_workers,
        }
    }
}

fn file_key(meta: &std::fs::Metadata) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some((meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        None
    }
}

fn measure_path(
    path: &Path,
    policy: &Policy,
    seen: &SeenFiles,
    cancel: &CancelToken,
    state: &ScanProgressState<'_>,
    dir_workers: usize,
) -> Result<(i64, i64, Vec<PathSize>), ScanReason> {
    if cancel.is_cancelled() {
        return Err(ScanReason::Cancelled);
    }
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            return Err(ScanReason::PermissionDenied);
        }
        Err(_) => return Err(ScanReason::ReadErrors),
    };
    // 先取 metadata 再过策略：file_type 已知，省掉 check() 内部的额外 lstat。
    if meta.file_type().is_symlink() {
        return Err(ScanReason::Excluded);
    }
    if policy
        .check_with_file_type(path, meta.file_type().is_symlink())
        .is_err()
    {
        return Err(ScanReason::Excluded);
    }
    if meta.is_file() {
        // recency 与受保护名/扩展名在 judge 中处理。
        let (verdict, _) = policy.judge(path, meta.modified().ok());
        if verdict == Verdict::Denied {
            return Err(ScanReason::Excluded);
        }
        if let Some(key) = file_key(&meta)
            && !seen.insert(key)
        {
            return Ok((0, 0, vec![]));
        }
        state.files_checked.fetch_add(1, Ordering::Relaxed);
        state
            .bytes_scanned
            .fetch_add(meta.len() as i64, Ordering::Relaxed);
        return Ok((meta.len() as i64, 1, vec![]));
    }

    let current = path.to_string_lossy();
    state.report(&current, false);

    struct Totals {
        bytes: i64,
        count: i64,
        failure: Option<ScanReason>,
    }
    let totals = Mutex::new(Totals {
        bytes: 0,
        count: 0,
        failure: None,
    });
    let queue = Mutex::new(VecDeque::from([path.to_path_buf()]));
    // 目录级 worker 数由全局 IO 预算给定，不再独立 clamp(1,4) 造成嵌套过度并行。
    let workers = dir_workers.max(1);

    // 目录级有界 worker：单个大规则不再是单线程 walkdir。
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    if cancel.is_cancelled() {
                        if let Ok(mut t) = totals.lock()
                            && t.failure.is_none()
                        {
                            t.failure = Some(ScanReason::Cancelled);
                        }
                        break;
                    }
                    let Some(dir) = queue.lock().ok().and_then(|mut q| q.pop_front()) else {
                        break;
                    };
                    let mut local_bytes = 0i64;
                    let mut local_count = 0i64;
                    let mut child_dirs = Vec::new();
                    let walker = walkdir::WalkDir::new(&dir)
                        .follow_links(false)
                        .min_depth(1)
                        .max_depth(1)
                        .into_iter()
                        // 每一级都过安全闸门；受保护子目录整枝剪掉。
                        //
                        // `e.file_type()` 来自 readdir 的 d_type，无需额外 syscall；
                        // 用它替代 `policy.check()` 内部的 `symlink_metadata`，
                        // 百万级 entry 的扫描因此少掉百万次 lstat。
                        .filter_entry(|e| {
                            policy
                                .check_with_file_type(e.path(), e.file_type().is_symlink())
                                .is_ok()
                        });
                    for entry in walker {
                        let entry = match entry {
                            Ok(e) => e,
                            Err(e) => {
                                let reason = if e
                                    .io_error()
                                    .map(|x| x.kind() == std::io::ErrorKind::PermissionDenied)
                                    .unwrap_or(false)
                                {
                                    ScanReason::PermissionDenied
                                } else {
                                    ScanReason::ReadErrors
                                };
                                if let Ok(mut t) = totals.lock()
                                    && t.failure.is_none()
                                {
                                    t.failure = Some(reason);
                                }
                                break;
                            }
                        };
                        let p = entry.path();
                        // 用遍历器已缓存的 file_type，避免 `Path::is_symlink()` 的 lstat。
                        if entry.file_type().is_symlink() {
                            continue;
                        }
                        // 只对文件做 stat：目录只需要「它是目录」这个事实，
                        // 而 `file_type()` 已经从 readdir 的 d_type 拿到了。
                        // `DirEntry::metadata()` 在 follow_links(false) 下是一次
                        // 真实的 `symlink_metadata`，对目录而言是纯浪费。
                        if entry.file_type().is_dir() {
                            if p != path {
                                local_count += 1;
                                child_dirs.push(p.to_path_buf());
                            }
                            state.report(&p.to_string_lossy(), false);
                            continue;
                        }
                        if !entry.file_type().is_file() {
                            // socket / fifo / device 等：不可清理，跳过。
                            continue;
                        }
                        let meta = match entry.metadata() {
                            Ok(m) => m,
                            Err(_) => continue,
                        };
                        let (verdict, _) = policy.judge(p, meta.modified().ok());
                        let fresh = file_key(&meta).is_none_or(|key| seen.insert(key));
                        if verdict != Verdict::Denied && fresh {
                            local_bytes += meta.len() as i64;
                            local_count += 1;
                        }
                        state.report(&p.to_string_lossy(), false);
                    }
                    if let Ok(mut t) = totals.lock() {
                        t.bytes += local_bytes;
                        t.count += local_count;
                    }
                    if let Ok(mut q) = queue.lock() {
                        q.extend(child_dirs);
                    }
                }
            });
        }
    });

    let totals = totals.into_inner().unwrap_or_else(|e| e.into_inner());
    if let Some(reason) = totals.failure {
        return Err(reason);
    }
    state
        .files_checked
        .fetch_add(totals.count, Ordering::Relaxed);
    state
        .bytes_scanned
        .fetch_add(totals.bytes, Ordering::Relaxed);
    let mut sizes = Vec::new();
    if totals.bytes >= 1024 * 1024 {
        sizes.push(PathSize {
            path: path.to_string_lossy().into_owned(),
            bytes: totals.bytes,
            count: totals.count,
        });
    }
    Ok((totals.bytes, totals.count, sizes))
}

/// 展开规则路径模板：~、通配符。返回存在的具体路径。
fn expand_rule_paths(rule: &Rule, home: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for raw in &rule.paths {
        let expanded = expand_home(raw, home);
        let text = expanded.to_string_lossy();
        if text.contains('*') || text.contains('?') || text.contains('[') {
            if let Ok(paths) = glob::glob(&text) {
                for p in paths.flatten() {
                    if !out.contains(&p) {
                        out.push(p);
                    }
                }
            }
        } else if expanded.exists() {
            out.push(expanded);
        }
    }
    out
}

fn discover_paths(rule: &Rule, home: &Path) -> Vec<PathBuf> {
    if !rule.is_discovered() {
        return Vec::new();
    }
    let roots = if rule.discover_roots.is_empty() {
        rule.paths.clone()
    } else {
        rule.discover_roots.clone()
    };
    let depth = if rule.discover_depth > 0 {
        rule.discover_depth as usize
    } else {
        DEFAULT_DISCOVER_DEPTH
    };
    let expanded: Vec<PathBuf> = roots.iter().map(|r| expand_home(r, home)).collect();
    discover_project_dirs(
        &expanded,
        &rule.discover_marker,
        &rule.discover_subdir,
        depth,
    )
}

/// 发现时不进入的目录名：依赖、版本库，以及各平台的用户数据目录。
const DISCOVER_SKIP_NAMES: &[&str] = &[
    "node_modules",
    ".git",
    "Library", // macOS 用户库
    "AppData", // Windows 用户数据
    "$RECYCLE.BIN",
    "System Volume Information",
];

/// 规则未声明 discover_depth 时的最大搜索深度。
pub const DEFAULT_DISCOVER_DEPTH: usize = 6;

/// 单次发现最多遍历的条目数，避免在超大目录树上长时间阻塞。
const DISCOVER_MAX_VISIT: usize = 200_000;

/// 在 roots 下查找包含 marker 文件的项目目录，返回其 subdir 子目录的绝对路径。
///
/// 只返回真实存在的目录；不跟随符号链接；遍历受深度与条目数上限约束。
/// 隐藏目录、依赖与版本库目录、平台用户数据目录，以及输出目录本身都不进入。
pub fn discover_project_dirs(
    roots: &[PathBuf],
    marker: &str,
    subdir: &str,
    max_depth: usize,
) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut visited = 0usize;
    for root in roots {
        let Ok(root_meta) = std::fs::symlink_metadata(root) else {
            continue;
        };
        if !root_meta.is_dir() || root_meta.file_type().is_symlink() {
            continue;
        }
        let mut walker = walkdir::WalkDir::new(root).follow_links(false).into_iter();
        while let Some(item) = walker.next() {
            if visited >= DISCOVER_MAX_VISIT {
                break;
            }
            let Ok(entry) = item else {
                continue;
            };
            visited += 1;
            if entry.file_type().is_dir() {
                if entry.path() == root.as_path() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                let prune = name.starts_with('.')
                    || DISCOVER_SKIP_NAMES.contains(&name.as_str())
                    || name == subdir
                    || depth_of(root, entry.path()) > max_depth;
                if prune {
                    // 剪掉整枝，不再进入。
                    walker.skip_current_dir();
                }
                continue;
            }
            if entry.file_name() != marker || !entry.file_type().is_file() {
                continue;
            }
            let target = entry.path().parent().unwrap_or(Path::new(".")).join(subdir);
            let Ok(ti) = std::fs::symlink_metadata(&target) else {
                continue;
            };
            if !ti.is_dir() || ti.file_type().is_symlink() {
                continue;
            }
            if !found.contains(&target) {
                found.push(target);
            }
        }
    }
    found.sort();
    found
}

/// 路径 p 相对 root 的目录层数；root 本身为 0。
fn depth_of(root: &Path, p: &Path) -> usize {
    let Ok(rel) = p.strip_prefix(root) else {
        return 0;
    };
    if rel.as_os_str().is_empty() {
        return 0;
    }
    rel.components().count()
}

fn expand_home(raw: &str, home: &Path) -> PathBuf {
    if raw == "~" {
        home.to_path_buf()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(raw)
    }
}

/// 扫描选项。
#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub keep_recent_days: i64,
    pub agent_deep_clean: bool,
    pub custom_rules: Option<Registry>,
    pub min_mb: i64,
    /// Optional absolute scope roots. Empty means unrestricted.
    pub scope: Vec<PathBuf>,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            keep_recent_days: 30,
            agent_deep_clean: false,
            custom_rules: None,
            min_mb: 0,
            scope: Vec::new(),
        }
    }
}

/// 单条规则的扫描结果。worker 只产出不可变数据，汇总阶段按原规则顺序装配，
/// 保持候选排序与 skipped 证据的稳定性。
struct RuleOutcome {
    size_bytes: i64,
    item_count: i64,
    path_sizes: Vec<PathSize>,
    execute_paths: Vec<String>,
    needs_review: bool,
    skipped_counts: BTreeMap<String, i64>,
    skipped: Vec<Skipped>,
    measured: Option<Measured>,
    candidate: Option<Candidate>,
}

#[allow(clippy::too_many_arguments)]
fn scan_one_rule(
    rule: &Rule,
    home: &Path,
    policy: &Policy,
    options: &ScanOptions,
    cancel: &CancelToken,
    state: &ScanProgressState<'_>,
    dir_workers: usize,
) -> RuleOutcome {
    let mut outcome = RuleOutcome {
        size_bytes: 0,
        item_count: 0,
        path_sizes: Vec::new(),
        execute_paths: Vec::new(),
        needs_review: false,
        skipped_counts: BTreeMap::new(),
        skipped: Vec::new(),
        measured: None,
        candidate: None,
    };
    if !rule.applies_to(std::env::consts::OS) || (rule.needs_opt_in && !options.agent_deep_clean) {
        return outcome;
    }

    let mut paths = if rule.is_discovered() {
        discover_paths(rule, home)
    } else {
        expand_rule_paths(rule, home)
    };
    if !options.scope.is_empty() {
        paths.retain(|path| {
            let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
            options.scope.iter().any(|root| {
                let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.clone());
                path == root || path.starts_with(&root) || root.starts_with(&path)
            })
        });
    }
    if rule.is_command_based() || paths.is_empty() {
        return outcome;
    }

    let seen_files = SeenFiles::default();
    let min_age = if rule.min_age_days > 0 {
        rule.min_age_days
    } else {
        options.keep_recent_days
    };
    for p in &paths {
        if cancel.is_cancelled() {
            return outcome;
        }
        match measure_path(p, policy, &seen_files, cancel, state, dir_workers) {
            Ok((bytes, count, ps)) => {
                if bytes < options.min_mb.saturating_mul(1024 * 1024) {
                    continue;
                }
                outcome.size_bytes += bytes;
                outcome.item_count += count;
                outcome.path_sizes.extend(ps);
                // contents 模式：只删除安全子项，保留根目录本身。
                if rule.effective_mode() == PathMode::Contents && p.is_dir() {
                    if let Ok(rd) = std::fs::read_dir(p) {
                        for entry in rd.flatten() {
                            if cancel.is_cancelled() {
                                return outcome;
                            }
                            let child = entry.path();
                            // read_dir 已给出 file_type：用它过策略，省掉 check() 的 lstat。
                            let Ok(file_type) = entry.file_type() else {
                                continue;
                            };
                            if policy
                                .check_with_file_type(&child, file_type.is_symlink())
                                .is_err()
                            {
                                continue;
                            }
                            // 只有需要 recency 判定时才 stat，且用 symlink_metadata
                            // 避免跟随符号链接读到目标的时间戳。
                            let recent = min_age > 0
                                && std::fs::symlink_metadata(&child)
                                    .ok()
                                    .and_then(|m| m.modified().ok())
                                    .and_then(|t| SystemTime::now().duration_since(t).ok())
                                    .is_some_and(|age| {
                                        age < std::time::Duration::from_secs(
                                            min_age.max(0) as u64 * 86400,
                                        )
                                    });
                            if !recent {
                                outcome
                                    .execute_paths
                                    .push(child.to_string_lossy().into_owned());
                            }
                        }
                    }
                } else {
                    outcome.execute_paths.push(p.to_string_lossy().into_owned());
                }
                if outcome.execute_paths.is_empty() && rule.effective_mode() == PathMode::Contents {
                    outcome.execute_paths.push(p.to_string_lossy().into_owned());
                }
                // recency guard：24h 内修改的项不默认勾选。
                if let Ok(meta) = std::fs::metadata(p)
                    && let Ok(modified) = meta.modified()
                    && let Ok(age) = SystemTime::now().duration_since(modified)
                    && age < crate::safety::RECENCY
                {
                    outcome.needs_review = true;
                }
            }
            Err(reason) => {
                let key = reason.as_str().to_string();
                *outcome.skipped_counts.entry(key.clone()).or_insert(0) += 1;
                if outcome.skipped.len() < 200 {
                    outcome.skipped.push(Skipped {
                        path: p.to_string_lossy().into_owned(),
                        reason: key,
                    });
                }
            }
        }
    }

    if outcome.size_bytes == 0 {
        return outcome;
    }
    paths.retain(|p| p.exists());
    // Go 语义：recency 只影响默认勾选，结构性可选性只由 Risk 决定。
    let selectable = rule.risk.selectable();
    let selected = rule.risk.default_selected() && !outcome.needs_review && !rule.no_path_delete;
    let identities = outcome
        .execute_paths
        .iter()
        .map(|p| crate::identity::capture(Path::new(p)))
        .collect();
    outcome.measured = Some(Measured {
        rule_id: rule.id.clone(),
        name: rule.name.clone(),
        bytes: outcome.size_bytes,
        items: outcome.item_count,
    });
    outcome.candidate = Some(Candidate {
        rule_id: rule.id.clone(),
        name: rule.name.clone(),
        risk: rule.risk,
        kind: rule.effective_kind(),
        category: rule.category.clone(),
        vendor: rule.vendor.clone(),
        paths: paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
        execute_paths: std::mem::take(&mut outcome.execute_paths),
        execution_paths_authoritative: true,
        path_mode: rule.effective_mode(),
        command: rule.command.clone(),
        size_bytes: outcome.size_bytes,
        item_count: outcome.item_count,
        regenerable: rule.regenerable,
        impact: rule.impact.clone(),
        impact_warning: rule.impact_warning.clone(),
        selectable,
        selected,
        needs_review: outcome.needs_review,
        path_sizes: std::mem::take(&mut outcome.path_sizes),
        guide: rule.guide.clone(),
        no_path_delete: rule.no_path_delete,
        min_age_days: rule.min_age_days,
        hook: rule.hook.clone(),
        identities,
    });
    outcome
}

/// 执行扫描。返回 Plan 与 skipped 证据。
pub fn scan(
    home: &Path,
    registry: &Registry,
    policy: &Policy,
    options: &ScanOptions,
    cancel: &CancelToken,
    progress: Option<&ProgressFn>,
) -> (Plan, bool) {
    let mut merged = registry.clone();
    if let Some(custom) = &options.custom_rules {
        merged.merge_from(custom);
    }
    let total = merged.rules.len() as i64;
    let state = ScanProgressState::new(total, progress);
    if cancel.is_cancelled() {
        return (Plan::default(), true);
    }

    // 规则之间互不依赖，按有界 worker 并行测量；每条规则仍由原索引归位，
    // 保持结果排序和 skipped 证据稳定。
    //
    // 规则级与目录级并行共享同一个 IO 预算（见 IoBudget），避免两层各自
    // clamp(1,4) 相乘成 16 线程去争抢磁盘队列。
    let budget = IoBudget::compute(merged.rules.len());
    let worker_count = budget.rule_workers;
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<RuleOutcome>>> =
        Mutex::new((0..merged.rules.len()).map(|_| None).collect());
    let stopped = AtomicBool::new(false);

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                loop {
                    if cancel.is_cancelled() {
                        stopped.store(true, Ordering::Relaxed);
                        break;
                    }
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= merged.rules.len() {
                        break;
                    }
                    let rule = &merged.rules[index];
                    let outcome = scan_one_rule(
                        rule,
                        home,
                        policy,
                        options,
                        cancel,
                        &state,
                        budget.dir_workers,
                    );
                    if let Ok(mut slots) = results.lock() {
                        slots[index] = Some(outcome);
                    }
                    let completed = state.done.fetch_add(1, Ordering::Relaxed) + 1;
                    state.done.store(completed.min(total), Ordering::Relaxed);
                    state.report(&rule.name, true);
                }
            });
        }
    });

    if stopped.load(Ordering::Relaxed) || cancel.is_cancelled() {
        return (Plan::default(), true);
    }

    let slots = results
        .into_inner()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut plan = Plan::default();
    for outcome in slots.into_iter().flatten() {
        for (reason, count) in outcome.skipped_counts {
            *plan.skipped_counts.entry(reason).or_insert(0) += count;
        }
        if plan.skipped.len() < 200 {
            let remaining = 200 - plan.skipped.len();
            plan.skipped
                .extend(outcome.skipped.into_iter().take(remaining));
        }
        if let Some(measured) = outcome.measured {
            plan.measured.push(measured);
        }
        if let Some(candidate) = outcome.candidate {
            plan.candidates.push(candidate);
        }
    }
    plan.recompute_selection_totals();
    plan.candidates
        .sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
    state.done.store(total, Ordering::Relaxed);
    state.report("完成", true);
    (plan, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    #[test]
    fn cancel_token_works() {
        let token = CancelToken::default();
        assert!(!token.is_cancelled());
        token.cancel();
        assert!(token.is_cancelled());
    }

    #[test]
    fn list_children_reports_directory_size() {
        let root =
            std::env::temp_dir().join(format!("cachepal-children-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("nested")).unwrap();
        std::fs::write(root.join("nested/a.bin"), vec![0u8; 4096]).unwrap();
        let policy = crate::safety::Policy::new(
            &dirs::home_dir().unwrap_or_else(|| PathBuf::from("~")),
            &Registry::default(),
            false,
        );
        let children = list_children(&policy, &root, 0, 10);
        assert_eq!(children.len(), 1);
        assert!(children[0].is_dir);
        assert_eq!(children[0].size_bytes, 4096);
        assert_eq!(children[0].item_count, 1);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn scan_real_temp_dir() {
        let tmp = std::env::temp_dir().join(format!("cachepal-scan-test-{}", std::process::id()));
        let cache = tmp.join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        let f = cache.join("a.bin");
        std::fs::write(&f, vec![0u8; 4096]).unwrap();
        // recency guard：把 mtime 设为 48h 前，才允许默认勾选。
        let old = SystemTime::now() - std::time::Duration::from_secs(48 * 3600);
        std::fs::File::open(&f).unwrap().set_modified(old).unwrap();
        std::fs::File::open(&cache)
            .unwrap()
            .set_modified(old)
            .unwrap();

        let mut reg = Registry::default();
        reg.rules.push(Rule {
            id: "test-cache".into(),
            name: "测试缓存".into(),
            risk: Risk::Safe,
            paths: vec![cache.to_string_lossy().into_owned()],
            mode: Some(PathMode::Contents),
            ..serde_json::from_value(serde_json::json!({
                "id":"test-cache","name":"测试缓存","risk":"safe",
                "paths":[],"mode":"contents"
            }))
            .unwrap()
        });
        let policy = Policy::new(&tmp, &reg, false);
        let (plan, cancelled) = scan(
            &tmp,
            &reg,
            &policy,
            &ScanOptions::default(),
            &CancelToken::default(),
            None,
        );
        assert!(!cancelled);
        assert!(!plan.candidates.is_empty());
        let c = &plan.candidates[0];
        assert!(c.selected, "safe 规则应默认勾选");
        assert!(c.size_bytes >= 4096);
        assert_eq!(
            c.execute_paths.len(),
            1,
            "paths={:?}, min_age={}",
            c.execute_paths,
            c.min_age_days
        );

        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn scan_publishes_a_final_determinate_progress_event() {
        let tmp = std::env::temp_dir().join(format!(
            "cachepal-scan-progress-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let cache = tmp.join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("a.bin"), vec![0u8; 4096]).unwrap();
        let mut reg = Registry::default();
        reg.rules.push(Rule {
            id: "progress-cache".into(),
            name: "进度缓存".into(),
            risk: Risk::Safe,
            paths: vec![cache.to_string_lossy().into_owned()],
            ..serde_json::from_value(serde_json::json!({
                "id":"progress-cache", "name":"进度缓存", "risk":"safe",
                "paths":[], "mode":"contents"
            }))
            .unwrap()
        });
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&events);
        let policy = Policy::new(&tmp, &reg, false);
        let (_, cancelled) = scan(
            &tmp,
            &reg,
            &policy,
            &ScanOptions::default(),
            &CancelToken::default(),
            Some(&move |p| captured.lock().unwrap().push(p)),
        );
        assert!(!cancelled);
        let events = events.lock().unwrap();
        let last = events.last().expect("scan must publish progress");
        assert_eq!(last.done, last.total);
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn scan_stops_when_cancelled_from_progress_callback() {
        let tmp = std::env::temp_dir().join(format!(
            "cachepal-scan-cancel-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let cache = tmp.join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("a.bin"), vec![0u8; 4096]).unwrap();
        let mut reg = Registry::default();
        reg.rules.push(Rule {
            id: "cancel-cache".into(),
            name: "取消缓存".into(),
            risk: Risk::Safe,
            paths: vec![cache.to_string_lossy().into_owned()],
            ..serde_json::from_value(serde_json::json!({
                "id":"cancel-cache", "name":"取消缓存", "risk":"safe",
                "paths":[], "mode":"contents"
            }))
            .unwrap()
        });
        let cancel = CancelToken::new();
        let callback_cancel = cancel.clone();
        let policy = Policy::new(&tmp, &reg, false);
        let (_, cancelled) = scan(
            &tmp,
            &reg,
            &policy,
            &ScanOptions::default(),
            &cancel,
            Some(&move |_| callback_cancel.cancel()),
        );
        assert!(cancelled);
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn execution_paths_preserves_explicit_empty_set() {
        let candidate = Candidate {
            paths: vec!["/display/root".into()],
            execute_paths: Vec::new(),
            execution_paths_authoritative: true,
            ..serde_json::from_value(serde_json::json!({
                "rule_id":"test", "name":"test", "risk":"safe",
                "kind":"cache", "category":"other", "vendor":"",
                "paths":["/display/root"], "path_mode":"contents",
                "size_bytes":1, "item_count":1, "regenerable":true,
                "impact":"", "selectable":true, "selected":false
            }))
            .unwrap()
        };
        assert!(candidate.execution_paths().is_empty());
    }

    #[test]
    fn seen_files_dedups_across_shards() {
        // 分片锁不能改变去重语义：同一 (dev, ino) 第二次插入必须返回 false，
        // 无论它落在哪个分片。
        let seen = SeenFiles::default();
        let mut keys = Vec::new();
        for ino in 0..1000u64 {
            keys.push((1u64, ino));
        }
        for key in &keys {
            assert!(seen.insert(*key), "首次插入应返回 true: {key:?}");
        }
        for key in &keys {
            assert!(!seen.insert(*key), "重复插入应返回 false: {key:?}");
        }
        // 不同 dev 的相同 ino 是不同文件，不应互相去重。
        assert!(seen.insert((2u64, 0)));
    }

    #[test]
    fn io_budget_never_exceeds_total_parallelism() {
        // 关键不变量：规则级 × 目录级不超过总预算，避免嵌套过度并行。
        for rule_count in [0usize, 1, 2, 4, 8, 64] {
            let budget = IoBudget::compute(rule_count);
            assert!(budget.rule_workers >= 1);
            assert!(budget.dir_workers >= 1);
            assert!(
                budget.rule_workers * budget.dir_workers <= 8,
                "规则数 {rule_count} 时预算超限: {}x{}",
                budget.rule_workers,
                budget.dir_workers
            );
        }
    }

    #[test]
    fn hardlinked_file_is_counted_once() {
        // 端到端验证去重：两个硬链接指向同一 inode，只能计一次。
        let root =
            std::env::temp_dir().join(format!("cachepal-hardlink-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let original = root.join("original.bin");
        std::fs::write(&original, vec![7u8; 8192]).unwrap();
        let link = root.join("link.bin");
        if std::fs::hard_link(&original, &link).is_err() {
            // 文件系统不支持硬链接时跳过（本测试的核心是去重语义，不是链接能力）。
            let _ = std::fs::remove_dir_all(&root);
            return;
        }

        let policy = crate::safety::Policy::new(
            &dirs::home_dir().unwrap_or_else(|| PathBuf::from("~")),
            &Registry::default(),
            false,
        );
        let progress = ScanProgressState::new(0, None);
        let (bytes, count, _) = measure_path(
            &root,
            &policy,
            &SeenFiles::default(),
            &CancelToken::default(),
            &progress,
            2,
        )
        .expect("测量应成功");

        assert_eq!(count, 1, "硬链接的两个路径只能计为一个文件");
        assert_eq!(bytes, 8192, "字节数不应因硬链接重复计入");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn plan_selection_totals_follow_selected_candidates() {
        let make = |selected: bool, bytes: i64| Candidate {
            paths: vec![format!("/tmp/{bytes}")],
            execute_paths: vec![format!("/tmp/{bytes}")],
            execution_paths_authoritative: true,
            selected,
            size_bytes: bytes,
            ..serde_json::from_value(serde_json::json!({
                "rule_id":"test", "name":"test", "risk":"safe",
                "kind":"cache", "category":"other", "vendor":"",
                "paths":[], "path_mode":"whole", "size_bytes":0,
                "item_count":1, "regenerable":true, "impact":"",
                "selectable":true, "selected":false
            }))
            .unwrap()
        };
        let mut plan = Plan {
            candidates: vec![make(true, 10), make(false, 20)],
            ..Plan::default()
        };
        plan.recompute_selection_totals();
        assert_eq!(plan.total_selected, 1);
        assert_eq!(plan.total_bytes, 10);
    }
}

//! 阶段 C 文件分析：大文件、重复文件、安装包与自定义清理规则。

use blake3;
use cachepal_core::clean::{self, CleanOptions, Ledger, Method};
use cachepal_core::diskanalysis::CancelToken;
use cachepal_core::rule::{Kind, PathMode, Registry, Risk};
use cachepal_core::safety::Policy;
use cachepal_core::scan::Candidate;
use cachepal_core::trash::{self, Trash};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub type EmitFn = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// 遍历期保留候选的硬下限（50 MiB），任意用户阈值都不会突破它。
pub const LARGE_CANDIDATE_FLOOR_BYTES: i64 = 50 << 20;
/// 单次返回条目上限，其余靠 Remainder/Filter 复用会话。
pub const LARGE_RESULT_LIMIT: usize = 2000;

fn large_floor(min_bytes: i64) -> i64 {
    min_bytes.max(LARGE_CANDIDATE_FLOOR_BYTES)
}

#[derive(Debug, Clone)]
struct FileInfo {
    path: String,
    name: String,
    parent: String,
    size: i64,
    modified_ms: i64,
    modified: String,
}

#[derive(Debug, Clone)]
struct LargeScan {
    roots: Vec<String>,
    #[allow(dead_code)]
    min_bytes: i64,
    entries: Vec<FileInfo>,
    skipped: i64,
    /// 遍历期达到文件数上限：后续文件被丢弃，结果不完整。
    truncated: bool,
}
#[derive(Debug, Clone)]
struct DupGroup {
    id: String,
    sha256: String,
    bytes_per_file: i64,
    reclaim_bytes: i64,
    shared_hint: String,
    members: Vec<FileInfo>,
    policies: Vec<bool>,
}
#[derive(Debug, Clone)]
struct DupScan {
    locations: Vec<String>,
    min_bytes: i64,
    groups: Vec<DupGroup>,
    files_scanned: i64,
    skipped: i64,
}
#[derive(Debug, Clone)]
struct CustomScan {
    roots: Vec<String>,
    #[allow(dead_code)]
    rule_names: Vec<String>,
    files: Vec<FileInfo>,
    #[allow(dead_code)]
    empty_dirs: Vec<String>,
    #[allow(dead_code)]
    missing_roots: i64,
    #[allow(dead_code)]
    truncated: bool,
}

struct FileService {
    large: HashMap<String, LargeScan>,
    duplicates: HashMap<String, DupScan>,
    installers: HashMap<String, Vec<FileInfo>>,
    custom: HashMap<String, CustomScan>,
    large_cancel: Option<(String, CancelToken)>,
    dup_cancel: Option<(String, CancelToken)>,
    emit: Option<EmitFn>,
    bin: Arc<dyn Trash + Send + Sync>,
    ledger: Ledger,
    history: HashMap<String, Vec<Value>>,
    prefs: Value,
    data_dir: PathBuf,
}

fn service() -> &'static Mutex<FileService> {
    static SERVICE: OnceLock<Mutex<FileService>> = OnceLock::new();
    SERVICE.get_or_init(|| {
        let data_dir = dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".cachepal/fileanalysis");
        let history = ["largefiles", "duplicates", "installer"]
            .into_iter()
            .filter_map(|source| {
                let raw = std::fs::read_to_string(data_dir.join(format!("{source}.json"))).ok()?;
                let value: Vec<Value> = serde_json::from_str(&raw).ok()?;
                Some((source.to_string(), value))
            })
            .collect();
        let prefs = serde_json::from_str(
            &std::fs::read_to_string(data_dir.join("custom.json")).unwrap_or_default(),
        )
        .unwrap_or_else(
            |_| json!({"schemaVersion": 1, "includeStandardRules": false, "rules": []}),
        );
        Mutex::new(FileService {
            large: HashMap::new(),
            duplicates: HashMap::new(),
            installers: HashMap::new(),
            custom: HashMap::new(),
            large_cancel: None,
            dup_cancel: None,
            emit: None,
            bin: Arc::new(trash::SystemTrash),
            ledger: Ledger::load(&data_dir.join("undo.json")),
            history,
            prefs,
            data_dir,
        })
    })
}

pub fn set_emit(emit: EmitFn) {
    if let Ok(mut s) = service().lock() {
        s.emit = Some(emit);
    }
}
fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}
fn task_id(prefix: &str) -> String {
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}
fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}
fn expand(path: &str) -> PathBuf {
    if path == "~" {
        return home();
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return home().join(rest);
    }
    PathBuf::from(path)
}
fn strings(args: &[Value], index: usize) -> Vec<String> {
    args.get(index)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(unix)]
fn inode(meta: &std::fs::Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (meta.dev(), meta.ino())
}
#[cfg(not(unix))]
fn inode(_: &std::fs::Metadata) -> (u64, u64) {
    (0, 0)
}

fn file_info(meta: &std::fs::Metadata, path: &Path) -> FileInfo {
    let modified_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0);
    let modified = chrono::DateTime::from_timestamp_millis(modified_ms)
        .map(|d| d.to_rfc3339())
        .unwrap_or_default();
    FileInfo {
        path: path.to_string_lossy().into_owned(),
        name: path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        parent: path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        size: meta.len() as i64,
        modified_ms,
        modified,
    }
}

const PROGRESS_INTERVAL_MS: u128 = 100;

#[allow(clippy::too_many_arguments)]
fn emit_scan_progress(
    emit: Option<&EmitFn>,
    event: &str,
    task: &str,
    stage: &str,
    current_path: &str,
    files_scanned: i64,
    bytes_scanned: i64,
    last_emit: &mut Option<Instant>,
    started: Instant,
    force: bool,
) {
    let Some(emit) = emit else { return };
    let now = Instant::now();
    if !force
        && last_emit.is_some_and(|last| now.duration_since(last).as_millis() < PROGRESS_INTERVAL_MS)
    {
        return;
    }
    *last_emit = Some(now);
    emit(
        event,
        json!({
            "taskId": task,
            "stage": stage,
            "currentPath": current_path,
            "filesScanned": files_scanned,
            "bytesScanned": bytes_scanned,
            "elapsedMs": now.duration_since(started).as_millis() as u64,
        }),
    );
}

fn collect_files(
    roots: &[String],
    token: &CancelToken,
    emit: Option<&EmitFn>,
    event: &str,
    task: &str,
) -> (Vec<FileInfo>, i64, bool) {
    struct Shared {
        files: Vec<FileInfo>,
        seen: HashSet<(u64, u64)>,
        skipped: i64,
        bytes_scanned: i64,
        truncated: bool,
    }

    const FILE_LIMIT: usize = 200_000;
    let started = Instant::now();
    let last_emit = Mutex::new(None::<Instant>);

    let mut skipped = 0i64;
    let mut pending = VecDeque::new();
    for root in roots {
        if token.is_cancelled() {
            break;
        }
        let root = expand(root);
        if root.exists() {
            pending.push_back(root);
        } else {
            skipped += 1;
        }
    }

    let queue = Mutex::new(pending);
    let shared = Mutex::new(Shared {
        files: Vec::new(),
        seen: HashSet::new(),
        skipped: 0,
        bytes_scanned: 0,
        truncated: false,
    });
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, 8);

    // 目录级有界 worker：每个 worker 读一个目录，文件元数据在同批次内合并，
    // 去重集合与结果只在合并时加锁，避免每个文件都争用全局状态。
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    if token.is_cancelled() {
                        break;
                    }
                    let Some(dir) = queue.lock().ok().and_then(|mut q| q.pop_front()) else {
                        break;
                    };

                    let mut local_files = Vec::new();
                    let mut local_dirs = Vec::new();
                    let mut local_skipped = 0i64;
                    let mut local_bytes = 0i64;
                    let entries = match std::fs::read_dir(&dir) {
                        Ok(entries) => entries,
                        Err(_) => {
                            if let Ok(mut state) = shared.lock() {
                                state.skipped += 1;
                            }
                            continue;
                        }
                    };
                    for entry in entries.flatten() {
                        if token.is_cancelled() {
                            break;
                        }
                        let Ok(kind) = entry.file_type() else {
                            local_skipped += 1;
                            continue;
                        };
                        if kind.is_dir() {
                            local_dirs.push(entry.path());
                            continue;
                        }
                        if !kind.is_file() {
                            continue;
                        }
                        let Ok(meta) = entry.metadata() else {
                            local_skipped += 1;
                            continue;
                        };
                        let id = inode(&meta);
                        let info = file_info(&meta, &entry.path());
                        local_bytes = local_bytes.saturating_add(info.size.max(0));
                        local_files.push((id, info));
                    }

                    let (count, bytes) = {
                        let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
                        state.skipped += local_skipped;
                        state.bytes_scanned = state.bytes_scanned.saturating_add(local_bytes);
                        for (id, info) in local_files {
                            if state.files.len() >= FILE_LIMIT {
                                state.truncated = true;
                                break;
                            }
                            if id != (0, 0) && !state.seen.insert(id) {
                                continue;
                            }
                            state.files.push(info);
                        }
                        (state.files.len() as i64, state.bytes_scanned)
                    };
                    if let Some(emit) = emit {
                        let mut last = last_emit.lock().unwrap_or_else(|e| e.into_inner());
                        emit_scan_progress(
                            Some(emit),
                            event,
                            task,
                            "analyzing",
                            &dir.to_string_lossy(),
                            count,
                            bytes,
                            &mut last,
                            started,
                            false,
                        );
                    }
                    if let Ok(mut q) = queue.lock() {
                        q.extend(local_dirs);
                    }
                }
            });
        }
    });

    let state = shared.into_inner().unwrap_or_else(|e| e.into_inner());
    let mut last = last_emit.lock().unwrap_or_else(|e| e.into_inner());
    emit_scan_progress(
        emit,
        event,
        task,
        "analyzing",
        "",
        state.files.len() as i64,
        state.bytes_scanned,
        &mut last,
        started,
        true,
    );
    (state.files, skipped + state.skipped, state.truncated)
}

/// 平台原生批量枚举快路：一次 syscall 读取目录项与属性，只对大文件候选补一次 stat。
/// 平台不支持或扫描中途失败时返回 None，由调用方回退到可移植遍历；失败的分量结果一律丢弃。
fn collect_files_native(
    roots: &[String],
    token: &CancelToken,
    emit: Option<&EmitFn>,
    event: &str,
    task: &str,
) -> Option<(Vec<FileInfo>, i64, bool)> {
    use cachepal_legacy_platform::{
        FastAnalysisQuery, FastAnalysisRecord, NameExclusions, Platform, ScanPurpose,
        current_platform,
    };

    const FILE_LIMIT: usize = 200_000;
    // 平台 LargeFiles 候选按「分配字节」筛选，稀疏文件分配字节可能为 0。
    // 这里把候选阈值放到 0，只为兜住零分配字节的文件；正常文件改用批量枚举
    // 自带的 logical_bytes（AnalysisFile）判断，避免对每个文件补一次 stat。
    let candidate_floor = 0u64;
    let exclusions = NameExclusions::default();
    let no_exclusions: &[PathBuf] = &[];
    let is_cancelled = || token.is_cancelled();
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    let mut analysis_paths = HashSet::new();
    let mut skipped = 0i64;
    let mut truncated = false;
    let mut files_checked = 0i64;
    let mut bytes_checked = 0i64;
    let mut last_emit: Option<Instant> = None;
    let started = Instant::now();

    for root in roots {
        if token.is_cancelled() {
            return None;
        }
        let root_path = expand(root);
        if !root_path.exists() {
            skipped += 1;
            continue;
        }
        let query = FastAnalysisQuery {
            // AnalysisFile 在每目录内按上限保留；取足够大以获得全部文件的逻辑大小。
            retained_file_limit: FILE_LIMIT,
            name_exclusions: &exclusions,
            excluded_roots: no_exclusions,
            root: &root_path,
            purpose: ScanPurpose::Analysis,
            large_file_minimum_bytes: candidate_floor,
            should_prune_directory: |_| false,
        };
        let result = current_platform().fast_analysis_records(
            query,
            &is_cancelled,
            &mut |path, batch_files, batch_bytes| {
                files_checked = files_checked.saturating_add(batch_files as i64);
                bytes_checked = bytes_checked.saturating_add(batch_bytes as i64);
                if let Some(emit) = emit {
                    emit_scan_progress(
                        Some(emit),
                        event,
                        task,
                        "analyzing",
                        &path.to_string_lossy(),
                        files_checked,
                        bytes_checked,
                        &mut last_emit,
                        started,
                        false,
                    );
                }
            },
            &mut |record| {
                let path = match record {
                    FastAnalysisRecord::AnalysisFile(file) => {
                        let path = file.path;
                        analysis_paths.insert(path.clone());
                        // 批量元数据已有逻辑大小；只有大文件才需要补 stat 取 inode。
                        if (file.logical_bytes as i64) < LARGE_CANDIDATE_FLOOR_BYTES {
                            return Ok(());
                        }
                        path
                    }
                    FastAnalysisRecord::LargeFileCandidate(path) => {
                        // 已被批量元数据覆盖的文件不再补 stat；零分配字节的稀疏文件只走这里。
                        if analysis_paths.contains(&path) {
                            return Ok(());
                        }
                        path
                    }
                    _ => return Ok(()),
                };
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    return Ok(());
                };
                if !meta.file_type().is_file() || (meta.len() as i64) < LARGE_CANDIDATE_FLOOR_BYTES {
                    return Ok(());
                }
                let id = inode(&meta);
                if id != (0, 0) && !seen.insert(id) {
                    return Ok(());
                }
                if files.len() >= FILE_LIMIT {
                    truncated = true;
                    return Ok(());
                }
                files.push(file_info(&meta, &path));
                Ok(())
            },
        );
        match result {
            Ok(Some(summary)) => skipped += summary.root_skipped_count as i64,
            Ok(None) | Err(_) => return None,
        }
    }

    if let Some(emit) = emit {
        emit_scan_progress(
            Some(emit),
            event,
            task,
            "analyzing",
            "",
            files_checked,
            bytes_checked,
            &mut last_emit,
            started,
            true,
        );
    }
    Some((files, skipped, truncated))
}

fn large_json(task: &str, scan: &LargeScan, min_bytes: i64) -> Value {
    let floor = large_floor(min_bytes);
    let filtered: Vec<_> = scan.entries.iter().filter(|e| e.size >= floor).collect();
    let total: i64 = filtered.iter().map(|e| e.size).sum();
    let total_count = filtered.len();
    let page_truncated = total_count > LARGE_RESULT_LIMIT;
    let returned: Vec<_> = filtered.into_iter().take(LARGE_RESULT_LIMIT).collect();
    json!({"taskId": task, "roots": scan.roots, "scannedAt": now(), "minBytes": floor,
        "totalBytes": total, "totalCount": total_count, "returnedCount": returned.len(),
        "truncated": page_truncated || scan.truncated, "scanTruncated": scan.truncated,
        "skippedCount": scan.skipped, "entries": returned.iter().map(|e| json!({
            "name": e.name, "path": e.path, "parentPath": e.parent, "size": e.size, "modified": e.modified
        })).collect::<Vec<_>>()})
}

fn dup_json(task: &str, scan: &DupScan, offset: usize, limit: usize) -> Value {
    let total_reclaim: i64 = scan.groups.iter().map(|g| g.reclaim_bytes).sum();
    let groups: Vec<_> = scan.groups.iter().skip(offset).take(limit).map(|g| json!({
        "id": g.id, "sha256": g.sha256, "bytesPerFile": g.bytes_per_file, "reclaimBytes": g.reclaim_bytes,
        "sharedHint": g.shared_hint, "members": g.members.iter().zip(&g.policies).map(|(m, protected)| json!({
            "path": m.path, "name": m.name, "parentPath": m.parent, "size": m.size, "modified": m.modified,
            "policy": if *protected { "protected" } else { "cleanable" }
        })).collect::<Vec<_>>()
    })).collect();
    json!({"taskId": task, "locations": scan.locations, "minBytes": scan.min_bytes, "scannedAt": now(),
        "filesScanned": scan.files_scanned, "skippedCount": scan.skipped, "degraded": false,
        "totalReclaim": total_reclaim, "groupCount": scan.groups.len(), "groups": groups,
        "offset": offset, "total": scan.groups.len()})
}

fn hash_file(path: &Path) -> Option<String> {
    let mut input = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = match std::io::Read::read(&mut input, &mut buffer) {
            Ok(n) => n,
            Err(_) => return None,
        };
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Some(hasher.finalize().to_hex().to_string())
}

const SAMPLE_BYTES: usize = 16 * 1024;
const MAX_HASH_WORKERS: usize = 4;
const MAX_HASH_CACHE_ENTRIES: usize = 100_000;
const HASH_CACHE_VERSION: u32 = 2;

fn sample_hash(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = [0u8; SAMPLE_BYTES];
    let mut filled = 0usize;
    while filled < buf.len() {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(_) => return None,
        }
    }
    let mut hasher = blake3::Hasher::new();
    hasher.update(&buf[..filled]);
    Some(hasher.finalize().to_hex().to_string())
}

#[derive(Serialize, Deserialize)]
struct HashCacheRow {
    path: String,
    size: i64,
    #[serde(rename = "mtimeMs")]
    mtime_ms: i64,
    hash: String,
}

#[derive(Serialize, Deserialize)]
struct HashCacheFile {
    version: u32,
    rows: Vec<HashCacheRow>,
}

struct HashCache {
    path: PathBuf,
    rows: HashMap<String, (i64, i64, String)>,
}

impl HashCache {
    fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("duplicates-hash-cache.json");
        let mut rows = HashMap::new();
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(file) = serde_json::from_str::<HashCacheFile>(&raw)
            && file.version == HASH_CACHE_VERSION
        {
            for row in file.rows {
                rows.insert(row.path, (row.size, row.mtime_ms, row.hash));
            }
        }
        Self { path, rows }
    }
    fn get(&self, path: &str, size: i64, mtime_ms: i64) -> Option<String> {
        self.rows
            .get(path)
            .filter(|(s, m, _)| *s == size && *m == mtime_ms)
            .map(|(_, _, h)| h.clone())
    }
    fn put(&mut self, path: &str, size: i64, mtime_ms: i64, hash: String) {
        if self.rows.len() >= MAX_HASH_CACHE_ENTRIES
            && let Some(victim) = self.rows.keys().next().cloned()
        {
            self.rows.remove(&victim);
        }
        self.rows.insert(path.to_string(), (size, mtime_ms, hash));
    }
    fn save(&self) {
        let rows: Vec<_> = self
            .rows
            .iter()
            .take(MAX_HASH_CACHE_ENTRIES)
            .map(|(path, (size, mtime_ms, hash))| HashCacheRow {
                path: path.clone(),
                size: *size,
                mtime_ms: *mtime_ms,
                hash: hash.clone(),
            })
            .collect();
        let file = HashCacheFile {
            version: HASH_CACHE_VERSION,
            rows,
        };
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(data) = serde_json::to_vec_pretty(&file) {
            let _ = std::fs::write(&self.path, data);
        }
    }
}

fn shared_hint_for(members: &[FileInfo]) -> (String, Vec<i64>) {
    let usages: Vec<_> = members
        .iter()
        .filter_map(|m| cachepal_core::diskusage::probe(Path::new(&m.path)).ok())
        .collect();
    let known = usages.len() == members.len();
    if !known {
        return ("unknown".into(), members.iter().map(|m| m.size).collect());
    }
    let mut inodes = HashSet::new();
    for u in &usages {
        inodes.insert((u.dev, u.inode));
    }
    let clones = usages
        .iter()
        .filter(|u| u.clone_known && u.may_share && u.clone_refs > 1)
        .count();
    let hint = if clones == usages.len() {
        "all_clones"
    } else if clones > 0 {
        "partial_clones"
    } else if inodes.len() < usages.len() {
        "hard_linked"
    } else {
        "independent"
    };
    let reclaim = usages
        .iter()
        .map(|u| {
            if u.hard_links > 1 {
                0
            } else if u.clone_known {
                u.private_bytes
            } else {
                u.allocated_bytes
            }
        })
        .collect();
    (hint.into(), reclaim)
}

#[allow(clippy::too_many_arguments)]
fn build_duplicates(
    files: Vec<FileInfo>,
    min_bytes: i64,
    skipped: i64,
    token: &CancelToken,
    locations: &[String],
    emit: &EmitFn,
    task: &str,
    data_dir: &Path,
) -> DupScan {
    let mut by_size: HashMap<i64, Vec<FileInfo>> = HashMap::new();
    let mut scanned = 0;
    for file in files {
        scanned += 1;
        if file.size >= min_bytes {
            by_size.entry(file.size).or_default().push(file);
        }
    }
    let registry = Registry::default();
    let policy = Policy::allow_user_dirs(&home(), &registry, false);
    let mut cache = HashCache::load(data_dir);
    let mut groups = Vec::new();
    let mut hashed = 0;
    let hash_started = Instant::now();
    let mut hash_last_emit: Option<Instant> = None;
    for (size, mut entries) in by_size {
        if entries.len() < 2 || token.is_cancelled() {
            continue;
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        // 16 KiB 采样先筛一层：采样不同的文件不必读全量。
        let mut samples: HashMap<String, Vec<FileInfo>> = HashMap::new();
        for entry in entries {
            if let Some(s) = sample_hash(Path::new(&entry.path)) {
                samples.entry(s).or_default().push(entry);
            }
        }
        for bucket in samples.into_values() {
            if bucket.len() < 2 || token.is_cancelled() {
                continue;
            }
            // 最多 4 个 worker：cached 命中不占 worker。
            let results: Vec<Option<String>> = if bucket.len() <= 1 {
                bucket
                    .iter()
                    .map(|e| cache.get(&e.path, size, e.modified_ms))
                    .collect()
            } else {
                let next = std::sync::atomic::AtomicUsize::new(0);
                let out: Mutex<Vec<Option<String>>> = Mutex::new(vec![None; bucket.len()]);
                let workers = MAX_HASH_WORKERS.min(bucket.len());
                std::thread::scope(|scope| {
                    for _ in 0..workers {
                        scope.spawn(|| {
                            loop {
                                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                                if i >= bucket.len() {
                                    break;
                                }
                                let entry = &bucket[i];
                                let hash = cache
                                    .get(&entry.path, size, entry.modified_ms)
                                    .or_else(|| hash_file(Path::new(&entry.path)));
                                if let Ok(mut out) = out.lock() {
                                    out[i] = hash;
                                }
                            }
                        });
                    }
                });
                out.into_inner().unwrap_or_default()
            };
            let mut hashes: HashMap<String, Vec<FileInfo>> = HashMap::new();
            for (entry, hash) in bucket.into_iter().zip(results) {
                hashed += 1;
                if let Some(h) = hash {
                    if cache.get(&entry.path, size, entry.modified_ms).as_deref()
                        != Some(h.as_str())
                    {
                        cache.put(&entry.path, size, entry.modified_ms, h.clone());
                    }
                    hashes.entry(h).or_default().push(entry.clone());
                }
                let now = Instant::now();
                if hash_last_emit.is_none()
                    || now
                        .duration_since(hash_last_emit.unwrap_or(now))
                        .as_millis()
                        >= PROGRESS_INTERVAL_MS
                {
                    hash_last_emit = Some(now);
                    emit(
                        "sysmaint:duplicates:progress",
                        json!({"taskId": task, "stage": "hashing", "currentPath": entry.path,
                        "filesScanned": scanned, "hashedFiles": hashed, "bytesScanned": 0,
                        "elapsedMs": now.duration_since(hash_started).as_millis() as u64}),
                    );
                }
            }
            for (hash, members) in hashes {
                if members.len() < 2 {
                    continue;
                }
                let policies: Vec<bool> = members
                    .iter()
                    .map(|m| policy.check(Path::new(&m.path)).is_err())
                    .collect();
                let (hint, per_file) = shared_hint_for(&members);
                let reclaim = per_file
                    .iter()
                    .zip(&policies)
                    .filter(|(_, p)| !**p)
                    .skip(1)
                    .map(|(b, _)| *b)
                    .sum::<i64>();
                groups.push(DupGroup {
                    id: format!("dup-{}", groups.len()),
                    sha256: hash,
                    bytes_per_file: members[0].size,
                    reclaim_bytes: reclaim,
                    shared_hint: hint,
                    members,
                    policies,
                });
            }
        }
    }
    emit(
        "sysmaint:duplicates:progress",
        json!({"taskId": task, "stage": "hashing", "currentPath": "", "filesScanned": scanned,
        "hashedFiles": hashed, "bytesScanned": 0,
        "elapsedMs": hash_started.elapsed().as_millis() as u64}),
    );
    cache.save();
    groups.sort_by_key(|a| std::cmp::Reverse(a.reclaim_bytes));
    DupScan {
        locations: locations.to_vec(),
        min_bytes,
        groups,
        files_scanned: scanned,
        skipped,
    }
}

fn start_large(roots: Vec<String>, min_bytes: i64) -> String {
    start_large_files(roots, min_bytes, None)
}

/// 前端「快速扫描（仅 macOS）」通过第三个参数传入；缺省仍为全量遍历。
fn large_quick_mode(args: &[Value]) -> bool {
    args.get(2).and_then(Value::as_str) == Some("quick")
}

fn start_large_files(roots: Vec<String>, min_bytes: i64, matched: Option<Vec<FileInfo>>) -> String {
    let task = task_id("large");
    let token = CancelToken::new();
    let (emit, _) = {
        let mut s = service().lock().unwrap();
        if let Some((_, old)) = s.large_cancel.take() {
            old.cancel();
        }
        s.large_cancel = Some((task.clone(), token.clone()));
        (
            s.emit.clone().unwrap_or_else(|| Arc::new(|_, _| {})),
            s.data_dir.clone(),
        )
    };
    let worker_task = task.clone();
    std::thread::spawn(move || {
        let (mut entries, skipped, truncated) = match matched {
            Some(files) => (files, 0, false),
            None => collect_files_native(
                &roots,
                &token,
                Some(&emit),
                "sysmaint:largefiles:progress",
                &worker_task,
            )
            .unwrap_or_else(|| {
                collect_files(
                    &roots,
                    &token,
                    Some(&emit),
                    "sysmaint:largefiles:progress",
                    &worker_task,
                )
            }),
        };
        entries.retain(|e| e.size >= large_floor(min_bytes));
        entries.sort_by(|a, b| b.size.cmp(&a.size).then(a.path.cmp(&b.path)));
        let matched_bytes = entries.iter().map(|e| e.size.max(0)).sum::<i64>();
        emit(
            "sysmaint:largefiles:progress",
            json!({"taskId": worker_task, "stage": "analyzing", "currentPath": "", "filesScanned": entries.len(), "bytesScanned": matched_bytes, "elapsedMs": 0}),
        );
        let scan = LargeScan {
            roots: roots.clone(),
            min_bytes,
            entries,
            skipped,
            truncated,
        };
        let value = large_json(&worker_task, &scan, min_bytes);
        let mut s = service().lock().unwrap();
        s.large.insert(worker_task.clone(), scan);
        if s.large.len() > 8
            && let Some(old) = s.large.keys().min().cloned()
        {
            s.large.remove(&old);
        }
        if s.large_cancel
            .as_ref()
            .is_some_and(|(id, _)| id == &worker_task)
        {
            s.large_cancel = None;
        }
        drop(s);
        emit("sysmaint:largefiles:done", value);
    });
    task
}

#[cfg(target_os = "macos")]
fn spotlight_file_infos(roots: &[String], min_bytes: i64) -> Result<Vec<FileInfo>, String> {
    let floor = large_floor(min_bytes);
    let mdfind = ["/usr/bin/mdfind", "/bin/mdfind"]
        .iter()
        .find(|p| Path::new(p).is_file())
        .ok_or_else(|| "快速路径不可用".to_string())?;
    let query = format!("kMDItemFSSize >= {floor}");
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for root in roots {
        let Ok(result) = std::process::Command::new(mdfind)
            .args(["-onlyin", root, &query])
            .output()
        else {
            continue;
        };
        if !result.status.success() {
            return Err("快速路径不可用".into());
        }
        for line in String::from_utf8_lossy(&result.stdout).lines() {
            let path = line.trim();
            if path.is_empty() || !seen.insert(path.to_string()) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(path) else {
                continue;
            };
            if !meta.file_type().is_file() || (meta.len() as i64) < floor {
                continue;
            }
            out.push(file_info(&meta, Path::new(path)));
        }
    }
    Ok(out)
}

#[cfg(not(target_os = "macos"))]
fn spotlight_file_infos(_roots: &[String], _min_bytes: i64) -> Result<Vec<FileInfo>, String> {
    Err("快速路径不可用".into())
}

fn start_large_spotlight(
    roots: Vec<String>,
    min_bytes: i64,
    matched: Option<Vec<FileInfo>>,
) -> String {
    let task = task_id("large");
    let token = CancelToken::new();
    let (emit, _) = {
        let mut s = service().lock().unwrap();
        if let Some((_, old)) = s.large_cancel.take() {
            old.cancel();
        }
        s.large_cancel = Some((task.clone(), token.clone()));
        (
            s.emit.clone().unwrap_or_else(|| Arc::new(|_, _| {})),
            s.data_dir.clone(),
        )
    };
    let worker_task = task.clone();
    std::thread::spawn(move || {
        let mut entries = match matched {
            Some(files) => files,
            None => match spotlight_file_infos(&roots, min_bytes) {
                Ok(files) => files,
                Err(e) => {
                    emit(
                        "sysmaint:largefiles:error",
                        json!({"taskId": worker_task, "error": e}),
                    );
                    if let Ok(mut s) = service().lock()
                        && s.large_cancel
                            .as_ref()
                            .is_some_and(|(id, _)| id == &worker_task)
                    {
                        s.large_cancel = None;
                    }
                    return;
                }
            },
        };
        let floor = large_floor(min_bytes);
        entries.retain(|e| e.size >= floor);
        entries.sort_by(|a, b| b.size.cmp(&a.size).then(a.path.cmp(&b.path)));
        emit(
            "sysmaint:largefiles:progress",
            json!({"taskId": worker_task, "stage": "analyzing", "filesScanned": entries.len(), "bytesScanned": 0, "elapsedMs": 0}),
        );
        let scan = LargeScan {
            roots: roots.clone(),
            min_bytes,
            entries,
            skipped: 0,
            truncated: false,
        };
        let value = large_json(&worker_task, &scan, min_bytes);
        let mut s = service().lock().unwrap();
        s.large.insert(worker_task.clone(), scan);
        if s.large.len() > 8
            && let Some(old) = s.large.keys().min().cloned()
        {
            s.large.remove(&old);
        }
        if s.large_cancel
            .as_ref()
            .is_some_and(|(id, _)| id == &worker_task)
        {
            s.large_cancel = None;
        }
        drop(s);
        emit("sysmaint:largefiles:done", value);
    });
    task
}

fn start_duplicates(locations: Vec<String>, min_bytes: i64) -> String {
    start_duplicate_files(locations, min_bytes, None)
}

fn start_duplicate_files(
    locations: Vec<String>,
    min_bytes: i64,
    matched: Option<Vec<FileInfo>>,
) -> String {
    let task = task_id("duplicates");
    let token = CancelToken::new();
    let (emit, data_dir) = {
        let mut s = service().lock().unwrap();
        if let Some((_, old)) = s.dup_cancel.take() {
            old.cancel();
        }
        s.dup_cancel = Some((task.clone(), token.clone()));
        (
            s.emit.clone().unwrap_or_else(|| Arc::new(|_, _| {})),
            s.data_dir.clone(),
        )
    };
    let worker_task = task.clone();
    std::thread::spawn(move || {
        emit(
            "sysmaint:duplicates:progress",
            json!({"taskId": worker_task, "stage": "analyzing", "currentPath": "", "filesScanned": 0, "bytesScanned": 0, "elapsedMs": 0}),
        );
        let (files, skipped) = match matched {
            Some(files) => (files, 0),
            None => {
                let (files, skipped, _) = collect_files(
                    &locations,
                    &token,
                    Some(&emit),
                    "sysmaint:duplicates:progress",
                    &worker_task,
                );
                (files, skipped)
            }
        };
        let scan = build_duplicates(
            files,
            min_bytes,
            skipped,
            &token,
            &locations,
            &emit,
            &worker_task,
            &data_dir,
        );
        let value = dup_json(&worker_task, &scan, 0, 100);
        let mut s = service().lock().unwrap();
        s.duplicates.insert(worker_task.clone(), scan);
        if s.duplicates.len() > 8
            && let Some(old) = s.duplicates.keys().min().cloned()
        {
            s.duplicates.remove(&old);
        }
        if s.dup_cancel
            .as_ref()
            .is_some_and(|(id, _)| id == &worker_task)
        {
            s.dup_cancel = None;
        }
        drop(s);
        emit("sysmaint:duplicates:done", value);
    });
    task
}

const WINDOWS_MSI_MIN_AGE: std::time::Duration = std::time::Duration::from_secs(14 * 24 * 60 * 60);

/// 平台识别：Windows 仅收 ≥14 天的 .msi；macOS/Linux 按扩展名，
/// .zip 仅在名称含 installer/setup 时纳入，避免误删普通压缩包。
fn installer_ext(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.')?.1;
    if cfg!(windows) {
        return (ext == "msi").then_some("msi");
    }
    match ext {
        "dmg" => Some("dmg"),
        "pkg" => Some("pkg"),
        "mpkg" => Some("pkg"),
        "iso" => Some("iso"),
        "xip" => Some("xip"),
        "zip" => {
            if lower.contains("installer") || lower.contains("setup") {
                Some("zip")
            } else {
                None
            }
        }
        _ => None,
    }
}

fn is_ole_compound(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut buf = [0u8; 8];
    if f.read_exact(&mut buf).is_err() {
        return false;
    }
    buf == [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]
}

fn installer_file(path: &Path, name: &str, modified_ms: i64) -> bool {
    let Some(_) = installer_ext(name) else {
        return false;
    };
    if cfg!(windows) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        if now.saturating_sub(modified_ms) < WINDOWS_MSI_MIN_AGE.as_millis() as i64 {
            return false;
        }
        return is_ole_compound(path);
    }
    true
}

fn installer_default_roots() -> Vec<String> {
    let home = home();
    let mut candidates = vec![home.join("Downloads"), home.join("Desktop")];
    if !cfg!(windows) && !cfg!(target_os = "linux") {
        candidates.push(home.join("Library/Caches/Homebrew"));
        candidates.push(home.join("Library/Containers/com.apple.mail/Data/Library/Mail Downloads"));
        candidates.push(home.join("Library/Mobile Documents/com~apple~CloudDocs/Downloads"));
    }
    candidates
        .into_iter()
        .filter(|p| p.is_dir())
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

fn scan_installers(roots: &[String]) -> Value {
    let roots = if roots.is_empty() {
        installer_default_roots()
    } else {
        roots.to_vec()
    };
    let token = CancelToken::new();
    let (files, _, _) = collect_files(&roots, &token, None, "", "");
    let items: Vec<FileInfo> = files
        .into_iter()
        .filter(|f| installer_file(Path::new(&f.path), &f.name, f.modified_ms))
        .collect();
    let total: i64 = items.iter().map(|f| f.size).sum();
    let task = task_id("installer");
    {
        let mut s = service().lock().unwrap();
        s.installers.insert(task.clone(), items.clone());
        if s.installers.len() > 8
            && let Some(old) = s.installers.keys().min().cloned()
        {
            s.installers.remove(&old);
        }
    }
    json!({"taskId": task, "roots": roots, "scannedAt": now(), "totalBytes": total,
        "items": items.iter().map(|f| json!({"name": f.name, "path": f.path, "size": f.size, "modified": f.modified,
            "source": f.parent, "kind": installer_ext(&f.name).unwrap_or("")})).collect::<Vec<_>>()})
}

fn rule_matches(rule: &Value, file: &FileInfo) -> bool {
    let roots = rule
        .get("roots")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>())
        .unwrap_or_default();
    if !roots.iter().any(|r| {
        let root = expand(r);
        Path::new(&file.path).strip_prefix(&root).is_ok()
    }) {
        return false;
    }
    let min = rule
        .get("minimumMB")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .max(0.0)
        * 1024.0
        * 1024.0;
    let max = rule
        .get("maximumMB")
        .and_then(Value::as_f64)
        .unwrap_or(-1.0)
        * 1024.0
        * 1024.0;
    if (file.size as f64) < min || (max >= 0.0 && (file.size as f64) > max) {
        return false;
    }
    if let Some(patterns) = rule.get("namePatterns").and_then(Value::as_array)
        && !patterns.is_empty()
        && !patterns.iter().filter_map(Value::as_str).any(|p| {
            glob::Pattern::new(p)
                .map(|g| g.matches(&file.name))
                .unwrap_or(false)
        })
    {
        return false;
    }
    let days = rule
        .get("modifiedDays")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .max(0);
    match rule
        .get("modifiedMode")
        .and_then(Value::as_str)
        .unwrap_or("any")
    {
        "before"
            if days > 0
                && file.modified_ms
                    > (chrono::Utc::now() - chrono::Duration::days(days)).timestamp_millis() =>
        {
            return false;
        }
        "after"
            if days > 0
                && file.modified_ms
                    < (chrono::Utc::now() - chrono::Duration::days(days)).timestamp_millis() =>
        {
            return false;
        }
        _ => {}
    }
    true
}

fn prepare_custom(prefs: &Value) -> Value {
    let rules = prefs
        .get("rules")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let roots: Vec<String> = rules
        .iter()
        .filter_map(|r| r.get("roots"))
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    let mut files = Vec::new();
    let mut empty_dirs = Vec::new();
    let mut seen = HashSet::new();
    let mut truncated = false;
    let mut missing = 0;
    for rule in &rules {
        let recursive = rule
            .get("recursive")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let remove_empty = rule
            .get("removeEmptyDirectories")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let same_fs = rule
            .get("sameFilesystem")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let rule_roots = rule
            .get("roots")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>())
            .unwrap_or_default();
        for root_name in rule_roots {
            let root = expand(root_name);
            let root_meta = match std::fs::symlink_metadata(&root) {
                Ok(meta) if meta.is_dir() => meta,
                _ => {
                    missing += 1;
                    continue;
                }
            };
            let root_id = inode(&root_meta);
            let walker = if recursive {
                walkdir::WalkDir::new(&root)
                    .follow_links(false)
                    .same_file_system(same_fs)
            } else {
                walkdir::WalkDir::new(&root)
                    .follow_links(false)
                    .max_depth(1)
                    .same_file_system(same_fs)
            };
            let mut dirs: Vec<(PathBuf, bool)> = Vec::new();
            for entry in walker {
                let entry = match entry {
                    Ok(e) => e,
                    Err(_) => continue,
                };
                if same_fs
                    && entry.path() != root
                    && let Ok(meta) = std::fs::symlink_metadata(entry.path())
                    && inode(&meta).0 != root_id.0
                {
                    continue;
                }
                if entry.file_type().is_dir() {
                    dirs.push((entry.path().to_path_buf(), entry.depth() > 0));
                    continue;
                }
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if !meta.is_file() || files.len() >= 200_000 {
                    if files.len() >= 200_000 {
                        truncated = true;
                    }
                    continue;
                }
                let file = file_info(&meta, entry.path());
                if rule_matches(rule, &file) && seen.insert(file.path.clone()) {
                    files.push(file);
                }
            }
            if remove_empty {
                dirs.sort_by_key(|(path, _)| std::cmp::Reverse(path.components().count()));
                for (dir, below_root) in dirs {
                    if !below_root {
                        continue;
                    }
                    if std::fs::read_dir(&dir).is_ok_and(|mut entries| entries.next().is_none())
                        && empty_dirs.len() < 200_000
                    {
                        empty_dirs.push(dir.to_string_lossy().into_owned());
                    }
                }
            }
        }
    }
    let scan_id = task_id("custom");
    let rule_names: Vec<String> = rules
        .iter()
        .filter_map(|r| r.get("name"))
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    {
        let mut s = service().lock().unwrap();
        s.custom.insert(
            scan_id.clone(),
            CustomScan {
                roots: roots.clone(),
                rule_names: rule_names.clone(),
                files: files.clone(),
                empty_dirs: empty_dirs.clone(),
                missing_roots: missing,
                truncated,
            },
        );
        if s.custom.len() > 8
            && let Some(old) = s.custom.keys().min().cloned()
        {
            s.custom.remove(&old);
        }
    }
    json!({"scanId": scan_id, "fileCount": files.len(), "bytesCount": files.iter().map(|f| f.size).sum::<i64>(),
        "emptyDirCount": empty_dirs.len(), "missingRoots": missing, "truncated": truncated, "roots": roots, "ruleNames": rule_names})
}

fn delete_files(source: &str, scan_id: &str, paths: &[String], keep_one: bool) -> Value {
    let task = task_id(source);
    let mut s = service().lock().unwrap();
    let known: HashMap<String, FileInfo> = match source {
        "largefiles" => s
            .large
            .get(scan_id)
            .map(|x| {
                x.entries
                    .iter()
                    .map(|f| (f.path.clone(), f.clone()))
                    .collect()
            })
            .unwrap_or_default(),
        "duplicates" => s
            .duplicates
            .get(scan_id)
            .map(|x| {
                x.groups
                    .iter()
                    .flat_map(|g| g.members.clone())
                    .map(|f| (f.path.clone(), f))
                    .collect()
            })
            .unwrap_or_default(),
        "installer" => s
            .installers
            .get(scan_id)
            .map(|x| x.iter().map(|f| (f.path.clone(), f.clone())).collect())
            .unwrap_or_default(),
        _ => HashMap::new(),
    };
    if known.is_empty() {
        return json!({"taskId": task, "deletedCount": 0, "skippedCount": 0, "failedCount": 1, "reclaimed": 0, "undoable": false,
        "items": [{"path": "", "status": "failed", "note": "扫描会话已失效，请重新扫描"}]});
    }
    let registry = Registry::default();
    let policy = Policy::allow_user_dirs(&home(), &registry, false);
    let selected: HashSet<&str> = paths.iter().map(String::as_str).collect();
    let mut candidates = Vec::new();
    let mut items = Vec::new();
    let mut skipped = 0;
    let mut seen = HashSet::new();
    if keep_one && let Some(scan) = s.duplicates.get(scan_id) {
        for group in &scan.groups {
            let chosen: Vec<_> = group
                .members
                .iter()
                .filter(|m| selected.contains(m.path.as_str()))
                .collect();
            if chosen.len() == group.members.len() && !chosen.is_empty() {
                skipped += 1;
                for member in &chosen {
                    items.push(json!({"path": member.path, "status": "skipped", "note": "每组至少保留一个文件"}));
                }
            }
        }
    }
    if keep_one && source == "duplicates" && !items.is_empty() {
        // ValidateDeletion in the reference service is fail-closed: selecting
        // every cleanable member of any group rejects the whole request.
        return json!({"taskId": task, "deletedCount": 0, "skippedCount": 0, "failedCount": 1, "reclaimed": 0, "undoable": false,
            "items": [{"path": "", "status": "failed", "note": "每组至少保留一个副本"}]});
    }
    for path in paths {
        if !seen.insert(path) {
            continue;
        }
        let Some(file) = known.get(path) else {
            skipped += 1;
            items.push(json!({"path": path, "status": "skipped", "note": "路径不在扫描结果中"}));
            continue;
        };
        if keep_one
            && s.duplicates.get(scan_id).is_some_and(|scan| {
                scan.groups.iter().any(|g| {
                    g.members.len() > 1
                        && g.members.iter().all(|m| selected.contains(m.path.as_str()))
                        && g.members[0].path == *path
                })
            })
        {
            continue;
        }
        let p = Path::new(&file.path);
        let Ok(meta) = std::fs::symlink_metadata(p) else {
            skipped += 1;
            items.push(json!({"path": path, "status": "skipped", "note": "文件已不存在"}));
            continue;
        };
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        if policy.check(p).is_err()
            || meta.len() as i64 != file.size
            || modified != file.modified_ms
        {
            skipped += 1;
            items.push(json!({"path": path, "status": "skipped", "note": "文件受保护或已变化"}));
            continue;
        }
        candidates.push(Candidate {
            rule_id: format!("{source}:{}", file.name),
            name: file.name.clone(),
            risk: Risk::Confirm,
            kind: Kind::Cache,
            category: "other".into(),
            vendor: String::new(),
            paths: vec![file.path.clone()],
            execute_paths: vec![file.path.clone()],
            execution_paths_authoritative: true,
            path_mode: PathMode::Whole,
            command: Vec::new(),
            size_bytes: file.size,
            item_count: 1,
            regenerable: false,
            impact: String::new(),
            impact_warning: String::new(),
            selectable: true,
            selected: true,
            needs_review: true,
            path_sizes: Vec::new(),
            guide: Vec::new(),
            no_path_delete: false,
            min_age_days: 0,
            identities: vec![cachepal_core::identity::capture(std::path::Path::new(
                &file.path,
            ))],
            hook: String::new(),
        });
    }
    let options = CleanOptions {
        confirm_measure_only: true,
        ..Default::default()
    };
    let outcomes = clean::execute(
        &candidates,
        &options,
        Method::Trash,
        false,
        &policy,
        s.bin.as_ref(),
    );
    let mut deleted = 0;
    let mut failed = 0;
    let mut reclaimed = 0;
    for (c, o) in candidates.iter().zip(&outcomes) {
        if let Some(skip) = o.skipped.first() {
            failed += 1;
            items.push(json!({"path": c.paths[0], "status": "failed", "note": skip.reason}));
        } else if !o.moved.is_empty() {
            deleted += 1;
            reclaimed += o.freed_bytes;
            items.push(json!({"path": c.paths[0], "status": "deleted"}));
        }
    }
    let undoable = outcomes.iter().any(|o| !o.moved.is_empty());
    if undoable {
        s.ledger.record(&task, Method::Trash, outcomes);
        let _ = s.ledger.save(&s.data_dir.join("undo.json"));
        let record = json!({"id": task, "startedAt": now(), "reclaimedBytes": reclaimed, "deletedCount": deleted,
            "skippedCount": skipped, "failedCount": failed, "method": "trash", "results": [], "undoable": true, "source": source});
        s.history
            .entry(source.to_string())
            .or_default()
            .insert(0, record);
        let _ = std::fs::write(
            s.data_dir.join(format!("{source}.json")),
            serde_json::to_vec_pretty(s.history.get(source).unwrap()).unwrap_or_default(),
        );
    }
    json!({"taskId": task, "deletedCount": deleted, "skippedCount": skipped, "failedCount": failed, "reclaimed": reclaimed, "undoable": undoable, "items": items})
}

fn undo(source: &str, id: &str) -> Value {
    let mut s = service().lock().unwrap();
    let Some(entry) = s.ledger.runs.remove(id) else {
        return json!(false);
    };
    let ok = clean::undo(&entry.results, s.bin.as_ref()).is_empty();
    if ok {
        let _ = s.ledger.save(&s.data_dir.join("undo.json"));
        let path = s.data_dir.join(format!("{source}.json"));
        if let Some(history) = s.history.get_mut(source) {
            for h in history.iter_mut() {
                if h["id"] == id {
                    h["undoable"] = json!(false);
                }
            }
            let _ = std::fs::write(path, serde_json::to_vec_pretty(history).unwrap_or_default());
        }
    } else {
        s.ledger.runs.insert(id.to_string(), entry);
    }
    json!(ok)
}

pub fn dispatch(call: &str, args: Vec<Value>) -> Option<Value> {
    match call {
        "LargeFilesService.ScanSpotlight" => {
            let roots = strings(&args, 0);
            let min = args
                .get(1)
                .and_then(Value::as_i64)
                .unwrap_or(100)
                .max(0)
                .saturating_mul(1024 * 1024);
            Some(json!(start_large_spotlight(roots, min, None)))
        }
        "LargeFilesService.ScanSpotlightCustom" => {
            let scan_id = args.first().and_then(Value::as_str).unwrap_or("");
            let min = args
                .get(2)
                .and_then(Value::as_i64)
                .unwrap_or(100)
                .max(0)
                .saturating_mul(1024 * 1024);
            let matched = {
                let s = service().lock().ok()?;
                s.custom
                    .get(scan_id)
                    .map(|scan| (scan.roots.clone(), scan.files.clone()))
            };
            Some(json!(match matched {
                Some((roots, files)) => start_large_spotlight(roots, min, Some(files)),
                None => String::new(),
            }))
        }
        "LargeFilesService.Scan" => {
            let roots = strings(&args, 0);
            let min = args
                .get(1)
                .and_then(Value::as_i64)
                .unwrap_or(100)
                .max(0)
                .saturating_mul(1024 * 1024);
            let quick = large_quick_mode(&args);
            Some(json!(if quick {
                start_large_spotlight(roots, min, None)
            } else {
                start_large(roots, min)
            }))
        }
        "LargeFilesService.ScanCustom" => {
            let scan_id = args.first().and_then(Value::as_str).unwrap_or("");
            let min = args
                .get(2)
                .and_then(Value::as_i64)
                .unwrap_or(100)
                .max(0)
                .saturating_mul(1024 * 1024);
            let matched = {
                let s = service().lock().ok()?;
                s.custom
                    .get(scan_id)
                    .map(|scan| (scan.roots.clone(), scan.files.clone()))
            };
            Some(json!(match matched {
                Some((roots, files)) => start_large_files(roots, min, Some(files)),
                None => String::new(),
            }))
        }
        "LargeFilesService.Filter" => {
            let id = args.first().and_then(Value::as_str).unwrap_or("");
            let min = args
                .get(1)
                .and_then(Value::as_i64)
                .unwrap_or(100)
                .max(0)
                .saturating_mul(1024 * 1024);
            let s = service().lock().ok()?;
            Some(
                s.large
                    .get(id)
                    .map(|scan| large_json(id, scan, min))
                    .unwrap_or_else(|| json!({"taskId": id, "roots": [], "entries": []})),
            )
        }
        "LargeFilesService.Cancel" => {
            let mut s = service().lock().ok()?;
            Some(json!(if let Some((_, token)) = s.large_cancel.take() {
                token.cancel();
                true
            } else {
                false
            }))
        }
        "LargeFilesService.Delete" => Some(delete_files(
            "largefiles",
            args.first().and_then(Value::as_str).unwrap_or(""),
            &strings(&args, 1),
            false,
        )),
        "LargeFilesService.Undo" => Some(undo(
            "largefiles",
            args.first().and_then(Value::as_str).unwrap_or(""),
        )),
        "LargeFilesService.History" => {
            let s = service().lock().ok()?;
            Some(json!(
                s.history.get("largefiles").cloned().unwrap_or_default()
            ))
        }
        "LargeFilesService.ClearHistory" => clear_history("largefiles"),
        "DuplicatesService.Scan" => {
            let roots = strings(&args, 0);
            let min = args
                .get(1)
                .and_then(Value::as_i64)
                .unwrap_or(100)
                .max(0)
                .saturating_mul(1024);
            Some(json!(start_duplicates(roots, min)))
        }
        "DuplicatesService.ScanCustom" => {
            let scan_id = args.first().and_then(Value::as_str).unwrap_or("");
            let min = args
                .get(2)
                .and_then(Value::as_i64)
                .unwrap_or(100)
                .max(0)
                .saturating_mul(1024);
            let matched = {
                let s = service().lock().ok()?;
                s.custom
                    .get(scan_id)
                    .map(|scan| (scan.roots.clone(), scan.files.clone()))
            };
            Some(json!(match matched {
                Some((roots, files)) => start_duplicate_files(roots, min, Some(files)),
                None => String::new(),
            }))
        }
        "DuplicatesService.GetGroups" => {
            let id = args.first().and_then(Value::as_str).unwrap_or("");
            let offset = args.get(1).and_then(Value::as_i64).unwrap_or(0).max(0) as usize;
            let limit = args
                .get(2)
                .and_then(Value::as_i64)
                .unwrap_or(100)
                .clamp(1, 500) as usize;
            let s = service().lock().ok()?;
            Some(
                s.duplicates
                    .get(id)
                    .map(|scan| dup_json(id, scan, offset, limit))
                    .unwrap_or_else(|| json!({"taskId": id, "groups": [], "total": 0})),
            )
        }
        "DuplicatesService.Cancel" => {
            let mut s = service().lock().ok()?;
            Some(json!(if let Some((_, token)) = s.dup_cancel.take() {
                token.cancel();
                true
            } else {
                false
            }))
        }
        "DuplicatesService.Delete" => Some(delete_files(
            "duplicates",
            args.first().and_then(Value::as_str).unwrap_or(""),
            &strings(&args, 1),
            true,
        )),
        "DuplicatesService.Undo" => Some(undo(
            "duplicates",
            args.first().and_then(Value::as_str).unwrap_or(""),
        )),
        "DuplicatesService.History" => {
            let s = service().lock().ok()?;
            Some(json!(
                s.history.get("duplicates").cloned().unwrap_or_default()
            ))
        }
        "DuplicatesService.ClearHistory" => clear_history("duplicates"),
        "InstallerService.DefaultRoots" => Some(json!([
            home().join("Downloads").to_string_lossy(),
            home().join("Desktop").to_string_lossy()
        ])),
        "InstallerService.Scan" => Some(scan_installers(&strings(&args, 0))),
        "InstallerService.Delete" => Some(delete_files(
            "installer",
            args.first().and_then(Value::as_str).unwrap_or(""),
            &strings(&args, 1),
            false,
        )),
        "InstallerService.Undo" => Some(undo(
            "installer",
            args.first().and_then(Value::as_str).unwrap_or(""),
        )),
        "InstallerService.History" => {
            let s = service().lock().ok()?;
            Some(json!(
                s.history.get("installer").cloned().unwrap_or_default()
            ))
        }
        "InstallerService.ClearHistory" => clear_history("installer"),
        "InstallerService.Reveal" => Some(json!(
            crate::disk::dispatch("DiskAnalysisService.Reveal", args).unwrap_or(Value::Null)
        )),
        "CustomCleanupService.LoadPreferences" => {
            let s = service().lock().ok()?;
            Some(s.prefs.clone())
        }
        "CustomCleanupService.SavePreferences" => {
            let prefs = args.first().cloned().unwrap_or(Value::Null);
            if let Ok(mut s) = service().lock() {
                s.prefs = prefs.clone();
                let _ = std::fs::create_dir_all(&s.data_dir);
                let _ = std::fs::write(
                    s.data_dir.join("custom.json"),
                    serde_json::to_vec_pretty(&prefs).unwrap_or_default(),
                );
            }
            Some(Value::Null)
        }
        "CustomCleanupService.PrepareScan" => {
            Some(prepare_custom(args.first().unwrap_or(&Value::Null)))
        }
        "CustomCleanupService.Reveal" => Some(json!(
            crate::disk::dispatch("DiskAnalysisService.Reveal", args).unwrap_or(Value::Null)
        )),
        _ => None,
    }
}

fn clear_history(source: &str) -> Option<Value> {
    if let Ok(mut s) = service().lock() {
        s.history.insert(source.to_string(), Vec::new());
        let _ = std::fs::write(s.data_dir.join(format!("{source}.json")), b"[]");
    }
    Some(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    static LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn large_scan_and_filter_use_real_files() {
        let _g = LOCK.lock().unwrap();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cp-large-test");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.bin"), vec![1u8; 4096]).unwrap();
        std::fs::write(root.join("b.bin"), vec![2u8; 128]).unwrap();
        let sparse = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(root.join("a.bin"))
            .unwrap();
        sparse.set_len(60 << 20).unwrap();
        let id = start_large(
            vec![root.to_string_lossy().into_owned()],
            LARGE_CANDIDATE_FLOOR_BYTES,
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let value = loop {
            let s = service().lock().unwrap();
            if let Some(scan) = s.large.get(&id) {
                break large_json(&id, scan, LARGE_CANDIDATE_FLOOR_BYTES);
            }
            assert!(std::time::Instant::now() < deadline);
            drop(s);
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(value["totalCount"], 1);
        assert_eq!(value["entries"][0]["name"], "a.bin");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn custom_scan_is_authoritative_and_collects_empty_dirs() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cp-custom-test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("empty")).unwrap();
        std::fs::create_dir_all(root.join("nested")).unwrap();
        std::fs::write(root.join("nested/match.log"), vec![1u8; 4096]).unwrap();
        let sparse = std::fs::OpenOptions::new()
            .write(true)
            .open(root.join("nested/match.log"))
            .unwrap();
        sparse.set_len(60 << 20).unwrap();
        std::fs::write(root.join("nested/other.txt"), vec![2u8; 4096]).unwrap();
        let prefs = json!({"rules": [{"name": "logs", "roots": [root.to_string_lossy()],
            "namePatterns": ["*.log"], "minimumMB": 0, "maximumMB": -1, "modifiedMode": "any",
            "modifiedDays": 0, "recursive": true, "sameFilesystem": true, "removeEmptyDirectories": true}]});
        let prepared = prepare_custom(&prefs);
        assert_eq!(prepared["fileCount"], 1);
        assert_eq!(prepared["emptyDirCount"], 1);
        let matched = service()
            .lock()
            .unwrap()
            .custom
            .get(prepared["scanId"].as_str().unwrap())
            .unwrap()
            .files
            .clone();
        let id = start_large_files(
            prepared["roots"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
            LARGE_CANDIDATE_FLOOR_BYTES,
            Some(matched),
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let value = {
                let s = service().lock().unwrap();
                s.large
                    .get(&id)
                    .map(|scan| large_json(&id, scan, LARGE_CANDIDATE_FLOOR_BYTES))
            };
            if let Some(value) = value {
                assert_eq!(value["totalCount"], 1);
                assert_eq!(value["entries"][0]["name"], "match.log");
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn duplicate_delete_keeps_one_file_and_undo_restores_it() {
        let _g = LOCK.lock().unwrap();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/cp-duplicates-delete-test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let a = root.join("a.bin");
        let b = root.join("b.bin");
        std::fs::write(&a, b"same-content").unwrap();
        std::fs::write(&b, b"same-content").unwrap();
        let emit: EmitFn = Arc::new(|_, _| {});
        let (files, skipped, _) = collect_files(
            &[root.to_string_lossy().into_owned()],
            &CancelToken::new(),
            None,
            "",
            "",
        );
        let scan = build_duplicates(
            files,
            1,
            skipped,
            &CancelToken::new(),
            &[root.to_string_lossy().into_owned()],
            &emit,
            "test",
            &root,
        );
        let id = task_id("duplicates-test");
        service()
            .lock()
            .unwrap()
            .duplicates
            .insert(id.clone(), scan);
        let paths = vec![a.to_string_lossy().into_owned()];
        let result = delete_files("duplicates", &id, &paths, true);
        assert_eq!(result["deletedCount"], 1);
        assert!(a.exists() != b.exists());
        assert!(
            undo("duplicates", result["taskId"].as_str().unwrap())
                .as_bool()
                .unwrap()
        );
        assert!(a.exists() && b.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn duplicate_delete_rejects_every_member_of_a_group() {
        let root =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cp-duplicates-keep-test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let a = root.join("a.bin");
        let b = root.join("b.bin");
        std::fs::write(&a, b"same-content").unwrap();
        std::fs::write(&b, b"same-content").unwrap();
        let emit: EmitFn = Arc::new(|_, _| {});
        let (files, skipped, _) = collect_files(
            &[root.to_string_lossy().into_owned()],
            &CancelToken::new(),
            None,
            "",
            "",
        );
        let scan = build_duplicates(
            files,
            1,
            skipped,
            &CancelToken::new(),
            &[root.to_string_lossy().into_owned()],
            &emit,
            "test",
            &root,
        );
        let id = task_id("duplicates-keep-test");
        service()
            .lock()
            .unwrap()
            .duplicates
            .insert(id.clone(), scan);
        let result = delete_files(
            "duplicates",
            &id,
            &[
                a.to_string_lossy().into_owned(),
                b.to_string_lossy().into_owned(),
            ],
            true,
        );
        assert_eq!(result["deletedCount"], 0);
        assert_eq!(result["failedCount"], 1);
        assert!(a.exists() && b.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn duplicates_hash_real_content() {
        let root =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cp-duplicates-test");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.bin"), b"same-content").unwrap();
        std::fs::write(root.join("b.bin"), b"same-content").unwrap();
        std::fs::write(root.join("c.bin"), b"different!").unwrap();
        let (files, skipped, _) = collect_files(
            &[root.to_string_lossy().into_owned()],
            &CancelToken::new(),
            None,
            "",
            "",
        );
        let emit: EmitFn = Arc::new(|_, _| {});
        let scan = build_duplicates(
            files,
            1,
            skipped,
            &CancelToken::new(),
            &[root.to_string_lossy().into_owned()],
            &emit,
            "test",
            &root,
        );
        assert_eq!(scan.groups.len(), 1);
        assert_eq!(scan.groups[0].members.len(), 2);
        assert_eq!(scan.groups[0].sha256.len(), 64);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn large_scan_honors_candidate_floor() {
        let entries = vec![
            FileInfo {
                path: "/tmp/small".into(),
                name: "small".into(),
                parent: "/tmp".into(),
                size: 10 << 20,
                modified_ms: 0,
                modified: String::new(),
            },
            FileInfo {
                path: "/tmp/big".into(),
                name: "big".into(),
                parent: "/tmp".into(),
                size: 60 << 20,
                modified_ms: 0,
                modified: String::new(),
            },
        ];
        let scan = LargeScan {
            roots: vec!["/tmp".into()],
            min_bytes: 1 << 20,
            entries,
            skipped: 0,
            truncated: false,
        };
        let value = large_json("t", &scan, 1 << 20);
        assert_eq!(value["minBytes"], LARGE_CANDIDATE_FLOOR_BYTES);
        assert_eq!(value["totalCount"], 1);
        assert_eq!(value["entries"][0]["name"], "big");
    }

    #[test]
    fn large_scan_caps_results_and_marks_truncated() {
        let entries = (0..(LARGE_RESULT_LIMIT + 1))
            .map(|i| FileInfo {
                path: format!("/tmp/f{i}"),
                name: format!("f{i}"),
                parent: "/tmp".into(),
                size: 60 << 20,
                modified_ms: 0,
                modified: String::new(),
            })
            .collect();
        let scan = LargeScan {
            roots: vec!["/tmp".into()],
            min_bytes: LARGE_CANDIDATE_FLOOR_BYTES,
            entries,
            skipped: 0,
            truncated: false,
        };
        let value = large_json("t", &scan, LARGE_CANDIDATE_FLOOR_BYTES);
        assert_eq!(value["totalCount"], LARGE_RESULT_LIMIT + 1);
        assert_eq!(value["returnedCount"], LARGE_RESULT_LIMIT);
        assert_eq!(value["truncated"], true);
    }

    #[test]
    fn collection_truncation_is_reported_even_with_few_entries() {
        let scan = LargeScan {
            roots: vec!["/tmp".into()],
            min_bytes: LARGE_CANDIDATE_FLOOR_BYTES,
            entries: Vec::new(),
            skipped: 0,
            truncated: true,
        };
        let value = large_json("t", &scan, LARGE_CANDIDATE_FLOOR_BYTES);
        assert_eq!(value["truncated"], true);
        assert_eq!(value["scanTruncated"], true);
    }

    #[test]
    fn quick_mode_comes_from_third_scan_argument() {
        assert!(large_quick_mode(&[
            json!(["/tmp"]),
            json!(100),
            json!("quick"),
        ]));
        assert!(!large_quick_mode(&[json!(["/tmp"]), json!(100)]));
        assert!(!large_quick_mode(&[
            json!(["/tmp"]),
            json!(100),
            json!("full"),
        ]));
    }

    #[test]
    fn spotlight_reports_unavailable_outside_macos() {
        if cfg!(target_os = "macos") {
            return;
        }
        let err = spotlight_file_infos(&["/tmp".into()], 0).unwrap_err();
        assert_eq!(err, "快速路径不可用");
    }

    #[test]
    fn sample_hash_ignores_tail_changes() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cp-sample-test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut a = vec![1u8; 32 * 1024];
        let mut b = a.clone();
        b[20 * 1024] ^= 0xff;
        std::fs::write(root.join("a.bin"), &a).unwrap();
        std::fs::write(root.join("b.bin"), &b).unwrap();
        let sa = sample_hash(&root.join("a.bin")).unwrap();
        let sb = sample_hash(&root.join("b.bin")).unwrap();
        assert_eq!(sa, sb);
        let fa = hash_file(&root.join("a.bin")).unwrap();
        let fb = hash_file(&root.join("b.bin")).unwrap();
        assert_ne!(fa, fb);
        a.clear();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn hash_cache_round_trips_and_respects_mtime() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cp-hashcache-test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut cache = HashCache::load(&root);
        cache.put("/tmp/x", 10, 1000, "abc".into());
        assert_eq!(cache.get("/tmp/x", 10, 1000).as_deref(), Some("abc"));
        assert_eq!(cache.get("/tmp/x", 10, 1001), None);
        cache.save();
        let reloaded = HashCache::load(&root);
        assert_eq!(reloaded.get("/tmp/x", 10, 1000).as_deref(), Some("abc"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn installer_extension_matrix() {
        if cfg!(windows) {
            assert_eq!(installer_ext("setup.msi"), Some("msi"));
            assert_eq!(installer_ext("bad.dmg"), None);
        } else {
            for name in ["a.dmg", "a.pkg", "a.mpkg", "a.iso", "a.xip"] {
                assert!(installer_ext(name).is_some(), "{name}");
            }
            assert_eq!(installer_ext("MyInstaller.zip"), Some("zip"));
            assert_eq!(installer_ext("backup.zip"), None);
            assert_eq!(installer_ext("setup.msi"), None);
            assert_eq!(installer_ext("notes.txt"), None);
        }
    }

    #[test]
    fn installer_file_checks_size_and_name() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cp-installer-test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let pkg = root.join("x.pkg");
        std::fs::write(&pkg, b"x").unwrap();
        if !cfg!(windows) {
            assert!(installer_file(&pkg, "x.pkg", 0));
            let plain = root.join("backup.zip");
            std::fs::write(&plain, b"x").unwrap();
            assert!(!installer_file(&plain, "backup.zip", 0));
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}

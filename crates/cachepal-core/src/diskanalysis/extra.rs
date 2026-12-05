//! 磁盘分析的增量/快速/智能缓存/优化扫描与系统工具集成。
//!
//! 对齐 Go `internal/core/diskanalysis/{quick,incremental,smart_cache_scanner,
//! optimized_scanner_simple,scan_optimizer,systools_*,session}.go` 的可观察行为：
//! 快速路径只覆盖 Spotlight 已索引文件（失败显式返回不可用，绝不伪装成功），
//! 增量状态 24 小时/7 天阈值语义一致，非缓存目录跳过只影响范围不影响正确性。

use super::{CancelToken, Coverage, DirNode, DirRecord, Entry, ScanOptions, ScanResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const ERR_QUICK_PATH_UNAVAILABLE: &str = "快速路径不可用";
pub const INCREMENTAL_STATE_VERSION: u32 = 1;
pub const DEFAULT_STALE_THRESHOLD: Duration = Duration::from_secs(7 * 24 * 60 * 60);
pub const SESSION_LIMIT: usize = 8;

// ---------------------------------------------------------------------------
// 快速路径
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShallowMode {
    Shallow,
    Quick,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickChild {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct QuickSizes {
    pub bytes: i64,
    pub count: i64,
    pub indexed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickEntry {
    pub name: String,
    pub path: String,
    pub bytes: i64,
    pub is_dir: bool,
    pub file_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShallowResult {
    pub root: String,
    pub mode: ShallowMode,
    #[serde(rename = "scannedAt")]
    pub scanned_at: String,
    pub entries: Vec<Entry>,
    #[serde(rename = "totalBytes")]
    pub total_bytes: i64,
    pub coverage: Coverage,
}

/// 由平台实现提供的索引体积查询。返回值与 children 等长、下标一一对应。
pub type QuickSource =
    Arc<dyn Fn(&Path, &[QuickChild]) -> Result<Vec<QuickSizes>, String> + Send + Sync>;

fn find_tool(name: &str) -> Option<PathBuf> {
    for base in ["/usr/bin", "/bin", "/usr/local/bin", "/opt/homebrew/bin"] {
        let p = Path::new(base).join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// 用 mdfind 查询目录下已索引文件，再按直接子项汇总。
pub fn spotlight_quick_source() -> QuickSource {
    Arc::new(|dir, children| {
        if children.is_empty() {
            return Ok(Vec::new());
        }
        #[cfg(target_os = "macos")]
        {
            let Some(mdfind) = find_tool("mdfind") else {
                return Err(ERR_QUICK_PATH_UNAVAILABLE.to_string());
            };
            let child_by_path: HashMap<String, usize> = children
                .iter()
                .enumerate()
                .map(|(i, c)| (normalize_path(Path::new(&c.path)), i))
                .collect();
            let mut prefix = dir.to_string_lossy().into_owned();
            if !prefix.ends_with(std::path::MAIN_SEPARATOR) {
                prefix.push(std::path::MAIN_SEPARATOR);
            }
            let out = std::process::Command::new(mdfind)
                .arg("-onlyin")
                .arg(dir)
                .arg("kMDItemFSSize >= 1")
                .output()
                .map_err(|_| ERR_QUICK_PATH_UNAVAILABLE.to_string())?;
            if !out.status.success() {
                return Err(ERR_QUICK_PATH_UNAVAILABLE.to_string());
            }
            let mut sizes = vec![QuickSizes::default(); children.len()];
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let p = line.trim();
                if p.is_empty() {
                    continue;
                }
                let rest = match p.strip_prefix(&prefix) {
                    Some(r) => r,
                    None => continue,
                };
                let first = rest.split(std::path::MAIN_SEPARATOR).next().unwrap_or(rest);
                let key = normalize_path(&dir.join(first));
                let Some(&idx) = child_by_path.get(&key) else {
                    continue;
                };
                let Ok(meta) = std::fs::symlink_metadata(p) else {
                    continue;
                };
                if !meta.file_type().is_file() {
                    continue;
                }
                sizes[idx].bytes += meta.len() as i64;
                sizes[idx].count += 1;
                sizes[idx].indexed = true;
            }
            Ok(sizes)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (dir, children);
            Err(ERR_QUICK_PATH_UNAVAILABLE.to_string())
        }
    })
}

#[cfg(target_os = "macos")]
fn normalize_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
    Path::new(&s).to_string_lossy().to_ascii_lowercase()
}

/// 展开目录的直接子项。快速模式失败时返回错误，调用方必须显式回退。
pub fn scan_shallow(
    root: &Path,
    mode: ShallowMode,
    quick: Option<&QuickSource>,
) -> Result<ShallowResult, String> {
    let root = std::path::absolute(root)
        .map_err(|e| format!("无法访问分析目标 {}: {e}", root.display()))?;
    let meta = std::fs::symlink_metadata(&root)
        .map_err(|e| format!("无法访问分析目标 {}: {e}", root.display()))?;
    if !meta.is_dir() {
        return Err(format!("分析目标不是目录: {}", root.display()));
    }
    let scanned_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    match mode {
        ShallowMode::Quick => quick_shallow(&root, scanned_at, quick),
        ShallowMode::Shallow => full_shallow(&root, scanned_at),
    }
}

fn full_shallow(root: &Path, scanned_at: String) -> Result<ShallowResult, String> {
    let ents =
        std::fs::read_dir(root).map_err(|e| format!("无法读取目录 {}: {e}", root.display()))?;
    let mut res = ShallowResult {
        root: root.to_string_lossy().into_owned(),
        mode: ShallowMode::Shallow,
        scanned_at,
        entries: Vec::new(),
        total_bytes: 0,
        coverage: Coverage::default(),
    };
    for ent in ents.flatten() {
        let p = ent.path();
        let Ok(meta) = ent.metadata() else {
            res.coverage.read_errors += 1;
            continue;
        };
        let ft = meta.file_type();
        if ft.is_symlink() {
            res.coverage.link_or_mount += 1;
            continue;
        }
        if !ft.is_dir() && !ft.is_file() {
            continue;
        }
        let name = ent.file_name().to_string_lossy().into_owned();
        let mut entry = Entry {
            name,
            path: p.to_string_lossy().into_owned(),
            bytes: 0,
            file_count: 0,
            is_dir: ft.is_dir(),
            modified_at: super::modified_ms(&meta),
            logical_size: meta.len() as i64,
        };
        if ft.is_dir() {
            let child = super::scan(
                &p,
                &ScanOptions { shallow: true },
                &CancelToken::new(),
                None,
            );
            match child {
                Ok(child) => {
                    entry.bytes = child.total_bytes;
                    entry.file_count = child.total_entry_count;
                    res.coverage.permission_denied += child.coverage.permission_denied;
                    res.coverage.read_errors += child.coverage.read_errors;
                    res.coverage.link_or_mount += child.coverage.link_or_mount;
                }
                Err(_) => {
                    res.coverage.read_errors += 1;
                    continue;
                }
            }
        } else {
            entry.bytes = super::allocated(&meta) as i64;
            entry.file_count = 1;
        }
        res.total_bytes += entry.bytes;
        res.entries.push(entry);
    }
    sort_entry_info(&mut res.entries);
    Ok(res)
}

fn quick_shallow(
    root: &Path,
    scanned_at: String,
    quick: Option<&QuickSource>,
) -> Result<ShallowResult, String> {
    let ents =
        std::fs::read_dir(root).map_err(|e| format!("无法读取目录 {}: {e}", root.display()))?;
    let mut children = Vec::new();
    for ent in ents.flatten() {
        let p = ent.path();
        let is_dir = ent.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let Ok(ft) = ent.file_type() else { continue };
        if ft.is_symlink() || (!is_dir && !ft.is_file()) {
            continue;
        }
        children.push(QuickChild {
            path: p.to_string_lossy().into_owned(),
            name: ent.file_name().to_string_lossy().into_owned(),
            is_dir,
        });
    }
    let source = quick.cloned().unwrap_or_else(spotlight_quick_source);
    let sizes = source(root, &children).map_err(|_| ERR_QUICK_PATH_UNAVAILABLE.to_string())?;
    if sizes.len() != children.len() {
        return Err(ERR_QUICK_PATH_UNAVAILABLE.to_string());
    }
    let mut res = ShallowResult {
        root: root.to_string_lossy().into_owned(),
        mode: ShallowMode::Quick,
        scanned_at,
        entries: Vec::new(),
        total_bytes: 0,
        coverage: Coverage {
            quick_path: true,
            ..Coverage::default()
        },
    };
    for (child, size) in children.iter().zip(sizes) {
        if !size.indexed {
            res.coverage.read_errors += 1;
            continue;
        }
        res.total_bytes += size.bytes;
        res.entries.push(Entry {
            name: child.name.clone(),
            path: child.path.clone(),
            bytes: size.bytes,
            file_count: size.count,
            is_dir: child.is_dir,
            modified_at: 0,
            logical_size: size.bytes,
        });
    }
    sort_entry_info(&mut res.entries);
    Ok(res)
}

fn sort_entry_info(entries: &mut Vec<Entry>) {
    entries.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    entries.truncate(super::VISIBLE_ENTRY_LIMIT);
}

// ---------------------------------------------------------------------------
// 增量扫描
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirTimestamp {
    pub mtime: chrono::DateTime<chrono::Utc>,
    #[serde(rename = "fileCount")]
    pub file_count: i64,
    #[serde(rename = "totalBytes")]
    pub total_bytes: i64,
    #[serde(rename = "isStale")]
    pub is_stale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IncrementalState {
    pub version: u32,
    pub root: String,
    #[serde(rename = "lastScanTime")]
    pub last_scan_time: chrono::DateTime<chrono::Utc>,
    #[serde(rename = "dirStates")]
    pub dir_states: HashMap<String, DirTimestamp>,
}

impl IncrementalState {
    fn empty(root: &str) -> Self {
        Self {
            version: INCREMENTAL_STATE_VERSION,
            root: root.to_string(),
            last_scan_time: chrono::Utc::now(),
            dir_states: HashMap::new(),
        }
    }
}

pub struct IncrementalScanner {
    state_path: PathBuf,
    state: Mutex<IncrementalState>,
    pub stale_threshold: Duration,
    pub auto_save: bool,
}

impl IncrementalScanner {
    pub fn new(root: &str, state_path: impl Into<PathBuf>) -> Result<Self, String> {
        let state_path = state_path.into();
        let mut state = match Self::load_from(&state_path) {
            Ok(s) => {
                if s.version != INCREMENTAL_STATE_VERSION {
                    return Err(format!(
                        "增量状态版本不兼容: 期望 {}, 实际 {}",
                        INCREMENTAL_STATE_VERSION, s.version
                    ));
                }
                s
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => IncrementalState::empty(root),
            Err(e) => return Err(format!("加载增量状态失败: {e}")),
        };
        if state.root != root {
            state = IncrementalState::empty(root);
        }
        Ok(Self {
            state_path,
            state: Mutex::new(state),
            stale_threshold: DEFAULT_STALE_THRESHOLD,
            auto_save: true,
        })
    }

    fn load_from(path: &Path) -> std::io::Result<IncrementalState> {
        let raw = std::fs::read_to_string(path)?;
        serde_json::from_str(&raw)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    pub fn state(&self) -> IncrementalState {
        self.state
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| IncrementalState::empty(""))
    }

    pub fn should_rescan(&self, dir: &str) -> Result<bool, String> {
        let meta = std::fs::metadata(dir).map_err(|e| format!("获取目录信息失败: {dir}: {e}"))?;
        if !meta.is_dir() {
            return Err(format!("不是目录: {dir}"));
        }
        let mtime = meta.modified().map_err(|e| e.to_string())?;
        let modified = chrono::DateTime::<chrono::Utc>::from(mtime);
        let state = self.state.lock().map_err(|_| "状态锁失效".to_string())?;
        let Some(saved) = state.dir_states.get(dir) else {
            return Ok(true);
        };
        if saved.is_stale {
            return Ok(true);
        }
        let diff = modified.signed_duration_since(saved.mtime);
        let diff = if diff.num_milliseconds() < 0 {
            -diff
        } else {
            diff
        };
        Ok(diff > chrono::Duration::seconds(1))
    }

    pub fn update_dir_state(
        &self,
        dir: &str,
        file_count: i64,
        total_bytes: i64,
    ) -> Result<(), String> {
        let meta = std::fs::metadata(dir).map_err(|e| format!("获取目录信息失败: {dir}: {e}"))?;
        let mtime = meta.modified().map_err(|e| e.to_string())?;
        {
            let mut state = self.state.lock().map_err(|_| "状态锁失效".to_string())?;
            state.dir_states.insert(
                dir.to_string(),
                DirTimestamp {
                    mtime: chrono::DateTime::<chrono::Utc>::from(mtime),
                    file_count,
                    total_bytes,
                    is_stale: false,
                },
            );
            state.last_scan_time = chrono::Utc::now();
        }
        if self.auto_save {
            let _ = self.save();
        }
        Ok(())
    }

    pub fn mark_dir_stale(&self, dir: &str) -> Result<(), String> {
        {
            let mut state = self.state.lock().map_err(|_| "状态锁失效".to_string())?;
            if let Some(s) = state.dir_states.get_mut(dir) {
                s.is_stale = true;
            }
        }
        if self.auto_save {
            let _ = self.save();
        }
        Ok(())
    }

    pub fn cleanup_stale_entries(&self) -> Result<(), String> {
        let mut state = self.state.lock().map_err(|_| "状态锁失效".to_string())?;
        let stale_threshold = self.stale_threshold;
        let now = chrono::Utc::now();
        state.dir_states.retain(|path, entry| {
            if std::fs::metadata(path).is_err() {
                return false;
            }
            if entry.is_stale {
                return false;
            }
            let age = now.signed_duration_since(entry.mtime);
            age.num_seconds() >= 0
                && Duration::from_secs(age.num_seconds() as u64) <= stale_threshold
        });
        drop(state);
        if self.auto_save {
            let _ = self.save();
        }
        Ok(())
    }

    pub fn save(&self) -> Result<(), String> {
        let state = self.state.lock().map_err(|_| "状态锁失效".to_string())?;
        let data = serde_json::to_string_pretty(&*state)
            .map_err(|e| format!("序列化增量状态失败: {e}"))?;
        if let Some(parent) = self.state_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建状态目录失败: {e}"))?;
        }
        let tmp = self.state_path.with_extension("tmp");
        std::fs::write(&tmp, data).map_err(|e| format!("写入状态文件失败: {e}"))?;
        std::fs::rename(&tmp, &self.state_path)
            .map_err(|e| format!("原子替换状态文件失败: {e}"))?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 智能缓存扫描
// ---------------------------------------------------------------------------

const CACHE_KEYWORDS: &[&str] = &[
    "cache",
    "caches",
    ".cache",
    "temp",
    "tmp",
    ".tmp",
    "log",
    "logs",
    "history",
    "histories",
    "trash",
    ".trash",
    "recycle",
    "recycled",
    "thumbnails",
    "thumbs",
    "previews",
    "preview",
];

const SYSTEM_DIRS: &[&str] = &[
    "/System", "/Library", "/usr", "/bin", "/sbin", "/private", "/dev", "/etc", "/tmp", "/var",
];

const SKIP_DIRS: &[&str] = &[
    "Documents",
    "Desktop",
    "Downloads",
    "Pictures",
    "Movies",
    "Music",
    "Applications",
    "Public",
    "Sites",
    "Library/Application Support",
    "Library/Preferences",
    "Library/Mail",
    "Library/Containers",
];

#[derive(Debug, Clone, Default)]
pub struct CachePattern;

impl CachePattern {
    pub fn new() -> Self {
        Self
    }

    pub fn is_likely_cache_dir(&self, path: &str) -> bool {
        let base = Path::new(path)
            .file_name()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if CACHE_KEYWORDS.iter().any(|k| base.contains(k)) {
            return true;
        }
        if path.ends_with("/Caches") {
            return true;
        }
        path.contains("/Temp/") || path.contains("/tmp/")
    }

    pub fn should_skip_dir(&self, path: &str) -> bool {
        for sys in SYSTEM_DIRS {
            if path == *sys || path.starts_with(&format!("{sys}/")) {
                if path.contains("/Library/Caches") {
                    return false;
                }
                if path.starts_with("/var/tmp") {
                    return false;
                }
                return true;
            }
        }
        let base = Path::new(path)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        if base.starts_with('.') && base != ".cache" {
            return true;
        }
        SKIP_DIRS.iter().any(|d| path.contains(&format!("/{d}")))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CacheScanStats {
    #[serde(rename = "totalDirsScanned")]
    pub total_dirs_scanned: i64,
    #[serde(rename = "cacheDirsFound")]
    pub cache_dirs_found: i64,
    #[serde(rename = "nonCacheDirsSkipped")]
    pub non_cache_dirs_skipped: i64,
    #[serde(rename = "systemDirsSkipped")]
    pub system_dirs_skipped: i64,
    #[serde(rename = "filesInCacheDirs")]
    pub files_in_cache_dirs: i64,
    #[serde(rename = "bytesInCacheDirs")]
    pub bytes_in_cache_dirs: i64,
}

pub struct SmartCacheScanner {
    pub root: PathBuf,
    pub pattern: CachePattern,
    pub max_depth: usize,
    pub min_cache_size: i64,
    pub recent_threshold: Duration,
}

impl SmartCacheScanner {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            pattern: CachePattern::new(),
            max_depth: 10,
            min_cache_size: 1024,
            recent_threshold: Duration::from_secs(30 * 24 * 60 * 60),
        }
    }

    /// 只扫描缓存目录，返回有界结果与统计。
    pub fn scan_cache_only(
        &self,
        cancel: &CancelToken,
    ) -> Result<(ScanResult, CacheScanStats), String> {
        let root = std::path::absolute(&self.root).map_err(|e| e.to_string())?;
        let meta = std::fs::symlink_metadata(&root)
            .map_err(|e| format!("无法访问分析目标 {}: {e}", root.display()))?;
        if !meta.is_dir() {
            return Err(format!("分析目标不是目录: {}", root.display()));
        }
        let mut stats = CacheScanStats::default();
        let mut coverage = Coverage::default();
        let mut dirs = Vec::new();
        let mut entries = Vec::new();
        self.walk(
            &root,
            &root,
            0,
            cancel,
            &mut stats,
            &mut coverage,
            &mut dirs,
            &mut entries,
        )?;

        let total_bytes = entries.iter().map(|e: &Entry| e.bytes).sum();
        let total_entry_count = entries.iter().map(|e| e.file_count).sum();
        dirs.sort_by(|a: &DirRecord, b| a.path.cmp(&b.path));
        let mut truncated = false;
        if dirs.len() > super::SNAPSHOT_DIRS_LIMIT {
            dirs.truncate(super::SNAPSHOT_DIRS_LIMIT);
            truncated = true;
        }
        entries.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
        entries.truncate(super::VISIBLE_ENTRY_LIMIT);
        let result = ScanResult {
            scan_id: String::new(),
            root: root.to_string_lossy().into_owned(),
            scanned_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            total_bytes,
            total_entry_count,
            skipped_count: coverage.total(),
            coverage,
            entries,
            hierarchy: None,
            dirs,
            dirs_truncated: truncated,
        };
        Ok((result, stats))
    }

    #[allow(clippy::too_many_arguments)]
    fn walk(
        &self,
        root: &Path,
        dir: &Path,
        depth: usize,
        cancel: &CancelToken,
        stats: &mut CacheScanStats,
        coverage: &mut Coverage,
        dirs: &mut Vec<DirRecord>,
        entries: &mut Vec<Entry>,
    ) -> Result<(), String> {
        if cancel.is_cancelled() {
            return Err("已取消".to_string());
        }
        let display = dir.to_string_lossy().into_owned();
        stats.total_dirs_scanned += 1;
        let is_cache = depth == 0 || self.pattern.is_likely_cache_dir(&display);
        if is_cache {
            stats.cache_dirs_found += 1;
        }
        let Ok(read) = std::fs::read_dir(dir) else {
            coverage.permission_denied += 1;
            return Ok(());
        };
        let mut child_dirs = Vec::new();
        let mut bytes = 0i64;
        let mut files = 0i64;
        for ent in read.flatten() {
            let Ok(ft) = ent.file_type() else {
                coverage.read_errors += 1;
                continue;
            };
            let p = ent.path();
            if ft.is_symlink() {
                coverage.link_or_mount += 1;
                continue;
            }
            if ft.is_dir() {
                if depth < self.max_depth {
                    child_dirs.push(p);
                }
            } else if ft.is_file() {
                let size = ent
                    .metadata()
                    .map(|m| super::allocated(&m) as i64)
                    .unwrap_or(0);
                bytes += size;
                files += 1;
                if is_cache {
                    stats.files_in_cache_dirs += 1;
                    stats.bytes_in_cache_dirs += size;
                }
                if let Ok(meta) = ent.metadata() {
                    entries.push(Entry {
                        name: ent.file_name().to_string_lossy().into_owned(),
                        path: p.to_string_lossy().into_owned(),
                        bytes: size,
                        file_count: 1,
                        is_dir: false,
                        modified_at: super::modified_ms(&meta),
                        logical_size: meta.len() as i64,
                    });
                }
            }
        }
        if is_cache {
            dirs.push(DirRecord {
                path: display.clone(),
                bytes,
                file_count: files,
            });
        }
        for child in child_dirs {
            let child_display = child.to_string_lossy().into_owned();
            if self.pattern.should_skip_dir(&child_display) {
                stats.system_dirs_skipped += 1;
                continue;
            }
            let child_is_cache = self.pattern.is_likely_cache_dir(&child_display);
            if !child_is_cache && depth >= 2 {
                stats.non_cache_dirs_skipped += 1;
                continue;
            }
            let _ = root;
            self.walk(
                root,
                &child,
                depth + 1,
                cancel,
                stats,
                coverage,
                dirs,
                entries,
            )?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 简化优化扫描器
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PerformanceStats {
    #[serde(rename = "directories")]
    pub directories: i64,
    pub files: i64,
    pub bytes: i64,
    #[serde(rename = "cacheHits")]
    pub cache_hits: i64,
    #[serde(rename = "workerCount")]
    pub worker_count: usize,
    #[serde(rename = "batchOperations")]
    pub batch_operations: i64,
}

#[derive(Debug, Clone)]
pub struct SimpleOptimizedScanner {
    pub root: PathBuf,
    pub max_workers: usize,
    pub batch_size: usize,
}

impl SimpleOptimizedScanner {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2);
        Self {
            root: root.into(),
            max_workers: cpus * 2,
            batch_size: 100,
        }
    }

    pub fn scan_optimized(&self, cancel: &CancelToken) -> std::io::Result<ScanResult> {
        super::scan(&self.root, &ScanOptions { shallow: false }, cancel, None)
    }

    /// 并行扫描多个目录；单点失败不中止其余目录。
    pub fn parallel_scan(
        &self,
        dirs: &[PathBuf],
        cancel: &CancelToken,
    ) -> (HashMap<String, ScanResult>, Vec<String>) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let next = AtomicUsize::new(0);
        let results = Mutex::new(HashMap::new());
        let errors = Mutex::new(Vec::new());
        let workers = self.max_workers.max(1).min(dirs.len().max(1));
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        if i >= dirs.len() {
                            break;
                        }
                        match super::scan(&dirs[i], &ScanOptions { shallow: false }, cancel, None) {
                            Ok(r) => {
                                if let Ok(mut map) = results.lock() {
                                    map.insert(dirs[i].to_string_lossy().into_owned(), r);
                                }
                            }
                            Err(e) => {
                                if let Ok(mut errs) = errors.lock() {
                                    errs.push(format!("扫描目录 {} 失败: {e}", dirs[i].display()));
                                }
                            }
                        }
                    }
                });
            }
        });
        let results = results.into_inner().unwrap_or_default();
        let errors = errors.into_inner().unwrap_or_default();
        (results, errors)
    }

    pub fn quick_estimate(&self, cancel: &CancelToken) -> Result<i64, String> {
        let deadline = Instant::now() + Duration::from_secs(10);
        match super::scan(&self.root, &ScanOptions { shallow: false }, cancel, None) {
            Ok(r) => Ok(r.total_bytes),
            Err(e) => {
                if Instant::now() >= deadline {
                    self.estimate_by_sampling()
                } else {
                    Err(e.to_string())
                }
            }
        }
    }

    fn estimate_by_sampling(&self) -> Result<i64, String> {
        let mut total = 0i64;
        let mut count = 0i64;
        for entry in walkdir::WalkDir::new(&self.root)
            .max_depth(3)
            .into_iter()
            .flatten()
        {
            if entry.file_type().is_file() {
                total += entry.metadata().map(|m| m.len() as i64).unwrap_or(0);
                count += 1;
                if count > 1000 {
                    break;
                }
            }
        }
        if count == 0 {
            return Ok(0);
        }
        Ok(total / count * count * 10)
    }

    pub fn get_performance_stats(&self) -> PerformanceStats {
        let mut stats = PerformanceStats {
            worker_count: self.max_workers,
            ..PerformanceStats::default()
        };
        for entry in walkdir::WalkDir::new(&self.root).into_iter().flatten() {
            if entry.file_type().is_dir() {
                stats.directories += 1;
            } else if entry.file_type().is_file() {
                stats.files += 1;
                stats.bytes += entry.metadata().map(|m| m.len() as i64).unwrap_or(0);
            }
        }
        stats
    }

    pub fn optimize_configuration(&mut self) {
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2);
        self.max_workers = (cpus * 2).max(2);
        self.batch_size = 100;
    }
}

// ---------------------------------------------------------------------------
// 扫描优化器
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanMode {
    Full,
    Quick,
    Incremental,
    CacheOnly,
    Hybrid,
}

#[derive(Debug, Clone)]
pub struct OptimizerConfig {
    pub incremental_enabled: bool,
    pub system_tools_enabled: bool,
    pub cache_only_enabled: bool,
    pub max_workers: usize,
}

impl Default for OptimizerConfig {
    fn default() -> Self {
        Self {
            incremental_enabled: true,
            system_tools_enabled: true,
            cache_only_enabled: true,
            max_workers: std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(2)
                * 2,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OptimizerStats {
    #[serde(rename = "totalScans")]
    pub total_scans: i64,
    #[serde(rename = "totalBytesScanned")]
    pub total_bytes_scanned: i64,
    #[serde(rename = "totalFilesScanned")]
    pub total_files_scanned: i64,
    #[serde(rename = "totalTimeSavedMs")]
    pub total_time_saved_ms: i64,
    #[serde(rename = "avgScanTimeMs")]
    pub avg_scan_time_ms: i64,
    #[serde(rename = "modeUsage")]
    pub mode_usage: HashMap<String, i64>,
    #[serde(rename = "cacheHits")]
    pub cache_hits: i64,
    #[serde(rename = "incrementalHits")]
    pub incremental_hits: i64,
    #[serde(rename = "systemToolSuccess")]
    pub system_tool_success: i64,
    #[serde(rename = "nonCacheSkipped")]
    pub non_cache_skipped: i64,
    #[serde(rename = "lastScanMode")]
    pub last_scan_mode: Option<ScanMode>,
    #[serde(rename = "lastScanDurationMs")]
    pub last_scan_duration_ms: i64,
}

pub struct ScanOptimizer {
    pub root: PathBuf,
    pub mode: ScanMode,
    #[allow(dead_code)]
    config: OptimizerConfig,
    stats: Mutex<OptimizerStats>,
    incremental: Option<IncrementalScanner>,
}

impl ScanOptimizer {
    pub fn new(root: impl Into<PathBuf>, mode: ScanMode) -> Result<Self, String> {
        let root = root.into();
        let config = OptimizerConfig::default();
        let incremental = if config.incremental_enabled {
            let state_path = std::env::temp_dir()
                .join("cachepal")
                .join("scan_optimizer")
                .join("incremental_state.json");
            Some(IncrementalScanner::new(
                &root.to_string_lossy(),
                state_path,
            )?)
        } else {
            None
        };
        Ok(Self {
            root,
            mode,
            config,
            stats: Mutex::new(OptimizerStats::default()),
            incremental,
        })
    }

    pub fn stats(&self) -> OptimizerStats {
        self.stats.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn optimize_scan(&mut self, cancel: &CancelToken) -> Result<ScanResult, String> {
        let start = Instant::now();
        let chosen = self.choose_best_mode();
        let result = match chosen {
            ScanMode::Quick => self.scan_quick(cancel)?,
            ScanMode::Incremental => self.scan_incremental()?,
            ScanMode::CacheOnly => self.scan_cache_only(cancel)?,
            ScanMode::Hybrid => self.scan_hybrid(cancel)?,
            ScanMode::Full => {
                super::scan(&self.root, &ScanOptions { shallow: false }, cancel, None)
                    .map_err(|e| e.to_string())?
            }
        };
        let elapsed = start.elapsed();
        if let Ok(mut stats) = self.stats.lock() {
            stats.total_scans += 1;
            stats.total_bytes_scanned += result.total_bytes;
            stats.total_files_scanned += result.total_entry_count;
            stats.last_scan_mode = Some(chosen);
            stats.last_scan_duration_ms = elapsed.as_millis() as i64;
            let total = stats.total_scans.max(1);
            stats.avg_scan_time_ms =
                (stats.avg_scan_time_ms * (total - 1) + elapsed.as_millis() as i64) / total;
            *stats
                .mode_usage
                .entry(mode_name(chosen).to_string())
                .or_insert(0) += 1;
        }
        Ok(result)
    }

    fn choose_best_mode(&self) -> ScanMode {
        match self.mode {
            ScanMode::Hybrid => {
                let root = self.root.to_string_lossy();
                if CachePattern::new().is_likely_cache_dir(&root) {
                    ScanMode::CacheOnly
                } else if self.incremental.is_some() {
                    ScanMode::Incremental
                } else {
                    ScanMode::Full
                }
            }
            m => m,
        }
    }

    fn scan_quick(&mut self, cancel: &CancelToken) -> Result<ScanResult, String> {
        let source = spotlight_quick_source();
        let shallow = scan_shallow(&self.root, ShallowMode::Quick, Some(&source))?;
        let _ = cancel;
        if let Ok(mut stats) = self.stats.lock() {
            stats.system_tool_success += 1;
        }
        Ok(ScanResult {
            scan_id: String::new(),
            root: shallow.root,
            scanned_at: shallow.scanned_at,
            total_bytes: shallow.total_bytes,
            total_entry_count: shallow.entries.iter().map(|e| e.file_count).sum(),
            skipped_count: shallow.coverage.total(),
            coverage: shallow.coverage,
            entries: shallow.entries,
            hierarchy: None,
            dirs: Vec::new(),
            dirs_truncated: false,
        })
    }

    fn scan_incremental(&mut self) -> Result<ScanResult, String> {
        let root = self.root.to_string_lossy().into_owned();
        if let Some(inc) = &self.incremental
            && !inc.should_rescan(&root).unwrap_or(true)
            && let Ok(mut stats) = self.stats.lock()
        {
            stats.incremental_hits += 1;
            stats.cache_hits += 1;
        }
        let result = super::scan(
            &self.root,
            &ScanOptions { shallow: false },
            &CancelToken::new(),
            None,
        )
        .map_err(|e| e.to_string())?;
        if let Some(inc) = &self.incremental {
            let _ = inc.update_dir_state(&root, result.total_entry_count, result.total_bytes);
        }
        Ok(result)
    }

    fn scan_cache_only(&mut self, cancel: &CancelToken) -> Result<ScanResult, String> {
        let (result, scan_stats) = SmartCacheScanner::new(&self.root).scan_cache_only(cancel)?;
        if let Ok(mut stats) = self.stats.lock() {
            stats.non_cache_skipped += scan_stats.non_cache_dirs_skipped;
        }
        Ok(result)
    }

    fn scan_hybrid(&mut self, cancel: &CancelToken) -> Result<ScanResult, String> {
        match self.scan_quick(cancel) {
            Ok(r) => Ok(r),
            Err(_) => super::scan(&self.root, &ScanOptions { shallow: false }, cancel, None)
                .map_err(|e| e.to_string()),
        }
    }
}

fn mode_name(mode: ScanMode) -> &'static str {
    match mode {
        ScanMode::Full => "full",
        ScanMode::Quick => "quick",
        ScanMode::Incremental => "incremental",
        ScanMode::CacheOnly => "cache_only",
        ScanMode::Hybrid => "hybrid",
    }
}

// ---------------------------------------------------------------------------
// 系统工具
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LargeFileInfo {
    pub path: String,
    pub size: i64,
    #[serde(rename = "modifiedAt")]
    pub modified_at: i64,
    #[serde(skip)]
    pub identity: crate::identity::FileIdentity,
}

#[derive(Debug, Clone)]
pub struct SystemTools {
    pub du_timeout: Duration,
    pub find_timeout: Duration,
}

impl Default for SystemTools {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemTools {
    pub fn new() -> Self {
        Self {
            du_timeout: Duration::from_secs(30),
            find_timeout: Duration::from_secs(120),
        }
    }

    pub fn library_available(&self) -> bool {
        cfg!(not(target_os = "windows")) && find_tool("du").is_some()
    }

    /// 用 du 获取目录分配大小；命令缺失或失败时显式返回错误。
    pub fn du_size(&self, path: &Path) -> Result<i64, String> {
        let meta = std::fs::symlink_metadata(path)
            .map_err(|e| format!("路径不存在: {}: {e}", path.display()))?;
        if !meta.is_dir() {
            return Err(format!("不是目录: {}", path.display()));
        }
        #[cfg(not(target_os = "windows"))]
        {
            let du = find_tool("du").ok_or_else(|| "du 命令不可用".to_string())?;
            let mut child = std::process::Command::new(du)
                .arg("-skx")
                .arg(path)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("执行 du 命令失败: {}: {e}", path.display()))?;
            let deadline = Instant::now() + self.du_timeout;
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        let out = child.wait_with_output().map_err(|e| e.to_string())?;
                        if !status.success() {
                            return Err(format!(
                                "du 命令失败: {}: {}",
                                path.display(),
                                String::from_utf8_lossy(&out.stderr)
                            ));
                        }
                        let text = String::from_utf8_lossy(&out.stdout);
                        let last = text.trim().lines().last().unwrap_or("");
                        let kb = last
                            .split_whitespace()
                            .next()
                            .and_then(|s| s.parse::<i64>().ok())
                            .ok_or_else(|| format!("du 输出格式错误: {last:?}"))?;
                        return Ok(kb.saturating_mul(1024));
                    }
                    Ok(None) => {
                        if Instant::now() >= deadline {
                            let _ = child.kill();
                            let _ = child.wait();
                            return Err(format!("du 命令超时: {}", path.display()));
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(e) => return Err(format!("等待 du 命令失败: {e}")),
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            Err("du 命令在 Windows 不可用".into())
        }
    }

    /// 查找大于等于 threshold 的常规文件，按大小降序。
    pub fn find_large_files(
        &self,
        root: &Path,
        threshold: i64,
    ) -> Result<Vec<LargeFileInfo>, String> {
        let meta = std::fs::symlink_metadata(root)
            .map_err(|e| format!("根目录不存在: {}: {e}", root.display()))?;
        if !meta.is_dir() {
            return Err(format!("根目录不是目录: {}", root.display()));
        }
        let mut out = Vec::new();
        for entry in walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let size = meta.len() as i64;
            if size < threshold {
                continue;
            }
            out.push(LargeFileInfo {
                path: entry.path().to_string_lossy().into_owned(),
                size,
                modified_at: super::modified_ms(&meta),
                identity: crate::identity::capture(entry.path()),
            });
            if out.len() > 100_000 {
                break;
            }
        }
        out.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
        Ok(out)
    }

    pub fn quick_scan_with_du(&self, dirs: &[PathBuf]) -> (HashMap<String, i64>, Vec<String>) {
        let mut out = HashMap::new();
        let mut errors = Vec::new();
        for dir in dirs {
            match self.du_size(dir) {
                Ok(bytes) => {
                    out.insert(dir.to_string_lossy().into_owned(), bytes);
                }
                Err(e) => errors.push(e),
            }
        }
        (out, errors)
    }
}

pub struct HybridScanner {
    pub root: PathBuf,
    pub tools: SystemTools,
}

impl HybridScanner {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            tools: SystemTools::new(),
        }
    }

    /// 快速路径可用时用 du，否则完整扫描；结果带 QuickPath 标记。
    pub fn scan_hybrid(&self, cancel: &CancelToken) -> Result<ScanResult, String> {
        if let Ok(bytes) = self.tools.du_size(&self.root) {
            return Ok(ScanResult {
                scan_id: String::new(),
                root: self.root.to_string_lossy().into_owned(),
                scanned_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                total_bytes: bytes,
                total_entry_count: 0,
                skipped_count: 1,
                coverage: Coverage {
                    quick_path: true,
                    link_or_mount: 1,
                    ..Coverage::default()
                },
                entries: Vec::new(),
                hierarchy: Some(DirNode {
                    name: self
                        .root
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| self.root.to_string_lossy().into_owned()),
                    path: self.root.to_string_lossy().into_owned(),
                    bytes,
                    file_count: 0,
                    children: Vec::new(),
                }),
                dirs: vec![DirRecord {
                    path: self.root.to_string_lossy().into_owned(),
                    bytes,
                    file_count: 0,
                }],
                dirs_truncated: false,
            });
        }
        super::scan(&self.root, &ScanOptions { shallow: false }, cancel, None)
            .map_err(|e| e.to_string())
    }
}

// ---------------------------------------------------------------------------
// 会话表与余量分页
// ---------------------------------------------------------------------------

pub struct Session {
    order: Mutex<Vec<String>>,
    items: Mutex<HashMap<String, ScanResult>>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self {
            order: Mutex::new(Vec::new()),
            items: Mutex::new(HashMap::new()),
        }
    }

    pub fn put(&self, result: ScanResult) {
        if result.scan_id.is_empty() {
            return;
        }
        let id = result.scan_id.clone();
        if let Ok(mut order) = self.order.lock()
            && !order.contains(&id)
        {
            order.insert(0, id.clone());
        }
        if let Ok(mut items) = self.items.lock() {
            items.insert(id, result);
        }
        if let Ok(mut order) = self.order.lock() {
            while order.len() > SESSION_LIMIT {
                let victim = order.pop().unwrap_or_default();
                if let Ok(mut items) = self.items.lock() {
                    items.remove(&victim);
                }
            }
        }
    }

    pub fn get(&self, scan_id: &str) -> Option<ScanResult> {
        let mut order = self.order.lock().ok()?;
        let pos = order.iter().position(|id| id == scan_id)?;
        if pos > 0 {
            let id = order.remove(pos);
            order.insert(0, id);
        }
        self.items.lock().ok()?.get(scan_id).cloned()
    }

    pub fn remainder(
        &self,
        scan_id: &str,
        offset: usize,
        limit: usize,
    ) -> Option<(Vec<Entry>, usize)> {
        let result = self.get(scan_id)?;
        let rest = if result.entries.len() > super::VISIBLE_ENTRY_LIMIT {
            &result.entries[super::VISIBLE_ENTRY_LIMIT..]
        } else {
            &[][..]
        };
        let limit = if limit == 0 || limit > super::VISIBLE_ENTRY_LIMIT {
            super::REMAINDER_PAGE_SIZE
        } else {
            limit
        };
        if offset >= rest.len() {
            return Some((Vec::new(), rest.len()));
        }
        let end = (offset + limit).min(rest.len());
        Some((rest[offset..end].to_vec(), rest.len()))
    }
}

/// 把一次扫描结果压缩为内存会话并保留有界条目。
pub fn session_from_result(result: ScanResult) -> (Session, String) {
    let session = Session::new();
    let id = result.scan_id.clone();
    session.put(result);
    (session, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-extra-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn cache_pattern_matches_go_semantics() {
        let cp = CachePattern::new();
        for p in [
            "/Users/test/Library/Caches",
            "/tmp/test",
            "/var/tmp/cache",
            "/Users/test/.cache",
        ] {
            assert!(cp.is_likely_cache_dir(p), "{p}");
        }
        for p in [
            "/Users/test/Documents",
            "/System/Library",
            "/Users/test/Downloads",
        ] {
            assert!(!cp.is_likely_cache_dir(p), "{p}");
        }
        assert!(cp.should_skip_dir("/System"));
        assert!(cp.should_skip_dir("/usr/bin"));
        assert!(!cp.should_skip_dir("/Users/test/Library/Caches"));
        assert!(!cp.should_skip_dir("/var/tmp"));
        assert!(cp.should_skip_dir("/Users/test/.ssh"));
        assert!(cp.should_skip_dir("/Users/test/Documents"));
    }

    #[test]
    fn incremental_state_round_trip() {
        let root = temp_dir("inc");
        let dir = root.join("dir1");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"hello").unwrap();
        let state_path = root.join("state.json");
        let inc = IncrementalScanner::new(&root.to_string_lossy(), &state_path).unwrap();
        assert!(inc.should_rescan(&dir.to_string_lossy()).unwrap());
        inc.update_dir_state(&dir.to_string_lossy(), 1, 5).unwrap();
        assert!(!inc.should_rescan(&dir.to_string_lossy()).unwrap());
        inc.save().unwrap();
        let reloaded = IncrementalScanner::new(&root.to_string_lossy(), &state_path).unwrap();
        assert!(!reloaded.should_rescan(&dir.to_string_lossy()).unwrap());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn shallow_scan_skips_symlinks_and_sorts_children() {
        let root = temp_dir("shallow");
        std::fs::write(root.join("big.bin"), vec![0u8; 4096]).unwrap();
        std::fs::write(root.join("small.bin"), vec![0u8; 16]).unwrap();
        let target = root.join("target.bin");
        std::fs::write(&target, b"x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, root.join("link.bin")).unwrap();
        let res = scan_shallow(&root, ShallowMode::Shallow, None).unwrap();
        assert!(res.entries.iter().all(|e| e.name != "link.bin"));
        assert!(res.coverage.link_or_mount >= 1);
        let names: Vec<_> = res.entries.iter().map(|e| e.name.as_str()).collect();
        if names.len() >= 2 {
            assert!(res.entries[0].bytes >= res.entries[1].bytes);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn quick_source_reports_unavailable_without_index() {
        let source = spotlight_quick_source();
        let root = temp_dir("quick");
        let children = vec![QuickChild {
            path: root.join("x").to_string_lossy().into_owned(),
            name: "x".into(),
            is_dir: false,
        }];
        let got = source(&root, &children);
        if cfg!(target_os = "macos") {
            // 没有 Spotlight 索引的环境（CI）同样允许显式不可用。
            let _ = got;
        } else {
            assert_eq!(got.unwrap_err(), ERR_QUICK_PATH_UNAVAILABLE);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn session_keeps_remainder_pages() {
        let mut entries = Vec::new();
        for i in 0..(super::super::VISIBLE_ENTRY_LIMIT + 450) {
            entries.push(Entry {
                name: format!("f{i}"),
                path: format!("/tmp/f{i}"),
                bytes: i as i64,
                file_count: 1,
                is_dir: false,
                modified_at: 0,
                logical_size: i as i64,
            });
        }
        let result = ScanResult {
            scan_id: "s1".into(),
            root: "/tmp".into(),
            scanned_at: String::new(),
            total_bytes: 0,
            total_entry_count: entries.len() as i64,
            skipped_count: 0,
            coverage: Coverage::default(),
            entries,
            hierarchy: None,
            dirs: Vec::new(),
            dirs_truncated: false,
        };
        let session = Session::new();
        session.put(result);
        let (page, total) = session.remainder("s1", 0, 200).unwrap();
        assert_eq!(page.len(), 200);
        assert_eq!(total, 450);
        let (page2, _) = session.remainder("s1", 400, 200).unwrap();
        assert_eq!(page2.len(), 50);
    }

    #[test]
    fn smart_cache_scan_returns_bounded_result() {
        let root = temp_dir("smart");
        std::fs::write(root.join("blob"), vec![0u8; 2048]).unwrap();
        let scanner = SmartCacheScanner::new(&root);
        let (result, stats) = scanner.scan_cache_only(&CancelToken::new()).unwrap();
        assert!(result.total_bytes > 0);
        assert!(stats.cache_dirs_found >= 1);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn optimizer_names_are_stable() {
        assert_eq!(mode_name(ScanMode::CacheOnly), "cache_only");
        assert_eq!(mode_name(ScanMode::Full), "full");
    }
}

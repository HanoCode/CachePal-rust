//! 磁盘分析结果缓存。
//!
//! 平台提供文件系统变更令牌时，未发生变更的重复扫描直接复用上次结果；
//! 令牌缺失、历史丢失或显式刷新时回退全量扫描。缓存只存在于当前进程。

use super::{ScanOptions, ScanResult};
use cachepal_legacy_platform::{
    FilesystemChangeImpactOutcome, FilesystemChangeMonitor, FilesystemChangeToken, Platform,
    current_platform,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

// FSEvents/USN 的事件投递有延迟；刚扫描完立即复用会让紧随其后的修改被漏掉。
const REUSE_DELAY: Duration = Duration::from_secs(1);

struct CachedScan {
    result: ScanResult,
    token: FilesystemChangeToken,
    monitor: Option<FilesystemChangeMonitor>,
    shallow: bool,
    published_at: Instant,
}

static CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedScan>>> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<PathBuf, CachedScan>> {
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 扫描前读取变更令牌。没有平台支持时返回 None，本次扫描不进入缓存。
pub(super) fn capture_token(root: &Path) -> Option<FilesystemChangeToken> {
    current_platform()
        .capture_filesystem_change_token(root)
        .ok()
        .flatten()
}

/// 若上次扫描结果仍然有效则直接返回。
pub(super) fn try_reuse(root: &Path, options: &ScanOptions) -> Option<ScanResult> {
    let cached = cache().lock().ok()?.get(root)?.clone_fields();
    if cached.shallow != options.shallow || cached.published_at.elapsed() < REUSE_DELAY {
        return None;
    }
    if let Some(monitor) = &cached.monitor
        && monitor.status() == cachepal_legacy_platform::FilesystemChangeStatus::Changed
    {
        return None;
    }
    let outcome = current_platform()
        .filesystem_change_impact_plan(root, &cached.token, &|| false)
        .ok()?;
    match outcome {
        Some(FilesystemChangeImpactOutcome::Complete(plan)) if !plan.has_changes() => {
            Some(cached.result)
        }
        _ => None,
    }
}

/// 扫描成功后发布结果和新的变更令牌。
pub(super) fn publish(
    root: &Path,
    result: &ScanResult,
    options: &ScanOptions,
    token: Option<FilesystemChangeToken>,
) {
    let Some(token) = token else { return };
    let monitor = current_platform()
        .start_filesystem_change_monitor(root, &token, &|| false)
        .ok()
        .flatten();
    if let Ok(mut map) = cache().lock() {
        map.insert(
            root.to_path_buf(),
            CachedScan {
                result: result.clone(),
                token,
                monitor,
                shallow: options.shallow,
                published_at: Instant::now(),
            },
        );
    }
}

impl CachedScan {
    fn clone_fields(&self) -> CachedScan {
        CachedScan {
            result: self.result.clone(),
            token: self.token,
            monitor: self.monitor.clone(),
            shallow: self.shallow,
            published_at: self.published_at,
        }
    }
}

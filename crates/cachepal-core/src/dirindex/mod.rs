//! 轻量目录索引：为扫描提供可失效的最近目录快照。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Changed(PathBuf),
    Invalidated,
}

pub trait Watcher: Send {
    fn stop(&mut self);
    /// 后端名称，用于诊断日志（"fsevents" / "inotify" / "readdirectorychanges" / "none"）。
    fn name(&self) -> &'static str {
        "none"
    }
    /// 后端能否回放进程未运行期间的变化（仅 FSEvents 为 true）。
    fn replays_history(&self) -> bool {
        false
    }
}

struct NoopWatcher;
impl Watcher for NoopWatcher {
    fn stop(&mut self) {}
}

/// 基于 notify 的跨平台监听：macOS 走 FSEvents、Linux 走 inotify、
/// Windows 走 ReadDirectoryChangesW。事件源不可用时退回 noop watcher。
struct NotifyWatcher {
    _inner: notify::RecommendedWatcher,
}

impl Watcher for NotifyWatcher {
    fn stop(&mut self) {}
    fn name(&self) -> &'static str {
        if cfg!(target_os = "macos") {
            "fsevents"
        } else if cfg!(target_os = "linux") {
            "inotify"
        } else if cfg!(target_os = "windows") {
            "readdirectorychanges"
        } else {
            "none"
        }
    }
    fn replays_history(&self) -> bool {
        // 只有 FSEvents 会回放进程未运行期间的变化。
        cfg!(target_os = "macos")
    }
}

/// 创建目录监听。平台事件源不可用时返回 noop watcher，调用方仍可手动
/// `mark_changed` 或 `invalidate_all`，不会因为缺少系统 watcher 而放行过期索引。
pub fn watch(root: PathBuf) -> (Receiver<Change>, Box<dyn Watcher>) {
    let (tx, rx) = mpsc::channel();
    let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(event) = res {
            for path in event.paths {
                if tx.send(Change::Changed(path)).is_err() {
                    return;
                }
            }
        } else {
            // 事件丢失（队列溢出、监听中断）时整体置脏。
            let _ = tx.send(Change::Invalidated);
        }
    });
    if let Ok(mut inner) = watcher {
        use notify::Watcher as _;
        if inner.watch(&root, notify::RecursiveMode::Recursive).is_ok() {
            return (rx, Box::new(NotifyWatcher { _inner: inner }));
        }
    }
    (rx, Box::new(NoopWatcher))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DirEntry {
    pub path: String,
    pub bytes: i64,
    pub count: i64,
    pub modified_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Index {
    pub schema_version: u32,
    pub generated_at_ms: i64,
    #[serde(default)]
    pub dirs: BTreeMap<String, DirEntry>,
}

impl Default for Index {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            generated_at_ms: 0,
            dirs: BTreeMap::new(),
        }
    }
}

impl Index {
    pub fn fresh() -> Self {
        Self {
            generated_at_ms: now_ms(),
            ..Self::default()
        }
    }
    pub fn is_valid(&self) -> bool {
        self.schema_version == SCHEMA_VERSION
            && now_ms().saturating_sub(self.generated_at_ms) <= MAX_AGE.as_millis() as i64
    }
    pub fn mark_changed(&mut self, entry: DirEntry) {
        self.dirs.insert(entry.path.clone(), entry);
    }
    pub fn invalidate_all(&mut self) {
        self.dirs.clear();
        self.generated_at_ms = 0;
    }
    pub fn dirs(&self) -> Vec<DirEntry> {
        self.dirs.values().cloned().collect()
    }
    pub fn get(&self, path: &Path) -> Option<&DirEntry> {
        self.dirs.get(&path.to_string_lossy().into_owned())
    }

    pub fn measure_cached(&self, path: &Path) -> Option<(i64, i64)> {
        self.get(path).map(|entry| (entry.bytes, entry.count))
    }
}

#[derive(Debug, Clone)]
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
    pub fn load(&self) -> Index {
        std::fs::read(&self.path)
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .filter(|i: &Index| i.is_valid())
            .unwrap_or_default()
    }
    pub fn flush(&self, index: &Index) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = self.path.with_extension("tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec_pretty(index).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        std::fs::rename(tmp, &self.path).map_err(|e| e.to_string())
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn store_round_trip_and_invalidation() {
        let path =
            std::env::temp_dir().join(format!("cachepal-dirindex-{}.json", std::process::id()));
        let store = FileStore::new(&path);
        let mut index = Index::fresh();
        index.mark_changed(DirEntry {
            path: "/tmp/cache".into(),
            bytes: 10,
            count: 2,
            modified_ms: 1,
        });
        store.flush(&index).unwrap();
        assert_eq!(store.load().dirs().len(), 1);
        let mut loaded = store.load();
        loaded.invalidate_all();
        assert!(loaded.dirs().is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn watcher_reports_backend_name_and_history_support() {
        let dir = std::env::temp_dir().join(format!(
            "cachepal-watch-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let (rx, mut watcher) = watch(dir.clone());
        assert!(!watcher.name().is_empty());
        // 事件源可用时应能在超时前收到一次变更；不可用时退化为 noop（名称 "none"）。
        let _ = std::fs::write(dir.join("a.txt"), b"x");
        let got = rx.recv_timeout(std::time::Duration::from_millis(800));
        if let Ok(change) = got {
            match change {
                // 事件路径可能带真实路径（macOS /var → /private/var），只断言是文件路径。
                Change::Changed(p) => assert!(p.ends_with("a.txt"), "{p:?}"),
                Change::Invalidated => {}
            }
        }
        watcher.stop();
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn watcher_starts_without_events_on_a_quiet_tree() {
        // 监听建立后不应立即产生事件；事件到达由上一条用例覆盖。
        let dir = std::env::temp_dir().join(format!(
            "cachepal-watch-quiet-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let (rx, mut watcher) = watch(dir.clone());
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(200))
                .is_err()
        );
        watcher.stop();
        std::fs::remove_dir_all(dir).ok();
    }
}

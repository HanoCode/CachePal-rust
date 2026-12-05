//! 平台原生磁盘分析适配层。
//!
//! macOS 用 getattrlistbulk 一次读取目录及其属性，Windows 用原生目录布局流；
//! 两者都自带并行 worker。平台不支持或失败时返回 None，由调用方回退到可移植 Walker。

use super::{
    CancelToken, Coverage, DirNode, DirRecord, Entry, Progress, ProgressCallback,
    SNAPSHOT_DIRS_LIMIT, ScanResult, VISIBLE_ENTRY_LIMIT,
};
use cachepal_legacy_platform::{
    FastAnalysisQuery, FastAnalysisRecord, FastAnalysisScanError, NameExclusions, Platform,
    ScanPurpose, current_platform,
};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

const RETAINED_FILE_LIMIT: usize = 512;
const LARGE_FILE_FLOOR: u64 = 1024 * 1024;

/// None 表示应回退到可移植遍历；Some(Err) 表示明确失败。
pub(super) fn scan_native(
    root: &Path,
    cancel: &CancelToken,
    emit: Option<&ProgressCallback>,
) -> Option<io::Result<ScanResult>> {
    let mut dirs = Vec::new();
    let mut root_entries = Vec::new();
    let mut files_checked = 0i64;
    let mut bytes_scanned = 0i64;
    let mut last_emit: Option<Instant> = None;
    let started = Instant::now();

    let exclusions = NameExclusions::default();
    let no_exclusions: &[PathBuf] = &[];
    let is_cancelled = || cancel.is_cancelled();
    let query = FastAnalysisQuery {
        retained_file_limit: RETAINED_FILE_LIMIT,
        name_exclusions: &exclusions,
        excluded_roots: no_exclusions,
        root,
        purpose: ScanPurpose::Analysis,
        large_file_minimum_bytes: LARGE_FILE_FLOOR,
        should_prune_directory: |_| false,
    };

    let result = current_platform().fast_analysis_records(
        query,
        &is_cancelled,
        &mut |path, batch_files, batch_bytes| {
            files_checked = files_checked.saturating_add(batch_files as i64);
            bytes_scanned = bytes_scanned.saturating_add(batch_bytes as i64);
            let now = Instant::now();
            if last_emit.is_none_or(|at| now.duration_since(at).as_millis() >= 100) {
                last_emit = Some(now);
                if let Some(emit) = emit {
                    emit(&Progress {
                        current_path: path.to_string_lossy().into_owned(),
                        files_checked,
                        bytes_scanned,
                        elapsed_ms: started.elapsed().as_millis() as i64,
                        finished: false,
                    });
                }
            }
        },
        &mut |record| {
            match record {
                FastAnalysisRecord::Directory {
                    path,
                    allocated_bytes,
                    file_count,
                    ..
                } => {
                    let path_text = path.to_string_lossy().into_owned();
                    if path.parent() == Some(root) {
                        root_entries.push(Entry {
                            name: path
                                .file_name()
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                            path: path_text.clone(),
                            bytes: allocated_bytes as i64,
                            file_count: file_count as i64,
                            is_dir: true,
                            modified_at: 0,
                            logical_size: 0,
                        });
                    }
                    dirs.push(DirRecord {
                        path: path_text,
                        bytes: allocated_bytes as i64,
                        file_count: file_count as i64,
                    });
                }
                FastAnalysisRecord::AnalysisFile(file) => {
                    if file.path.parent() == Some(root) {
                        root_entries.push(Entry {
                            name: file
                                .path
                                .file_name()
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                            path: file.path.to_string_lossy().into_owned(),
                            bytes: file.allocated_bytes as i64,
                            file_count: 1,
                            is_dir: false,
                            modified_at: file.modified_at_ms.unwrap_or(0) as i64,
                            logical_size: file.logical_bytes as i64,
                        });
                    }
                }
                FastAnalysisRecord::HardLinkedFile { .. }
                | FastAnalysisRecord::LargeFileCandidate(_) => {}
            }
            Ok(())
        },
    );

    let summary = match result {
        Ok(Some(summary)) => summary,
        Ok(None) => return None,
        // 取消与平台暂忙都交给可移植遍历处理，避免半成品快照。
        Err(FastAnalysisScanError::Cancelled | FastAnalysisScanError::Busy) => return None,
        Err(FastAnalysisScanError::Platform(_)) => return None,
        Err(FastAnalysisScanError::Consumer(message)) => {
            return Some(Err(io::Error::other(message)));
        }
    };

    root_entries.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.path.cmp(&b.path)));
    root_entries.truncate(VISIBLE_ENTRY_LIMIT);
    let hierarchy = build_hierarchy(root, &dirs, &root_entries);
    let skipped = summary.root_skipped_count as i64;

    Some(Ok(ScanResult {
        scan_id: String::new(),
        root: root.to_string_lossy().into_owned(),
        scanned_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        total_bytes: summary.root_allocated_bytes as i64,
        total_entry_count: summary.root_file_count as i64,
        skipped_count: skipped,
        coverage: Coverage {
            link_or_mount: skipped,
            quick_path: true,
            ..Coverage::default()
        },
        entries: root_entries,
        hierarchy: Some(hierarchy),
        dirs_truncated: dirs.len() >= SNAPSHOT_DIRS_LIMIT,
        dirs,
    }))
}

/// 用原生目录流回填层级视图；深度与每目录子节点数沿用可移植 Walker 的边界。
fn build_hierarchy(root: &Path, dirs: &[DirRecord], root_entries: &[Entry]) -> DirNode {
    fn empty_node(path: &Path) -> DirNode {
        DirNode {
            name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned()),
            path: path.to_string_lossy().into_owned(),
            bytes: 0,
            file_count: 0,
            children: Vec::new(),
        }
    }

    let mut nodes: HashMap<PathBuf, DirNode> = HashMap::new();
    nodes.insert(root.to_path_buf(), empty_node(root));
    for dir in dirs {
        let path = PathBuf::from(&dir.path);
        let node = nodes
            .entry(path.clone())
            .or_insert_with(|| empty_node(&path));
        node.bytes = dir.bytes;
        node.file_count = dir.file_count;
    }
    for entry in root_entries {
        let path = PathBuf::from(&entry.path);
        nodes.entry(path).or_insert_with(|| DirNode {
            name: entry.name.clone(),
            path: entry.path.clone(),
            bytes: entry.bytes,
            file_count: entry.file_count,
            children: Vec::new(),
        });
    }

    let mut paths: Vec<PathBuf> = nodes.keys().cloned().collect();
    paths.sort_by_key(|path| path.components().count());
    for path in paths {
        if path == root {
            continue;
        }
        let depth = path
            .components()
            .count()
            .saturating_sub(root.components().count());
        if depth > 6 {
            continue;
        }
        let Some(parent) = path.parent() else {
            continue;
        };
        let Some(node) = nodes.remove(&path) else {
            continue;
        };
        if let Some(parent_node) = nodes.get_mut(parent) {
            if parent_node.children.len() < 64 {
                parent_node.children.push(node);
            }
        }
    }
    nodes.remove(root).unwrap_or_else(|| empty_node(root))
}

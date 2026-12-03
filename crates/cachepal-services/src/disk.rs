//! DiskAnalysisService：真实只读扫描、快照对比与可撤销删除。

use cachepal_core::clean::{self, CleanOptions, Ledger, Method};
use cachepal_core::diskanalysis::{self, CancelToken, Coverage, ScanOptions, ScanResult, Snapshot};
use cachepal_core::rule::{Kind, PathMode, Registry, Risk};
use cachepal_core::safety::Policy;
use cachepal_core::scan::Candidate;
use cachepal_core::trash::{self, Trash};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub type EmitFn = Arc<dyn Fn(&str, Value) + Send + Sync>;

struct DiskService {
    results: VecDeque<ScanResult>,
    cancel: Option<(String, CancelToken)>,
    emit: Option<EmitFn>,
    bin: Arc<dyn Trash + Send + Sync>,
    ledger: Ledger,
    history: Vec<Value>,
    data_dir: PathBuf,
}

fn service() -> &'static Mutex<DiskService> {
    static SERVICE: OnceLock<Mutex<DiskService>> = OnceLock::new();
    SERVICE.get_or_init(|| {
        let data_dir = dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".cachepal/diskanalysis");
        Mutex::new(DiskService {
            results: VecDeque::new(),
            cancel: None,
            emit: None,
            bin: Arc::new(trash::SystemTrash),
            ledger: Ledger::load(&data_dir.join("undo.json")),
            history: serde_json::from_str(
                &std::fs::read_to_string(data_dir.join("history.json")).unwrap_or_default(),
            )
            .unwrap_or_default(),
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
fn task_id() -> String {
    format!(
        "disk-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}
fn coverage_json(c: &Coverage) -> Value {
    json!({"permissionDenied": c.permission_denied, "readErrors": c.read_errors, "linkOrMount": c.link_or_mount})
}
fn entry_json(e: &diskanalysis::Entry) -> Value {
    json!({"name": e.name, "path": e.path, "bytes": e.bytes, "fileCount": e.file_count, "isDir": e.is_dir, "modifiedAt": e.modified_at})
}
fn result_json(r: &ScanResult) -> Value {
    let (entries, remainder) = if r.entries.len() > diskanalysis::VISIBLE_ENTRY_LIMIT {
        (
            &r.entries[..diskanalysis::VISIBLE_ENTRY_LIMIT],
            r.entries.len() - diskanalysis::VISIBLE_ENTRY_LIMIT,
        )
    } else {
        (&r.entries[..], 0)
    };
    json!({
        "denied": false, "scanId": r.scan_id, "root": r.root, "scannedAt": r.scanned_at,
        "totalBytes": r.total_bytes, "totalEntryCount": r.total_entry_count,
        "skippedCount": r.skipped_count, "coverage": coverage_json(&r.coverage),
        "entries": entries.iter().map(entry_json).collect::<Vec<_>>(),
        "remainderCount": remainder, "directoryHierarchy": r.hierarchy,
    })
}

fn root_slug(root: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    use std::hash::{Hash, Hasher};
    root.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn snapshot_dir(data_dir: &Path, root: &str) -> PathBuf {
    data_dir.join("snapshots").join(root_slug(root))
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

fn save_snapshot(data_dir: &Path, snapshot: &Snapshot) -> Result<(), String> {
    let dir = snapshot_dir(data_dir, &snapshot.root);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{}.json", snapshot.id));
    let tmp = file.with_extension("tmp");
    std::fs::write(
        &tmp,
        serde_json::to_vec(snapshot).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &file).map_err(|e| e.to_string())?;
    std::fs::write(
        file.with_extension("json.meta"),
        serde_json::to_vec(&snapshot.meta()).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let mut list = list_snapshots(data_dir, &snapshot.root);
    if list.len() > 10 {
        for old in list.split_off(10) {
            let base = dir.join(format!("{}.json", old.id));
            let _ = std::fs::remove_file(&base);
            let _ = std::fs::remove_file(base.with_extension("json.meta"));
        }
    }
    Ok(())
}

fn read_snapshot_meta(path: &Path) -> Option<diskanalysis::SnapshotMeta> {
    let meta = path.with_extension("json.meta");
    if let Ok(raw) = std::fs::read(meta)
        && let Ok(v) = serde_json::from_slice(&raw)
    {
        return Some(v);
    }
    let raw = std::fs::read(path).ok()?;
    let snap: Snapshot = serde_json::from_slice(&raw).ok()?;
    Some(snap.meta())
}

fn list_snapshots(data_dir: &Path, root: &str) -> Vec<diskanalysis::SnapshotMeta> {
    let dir = snapshot_dir(data_dir, root);
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<_> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| read_snapshot_meta(&e.path()))
        .filter(|m| m.root == root)
        .collect();
    out.sort_by(|a, b| b.scanned_at.cmp(&a.scanned_at));
    out
}

fn load_snapshot(data_dir: &Path, root: &str, id: &str) -> Option<Snapshot> {
    if !valid_id(id) {
        return None;
    }
    let raw = std::fs::read(snapshot_dir(data_dir, root).join(format!("{id}.json"))).ok()?;
    let snapshot: Snapshot = serde_json::from_slice(&raw).ok()?;
    if snapshot.schema_version == 1 && snapshot.root == root && snapshot.id == id {
        Some(snapshot)
    } else {
        None
    }
}

fn remember_result(s: &mut DiskService, result: ScanResult) {
    s.results.retain(|r| r.scan_id != result.scan_id);
    s.results.push_front(result);
    while s.results.len() > 8 {
        s.results.pop_back();
    }
}

fn start_scan(root: String, task: String, emit: EmitFn, data_dir: PathBuf) {
    let token = CancelToken::new();
    if let Ok(mut s) = service().lock() {
        if let Some((_, old)) = s.cancel.take() {
            old.cancel();
        }
        s.cancel = Some((task.clone(), token.clone()));
    }
    std::thread::spawn(move || {
        emit(
            "sysmaint:diskanalysis:progress",
            json!({"taskId": task, "stage": "analyzing", "currentPath": root}),
        );
        let progress_emit = {
            let emit = emit.clone();
            let task = task.clone();
            move |p: &diskanalysis::Progress| {
                emit(
                    "sysmaint:diskanalysis:progress",
                    json!({
                        "taskId": task, "stage": "analyzing", "currentPath": p.current_path,
                        "filesScanned": p.files_checked, "bytesScanned": p.bytes_scanned, "elapsedMs": p.elapsed_ms,
                    }),
                );
            }
        };
        let result = diskanalysis::scan(
            Path::new(&root),
            &ScanOptions::default(),
            &token,
            Some(Box::new(progress_emit)),
        );
        let mut done = json!({"taskId": task, "scanId": "", "root": root, "cancelled": false,
            "totalBytes": 0, "totalEntryCount": 0, "skippedCount": 0,
            "coverage": {"permissionDenied": 0, "readErrors": 0, "linkOrMount": 0}});
        match result {
            Ok(_r) if token.is_cancelled() => {
                done["cancelled"] = json!(true);
            }
            Ok(mut r) => {
                r.scan_id = task.clone();
                done["scanId"] = json!(r.scan_id);
                done["root"] = json!(r.root);
                done["totalBytes"] = json!(r.total_bytes);
                done["totalEntryCount"] = json!(r.total_entry_count);
                done["skippedCount"] = json!(r.skipped_count);
                done["coverage"] = coverage_json(&r.coverage);
                if let Ok(mut s) = service().lock() {
                    remember_result(&mut s, r.clone());
                    if s.cancel.as_ref().is_some_and(|(id, _)| id == &task) {
                        s.cancel = None;
                    }
                }
                let _ = save_snapshot(&data_dir, &Snapshot::from_result(&r, task.clone()));
            }
            Err(e) => {
                done["error"] = json!(format!("无法分析目录: {e}"));
            }
        }
        emit("sysmaint:diskanalysis:done", done);
    });
}

fn volumes() -> Value {
    let mut out = Vec::new();
    let command = std::process::Command::new("df").args(["-kP"]).output();
    if let Ok(raw) = command {
        for line in String::from_utf8_lossy(&raw.stdout).lines().skip(1) {
            let f: Vec<_> = line.split_whitespace().collect();
            // POSIX df -P has a stable first five columns. The mount point
            // may contain spaces, so join the remaining fields instead of
            // assuming it is the last whitespace-delimited token.
            if f.len() < 6 {
                continue;
            }
            if f[0].starts_with("/dev/mapper/") && cfg!(target_os = "linux") {
                // Device-mapper volumes are real storage and remain eligible.
            }
            if cfg!(target_os = "linux")
                && matches!(f.first(), Some(source) if source.starts_with("tmpfs") || source.starts_with("proc") || source.starts_with("sysfs") || source.starts_with("devtmpfs"))
            {
                continue;
            }
            let total = f[1].parse::<i64>().unwrap_or(0).saturating_mul(1024);
            let used = f[2].parse::<i64>().unwrap_or(0).saturating_mul(1024);
            let free = f[3].parse::<i64>().unwrap_or(0).saturating_mul(1024);
            let mount = f[5..].join(" ");
            if mount.is_empty()
                || total <= 0
                || out.iter().any(|v: &Value| v["mountPoint"] == mount)
            {
                continue;
            }
            let name = if mount == "/" {
                "/".to_string()
            } else {
                Path::new(&mount)
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| mount.clone())
            };
            out.push(json!({"name": name, "mountPoint": mount, "totalBytes": total, "availableBytes": free, "usedBytes": used.min(total)}));
        }
    }
    out.sort_by(|a, b| a["mountPoint"].as_str().cmp(&b["mountPoint"].as_str()));
    json!({"denied": false, "volumes": out})
}

fn standard_folders(data_dir: &Path) -> Value {
    let home = home();
    let recent_dir = data_dir.join("snapshots");
    let mut recent: Vec<(String, String)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(recent_dir) {
        for e in rd.flatten() {
            if let Ok(files) = std::fs::read_dir(e.path()) {
                for f in files
                    .flatten()
                    .filter(|f| f.path().extension().is_some_and(|x| x == "json"))
                {
                    if let Some(meta) = read_snapshot_meta(&f.path())
                        && !recent.iter().any(|(root, _)| root == &meta.root)
                    {
                        recent.push((meta.root, meta.scanned_at));
                    }
                }
            }
        }
    }
    recent.sort_by(|a, b| b.1.cmp(&a.1));
    let folders: Vec<String> = [
        home.clone(),
        home.join("Downloads"),
        home.join("Desktop"),
        home.join("Documents"),
    ]
    .iter()
    .map(|p| p.to_string_lossy().into_owned())
    .collect();
    json!({"denied": false, "home": home.to_string_lossy(), "folders": folders,
        "recent": recent.into_iter().map(|(r, _)| r).collect::<Vec<_>>()})
}

fn delete_entries(scan_id: &str, paths: &[String]) -> Value {
    let task = task_id();
    let mut items = Vec::new();
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    let mut out = json!({"taskId": task, "deletedCount": 0, "skippedCount": 0, "failedCount": 0, "reclaimed": 0, "undoable": false, "items": []});
    let Ok(mut s) = service().lock() else {
        return out;
    };
    let Some(result) = s.results.iter().find(|r| r.scan_id == scan_id) else {
        out["failedCount"] = json!(1);
        out["items"] =
            json!([{"path": "", "status": "failed", "note": "扫描会话已失效，请重新扫描"}]);
        return out;
    };
    let home = home();
    let registry = Registry::default();
    let policy = Policy::allow_user_dirs(&home, &registry, false);
    let known: HashMap<String, (&diskanalysis::Entry, bool)> = result
        .entries
        .iter()
        .map(|e| (e.path.clone(), (e, e.is_dir)))
        .collect();
    for raw in paths {
        if !seen.insert(raw.clone()) {
            continue;
        }
        let key = std::fs::canonicalize(raw)
            .ok()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| raw.clone());
        let Some((entry, _)) = known.get(&key) else {
            out["skippedCount"] = json!(out["skippedCount"].as_i64().unwrap_or(0) + 1);
            items.push(json!({"path": raw, "status": "skipped", "note": "路径不在扫描结果中"}));
            continue;
        };
        let path = PathBuf::from(&entry.path);
        if policy.check(&path).is_err() || std::fs::symlink_metadata(&path).is_err() {
            out["skippedCount"] = json!(out["skippedCount"].as_i64().unwrap_or(0) + 1);
            items.push(json!({"path": raw, "status": "skipped", "note": "路径受保护或已不存在"}));
            continue;
        }
        if !entry.is_dir {
            let current = std::fs::metadata(&path)
                .ok()
                .map(|m| m.len() as i64)
                .unwrap_or(-1);
            // 扫描使用 allocated bytes；用逻辑长度+mtime 检查，避免块大小口径误拒。
            let current_modified = std::fs::metadata(&path)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            if current_modified != entry.modified_at || current != entry.logical_size {
                out["skippedCount"] = json!(out["skippedCount"].as_i64().unwrap_or(0) + 1);
                items.push(
                    json!({"path": raw, "status": "skipped", "note": "条目已变化，请重新扫描"}),
                );
                continue;
            }
        }
        let p = entry.path.clone();
        candidates.push(Candidate {
            rule_id: format!("disk-analysis:{}", entry.name),
            name: entry.name.clone(),
            risk: Risk::Confirm,
            kind: Kind::Cache,
            category: "other".into(),
            vendor: String::new(),
            paths: vec![p.clone()],
            execute_paths: vec![p.clone()],
            execution_paths_authoritative: true,
            path_mode: PathMode::Whole,
            command: Vec::new(),
            size_bytes: entry.bytes,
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
            identities: vec![cachepal_core::identity::capture(std::path::Path::new(&p))],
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
    for (candidate, outcome) in candidates.iter().zip(&outcomes) {
        if let Some(skip) = outcome.skipped.first() {
            let failed = outcome.moved.is_empty();
            out[if failed {
                "failedCount"
            } else {
                "skippedCount"
            }] = json!(
                out[if failed {
                    "failedCount"
                } else {
                    "skippedCount"
                }]
                .as_i64()
                .unwrap_or(0)
                    + 1
            );
            items.push(json!({"path": candidate.paths[0], "status": if failed { "failed" } else { "skipped" }, "note": skip.reason}));
        } else if !outcome.moved.is_empty() {
            out["deletedCount"] = json!(out["deletedCount"].as_i64().unwrap_or(0) + 1);
            out["reclaimed"] = json!(out["reclaimed"].as_i64().unwrap_or(0) + outcome.freed_bytes);
            items.push(json!({"path": candidate.paths[0], "status": "deleted"}));
        }
    }
    let undoable = outcomes.iter().any(|o| !o.moved.is_empty());
    out["undoable"] = json!(undoable);
    out["items"] = json!(items);
    if undoable {
        s.ledger.record(&task, Method::Trash, outcomes);
        let _ = s.ledger.save(&s.data_dir.join("undo.json"));
        let record = json!({
            "id": task, "startedAt": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            "reclaimedBytes": out["reclaimed"], "deletedCount": out["deletedCount"],
            "skippedCount": out["skippedCount"], "failedCount": out["failedCount"],
            "method": "trash", "results": [], "undoable": true, "source": "diskanalysis",
        });
        s.history.insert(0, record);
        s.history.truncate(100);
        let _ = std::fs::write(
            s.data_dir.join("history.json"),
            serde_json::to_vec_pretty(&s.history).unwrap_or_default(),
        );
    }
    out
}

pub fn dispatch(call: &str, args: Vec<Value>) -> Option<Value> {
    let enabled = crate::engine::engine()
        .lock()
        .map(|g| g.disk_enabled())
        .unwrap_or(true);
    if !enabled
        && !matches!(
            call,
            "DiskAnalysisService.SelectFolder" | "DiskAnalysisService.ClearHistory"
        )
    {
        return Some(match call {
            "DiskAnalysisService.StartScan" | "DiskAnalysisService.StartScanCustom" => json!(""),
            "DiskAnalysisService.CancelScan" | "DiskAnalysisService.Undo" => json!(false),
            "DiskAnalysisService.Result" => {
                json!({"denied": true, "error": "磁盘空间分析未启用", "entries": []})
            }
            "DiskAnalysisService.Remainder" | "DiskAnalysisService.ScanShallow" => {
                json!({"denied": true, "error": "磁盘空间分析未启用", "entries": []})
            }
            "DiskAnalysisService.Snapshots" => {
                json!({"denied": true, "root": args.first().and_then(Value::as_str).unwrap_or(""), "snapshots": []})
            }
            "DiskAnalysisService.Diff" => json!({"denied": true, "dirs": []}),
            "DiskAnalysisService.Delete" => {
                json!({"taskId": task_id(), "deletedCount": 0, "skippedCount": 0, "failedCount": 1, "reclaimed": 0, "undoable": false,
                "items": [{"path": "", "status": "failed", "note": "磁盘空间分析未启用"}]})
            }
            "DiskAnalysisService.Reveal" => json!("磁盘空间分析未启用"),
            "DiskAnalysisService.History" => json!([]),
            _ => json!({"denied": true}),
        });
    }
    dispatch_enabled(call, args)
}

fn dispatch_enabled(call: &str, args: Vec<Value>) -> Option<Value> {
    match call {
        "DiskAnalysisService.Volumes" => Some(volumes()),
        "DiskAnalysisService.StandardFolders" => {
            let s = service().lock().ok()?;
            Some(standard_folders(&s.data_dir))
        }
        "DiskAnalysisService.StartScan" => {
            let root = args.first().and_then(Value::as_str).unwrap_or("").trim();
            if root.is_empty() {
                return Some(json!(""));
            }
            let (emit, data_dir) = {
                let Ok(s) = service().lock() else {
                    return Some(json!(""));
                };
                (
                    s.emit.clone().unwrap_or_else(|| Arc::new(|_, _| {})),
                    s.data_dir.clone(),
                )
            };
            let task = task_id();
            start_scan(root.to_string(), task.clone(), emit, data_dir);
            Some(json!(task))
        }
        "DiskAnalysisService.StartScanCustom" => {
            let prefs = args.get(1).cloned().unwrap_or(Value::Null);
            let roots: Vec<String> = ["folders", "paths", "roots"]
                .iter()
                .filter_map(|k| prefs.get(k))
                .filter_map(Value::as_array)
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            let root = roots
                .first()
                .cloned()
                .unwrap_or_else(|| home().to_string_lossy().into_owned());
            let (emit, data_dir) = {
                let Ok(s) = service().lock() else {
                    return Some(json!(""));
                };
                (
                    s.emit.clone().unwrap_or_else(|| Arc::new(|_, _| {})),
                    s.data_dir.clone(),
                )
            };
            let task = task_id();
            start_scan(root, task.clone(), emit, data_dir);
            Some(json!(task))
        }
        "DiskAnalysisService.CancelScan" => {
            let Ok(mut s) = service().lock() else {
                return Some(json!(false));
            };
            if let Some((_, token)) = s.cancel.take() {
                token.cancel();
                Some(json!(true))
            } else {
                Some(json!(false))
            }
        }
        "DiskAnalysisService.Result" => {
            let id = args.first().and_then(Value::as_str).unwrap_or("");
            let Ok(s) = service().lock() else {
                return Some(json!({"error": "服务不可用"}));
            };
            Some(s.results.iter().find(|r| r.scan_id == id).map(result_json)
                .unwrap_or_else(|| json!({"denied": false, "error": "扫描结果不存在或已过期", "entries": []})))
        }
        "DiskAnalysisService.Remainder" => {
            let id = args.first().and_then(Value::as_str).unwrap_or("");
            let offset = args.get(1).and_then(Value::as_i64).unwrap_or(0).max(0) as usize;
            let limit = args.get(2).and_then(Value::as_i64).unwrap_or(0);
            let limit = if limit <= 0 || limit > diskanalysis::VISIBLE_ENTRY_LIMIT as i64 {
                diskanalysis::REMAINDER_PAGE_SIZE
            } else {
                limit as usize
            };
            let Ok(s) = service().lock() else {
                return Some(json!({"error": "服务不可用", "entries": []}));
            };
            let Some(r) = s.results.iter().find(|r| r.scan_id == id) else {
                return Some(json!({"error": "扫描结果不存在或已过期", "entries": []}));
            };
            let rest = r
                .entries
                .len()
                .saturating_sub(diskanalysis::VISIBLE_ENTRY_LIMIT);
            let page: Vec<_> = r
                .entries
                .iter()
                .skip(diskanalysis::VISIBLE_ENTRY_LIMIT + offset)
                .take(limit)
                .map(entry_json)
                .collect();
            Some(json!({"denied": false, "entries": page, "total": rest}))
        }
        "DiskAnalysisService.ScanShallow" => {
            let dir = args.first().and_then(Value::as_str).unwrap_or("");
            let mode = args.get(1).and_then(Value::as_str).unwrap_or("shallow");
            if dir.trim().is_empty() {
                return Some(json!({"error": "未指定目录", "entries": []}));
            }
            if mode == "quick" {
                let r = diskanalysis::scan_shallow(
                    Path::new(dir),
                    diskanalysis::ShallowMode::Quick,
                    None,
                );
                return match r {
                    Ok(r) => Some(json!({
                        "denied": false, "root": r.root, "mode": "quick", "scannedAt": r.scanned_at,
                        "entries": r.entries.iter().map(entry_json).collect::<Vec<_>>(),
                        "totalBytes": r.total_bytes, "quickPath": r.coverage.quick_path,
                        "coverage": coverage_json(&r.coverage)})),
                    Err(e) => Some(json!({"error": e, "entries": []})),
                };
            }
            let r = diskanalysis::scan_shallow(
                Path::new(dir),
                diskanalysis::ShallowMode::Shallow,
                None,
            );
            match r {
                Ok(r) => Some(
                    json!({"denied": false, "root": r.root, "mode": "shallow", "scannedAt": r.scanned_at,
                    "entries": r.entries.iter().map(entry_json).collect::<Vec<_>>(), "totalBytes": r.total_bytes,
                    "quickPath": false, "coverage": coverage_json(&r.coverage)}),
                ),
                Err(e) => Some(json!({"error": e, "entries": []})),
            }
        }
        "DiskAnalysisService.Snapshots" => {
            let root = args.first().and_then(Value::as_str).unwrap_or("");
            let Ok(s) = service().lock() else {
                return Some(json!({"error": "服务不可用", "snapshots": []}));
            };
            Some(
                json!({"denied": false, "root": root, "snapshots": list_snapshots(&s.data_dir, root)}),
            )
        }
        "DiskAnalysisService.Diff" => {
            let root = args.first().and_then(Value::as_str).unwrap_or("");
            let a = args.get(1).and_then(Value::as_str).unwrap_or("");
            let b = args.get(2).and_then(Value::as_str).unwrap_or("");
            let Ok(s) = service().lock() else {
                return Some(json!({"error": "服务不可用", "dirs": []}));
            };
            let (Some(a), Some(b)) = (
                load_snapshot(&s.data_dir, root, a),
                load_snapshot(&s.data_dir, root, b),
            ) else {
                return Some(json!({"error": "快照不存在或已损坏", "dirs": []}));
            };
            Some(diskanalysis::diff_snapshots(&a, &b).map(|d| json!({"denied": false, "root": d.root,
                "scannedAtA": d.scanned_at_a, "scannedAtB": d.scanned_at_b, "totalBytesA": d.total_bytes_a,
                "totalBytesB": d.total_bytes_b, "totalDeltaBytes": d.total_delta_bytes, "changedCount": d.changed_count,
                "addedCount": d.added_count, "removedCount": d.removed_count, "truncated": d.truncated, "dirs": d.dirs}))
                .unwrap_or_else(|| json!({"error": "快照无法对比", "dirs": []})))
        }
        "DiskAnalysisService.Delete" => {
            let id = args.first().and_then(Value::as_str).unwrap_or("");
            let paths: Vec<String> = args
                .get(1)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            Some(delete_entries(id, &paths))
        }
        "DiskAnalysisService.Undo" => {
            let id = args.first().and_then(Value::as_str).unwrap_or("");
            let Ok(mut s) = service().lock() else {
                return Some(json!(false));
            };
            let Some(entry) = s.ledger.runs.remove(id) else {
                return Some(json!(false));
            };
            let failures = clean::undo(&entry.results, s.bin.as_ref());
            let ok = failures.is_empty();
            if ok {
                let _ = s.ledger.save(&s.data_dir.join("undo.json"));
                for h in &mut s.history {
                    if h["taskId"] == id {
                        h["undoable"] = json!(false);
                    }
                }
                let _ = std::fs::write(
                    s.data_dir.join("history.json"),
                    serde_json::to_vec_pretty(&s.history).unwrap_or_default(),
                );
            } else {
                s.ledger.runs.insert(id.to_string(), entry);
            }
            Some(json!(ok))
        }
        "DiskAnalysisService.History" => {
            let Ok(s) = service().lock() else {
                return Some(json!([]));
            };
            Some(json!(s.history))
        }
        "DiskAnalysisService.ClearHistory" => {
            if let Ok(mut s) = service().lock() {
                s.history.clear();
                let _ = std::fs::write(s.data_dir.join("history.json"), b"[]");
            }
            Some(Value::Null)
        }
        "DiskAnalysisService.Reveal" => {
            let path = args.first().and_then(Value::as_str).unwrap_or("");
            let result = if path.is_empty() {
                Err("未指定路径".into())
            } else {
                #[cfg(target_os = "macos")]
                {
                    std::process::Command::new("open")
                        .args(["-R", path])
                        .status()
                        .map(|s| {
                            if s.success() {
                                String::new()
                            } else {
                                "无法在访达中显示".into()
                            }
                        })
                        .map_err(|e| e.to_string())
                }
                #[cfg(target_os = "windows")]
                {
                    std::process::Command::new("explorer")
                        .arg(format!("/select,{}", path))
                        .status()
                        .map(|s| {
                            if s.success() {
                                String::new()
                            } else {
                                "无法在资源管理器中显示".into()
                            }
                        })
                        .map_err(|e| e.to_string())
                }
                #[cfg(not(any(target_os = "macos", target_os = "windows")))]
                {
                    std::process::Command::new("xdg-open")
                        .arg(Path::new(path).parent().unwrap_or(Path::new("/")))
                        .status()
                        .map(|s| {
                            if s.success() {
                                String::new()
                            } else {
                                "无法打开文件管理器".into()
                            }
                        })
                        .map_err(|e| e.to_string())
                }
            };
            Some(json!(result.err().unwrap_or_default()))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn background_scan_emits_done_and_stores_result() {
        let _guard = TEST_LOCK.lock().unwrap();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!(
                "cp-disk-bg-{}-{}",
                std::process::id(),
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
            ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.bin"), vec![1u8; 1024]).unwrap();
        let events = Arc::new(Mutex::new(Vec::<(String, Value)>::new()));
        let captured = events.clone();
        let emit: EmitFn = Arc::new(move |name, payload| {
            captured.lock().unwrap().push((name.to_string(), payload))
        });
        let data_dir = root.join("state");
        let task = "bg-test".to_string();
        start_scan(
            root.to_string_lossy().into_owned(),
            task.clone(),
            emit,
            data_dir,
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !events
            .lock()
            .unwrap()
            .iter()
            .any(|(n, p)| n == "sysmaint:diskanalysis:done" && p["taskId"] == task)
        {
            assert!(std::time::Instant::now() < deadline, "扫描完成事件超时");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let done = events
            .lock()
            .unwrap()
            .iter()
            .find(|(n, p)| n == "sysmaint:diskanalysis:done" && p["taskId"] == task)
            .unwrap()
            .1
            .clone();
        assert_eq!(done["scanId"], task);
        assert!(done["totalBytes"].as_i64().unwrap_or(0) > 0);
        let s = service().lock().unwrap();
        assert!(s.results.iter().any(|r| r.scan_id == task));
        drop(s);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn volumes_have_stable_shape_and_sorted_mounts() {
        let value = volumes();
        assert_eq!(value["denied"], false);
        let mounts = value["volumes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v["mountPoint"].as_str())
            .collect::<Vec<_>>();
        assert!(mounts.windows(2).all(|pair| pair[0] <= pair[1]));
        for volume in value["volumes"].as_array().unwrap() {
            assert!(volume["totalBytes"].as_i64().unwrap_or(0) >= 0);
            assert!(volume["availableBytes"].as_i64().unwrap_or(0) >= 0);
            assert!(volume["usedBytes"].as_i64().unwrap_or(0) >= 0);
        }
    }

    #[test]
    fn standard_folders_include_existing_home_roots() {
        let value = standard_folders(Path::new("/tmp/cachepal-test-state"));
        assert_eq!(value["denied"], false);
        assert!(value["home"].as_str().is_some_and(|p| !p.is_empty()));
        assert!(
            value["folders"]
                .as_array()
                .is_some_and(|items| !items.is_empty())
        );
        assert!(value["recent"].as_array().is_some());
    }

    #[test]
    fn disk_delete_undo_uses_real_trash() {
        let _guard = TEST_LOCK.lock().unwrap();
        if !trash::SystemTrash.available() {
            return;
        }
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!(
                "cp-disk-delete-{}-{}",
                std::process::id(),
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
            ));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("data.bin");
        std::fs::write(&file, vec![9u8; 4096]).unwrap();
        let mut result =
            diskanalysis::scan(&root, &ScanOptions::default(), &CancelToken::new(), None).unwrap();
        result.scan_id = "test-scan".into();
        let state = root.join("state");
        std::fs::create_dir_all(&state).unwrap();
        {
            let mut s = service().lock().unwrap();
            s.data_dir = state.clone();
            s.results.clear();
            s.results.push_front(result);
            s.ledger = Ledger::default();
            s.history.clear();
        }
        let out = delete_entries("test-scan", &[file.to_string_lossy().into_owned()]);
        assert_eq!(out["deletedCount"], 1, "{out}");
        assert!(!file.exists());
        let id = out["taskId"].as_str().unwrap();
        let undo = dispatch("DiskAnalysisService.Undo", vec![json!(id)]).unwrap();
        assert_eq!(undo, json!(true));
        assert!(file.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn disk_scan_result_and_snapshot_diff_contract() {
        let root = std::env::temp_dir().join(format!("cp-disk-service-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::write(root.join("a/data.bin"), vec![1u8; 4096]).unwrap();
        let r =
            diskanalysis::scan(&root, &ScanOptions::default(), &CancelToken::new(), None).unwrap();
        let value = result_json(&r);
        assert_eq!(value["entries"].as_array().unwrap().len(), 1);
        assert!(value["directoryHierarchy"].is_object());
        let a = Snapshot::from_result(&r, "a".into());
        std::fs::write(root.join("a/data.bin"), vec![2u8; 8192]).unwrap();
        let r2 =
            diskanalysis::scan(&root, &ScanOptions::default(), &CancelToken::new(), None).unwrap();
        let b = Snapshot::from_result(&r2, "b".into());
        assert!(diskanalysis::diff_snapshots(&a, &b).is_some());
        std::fs::remove_dir_all(root).unwrap();
    }
}

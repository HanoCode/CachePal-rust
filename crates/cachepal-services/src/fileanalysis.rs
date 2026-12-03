//! 阶段 C 文件分析：大文件、重复文件、安装包与自定义清理规则。

use cachepal_core::clean::{self, CleanOptions, Ledger, Method};
use cachepal_core::diskanalysis::CancelToken;
use cachepal_core::rule::{Kind, PathMode, Registry, Risk};
use cachepal_core::safety::Policy;
use cachepal_core::scan::Candidate;
use cachepal_core::trash::{self, Trash};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub type EmitFn = Arc<dyn Fn(&str, Value) + Send + Sync>;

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
struct LargeScan { roots: Vec<String>, min_bytes: i64, entries: Vec<FileInfo>, skipped: i64 }
#[derive(Debug, Clone)]
struct DupGroup {
    id: String, sha256: String, bytes_per_file: i64, reclaim_bytes: i64,
    shared_hint: String, members: Vec<FileInfo>, policies: Vec<bool>,
}
#[derive(Debug, Clone)]
struct DupScan { locations: Vec<String>, min_bytes: i64, groups: Vec<DupGroup>, files_scanned: i64, skipped: i64 }
#[derive(Debug, Clone)]
struct CustomScan { roots: Vec<String>, rule_names: Vec<String>, files: Vec<FileInfo>, empty_dirs: Vec<String>, missing_roots: i64, truncated: bool }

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
        let data_dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join(".cachepal/fileanalysis");
        let history = ["largefiles", "duplicates", "installer"].into_iter().filter_map(|source| {
            let raw = std::fs::read_to_string(data_dir.join(format!("{source}.json"))).ok()?;
            let value: Vec<Value> = serde_json::from_str(&raw).ok()?;
            Some((source.to_string(), value))
        }).collect();
        let prefs = serde_json::from_str(&std::fs::read_to_string(data_dir.join("custom.json")).unwrap_or_default())
            .unwrap_or_else(|_| json!({"schemaVersion": 1, "includeStandardRules": false, "rules": []}));
        Mutex::new(FileService {
            large: HashMap::new(), duplicates: HashMap::new(), installers: HashMap::new(), custom: HashMap::new(),
            large_cancel: None, dup_cancel: None, emit: None, bin: Arc::new(trash::SystemTrash),
            ledger: Ledger::load(&data_dir.join("undo.json")), history, prefs, data_dir,
        })
    })
}

pub fn set_emit(emit: EmitFn) { if let Ok(mut s) = service().lock() { s.emit = Some(emit); } }
fn home() -> PathBuf { dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")) }
fn task_id(prefix: &str) -> String {
    format!("{prefix}-{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos())
}
fn now() -> String { chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true) }
fn expand(path: &str) -> PathBuf {
    if path == "~" { return home(); }
    if let Some(rest) = path.strip_prefix("~/") { return home().join(rest); }
    PathBuf::from(path)
}
fn strings(args: &[Value], index: usize) -> Vec<String> {
    args.get(index).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}

#[cfg(unix)]
fn inode(meta: &std::fs::Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (meta.dev(), meta.ino())
}
#[cfg(not(unix))]
fn inode(_: &std::fs::Metadata) -> (u64, u64) { (0, 0) }

fn file_info(meta: &std::fs::Metadata, path: &Path) -> FileInfo {
    let modified_ms = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64).unwrap_or(0);
    let modified = chrono::DateTime::from_timestamp_millis(modified_ms).map(|d| d.to_rfc3339()).unwrap_or_default();
    FileInfo {
        path: path.to_string_lossy().into_owned(),
        name: path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        parent: path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        size: meta.len() as i64, modified_ms, modified,
    }
}

fn collect_files(roots: &[String], token: &CancelToken) -> (Vec<FileInfo>, i64, bool) {
    let mut files = Vec::new();
    let mut skipped = 0;
    let mut seen = HashSet::new();
    let mut truncated = false;
    for root in roots {
        if token.is_cancelled() { break; }
        let root = expand(root);
        if !root.exists() { skipped += 1; continue; }
        for entry in walkdir::WalkDir::new(&root).follow_links(false).into_iter() {
            if token.is_cancelled() { break; }
            match entry {
                Ok(e) => {
                    if !e.file_type().is_file() { continue; }
                    let Ok(meta) = e.metadata() else { skipped += 1; continue; };
                    let id = inode(&meta);
                    if id != (0, 0) && !seen.insert(id) { continue; }
                    if files.len() >= 200_000 { truncated = true; break; }
                    files.push(file_info(&meta, e.path()));
                }
                Err(_) => skipped += 1,
            }
        }
    }
    (files, skipped, truncated)
}

fn large_json(task: &str, scan: &LargeScan, min_bytes: i64) -> Value {
    let entries: Vec<_> = scan.entries.iter().filter(|e| e.size >= min_bytes).collect();
    let total: i64 = entries.iter().map(|e| e.size).sum();
    json!({"taskId": task, "roots": scan.roots, "scannedAt": now(), "minBytes": min_bytes,
        "totalBytes": total, "totalCount": entries.len(), "returnedCount": entries.len(), "truncated": false,
        "skippedCount": scan.skipped, "entries": entries.iter().map(|e| json!({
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
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = match std::io::Read::read(&mut input, &mut buffer) { Ok(n) => n, Err(_) => return None };
        if n == 0 { break; }
        hash.update(&buffer[..n]);
    }
    Some(format!("{:x}", hash.finalize()))
}

fn build_duplicates(files: Vec<FileInfo>, min_bytes: i64, skipped: i64, token: &CancelToken,
    locations: &[String], emit: &EmitFn, task: &str) -> DupScan {
    let mut by_size: HashMap<i64, Vec<FileInfo>> = HashMap::new();
    let mut scanned = 0;
    for file in files {
        scanned += 1;
        if file.size >= min_bytes { by_size.entry(file.size).or_default().push(file); }
    }
    let registry = Registry::default();
    let policy = Policy::allow_user_dirs(&home(), &registry, false);
    let mut groups = Vec::new();
    let mut hashed = 0;
    for (_, mut entries) in by_size {
        if entries.len() < 2 || token.is_cancelled() { continue; }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let mut hashes: HashMap<String, Vec<FileInfo>> = HashMap::new();
        for entry in entries {
            hashed += 1;
            if let Some(hash) = hash_file(Path::new(&entry.path)) { hashes.entry(hash).or_default().push(entry.clone()); }
            emit("sysmaint:duplicates:progress", json!({"taskId": task, "stage": "hashing", "currentPath": entry.path,
                "filesScanned": scanned, "hashedFiles": hashed, "bytesScanned": 0, "elapsedMs": 0}));
        }
        for (hash, members) in hashes {
            if members.len() < 2 { continue; }
            let policies: Vec<bool> = members.iter().map(|m| policy.check(Path::new(&m.path)).is_err()).collect();
            let reclaim = members.iter().zip(&policies).filter(|(_, p)| !**p).skip(1).map(|(m, _)| m.size).sum::<i64>();
            groups.push(DupGroup {
                id: format!("dup-{}", groups.len()), sha256: hash, bytes_per_file: members[0].size,
                reclaim_bytes: reclaim, shared_hint: String::new(), members, policies,
            });
        }
    }
    groups.sort_by(|a, b| b.reclaim_bytes.cmp(&a.reclaim_bytes));
    DupScan { locations: locations.to_vec(), min_bytes, groups, files_scanned: scanned, skipped }
}

fn start_large(roots: Vec<String>, min_bytes: i64) -> String {
    start_large_files(roots, min_bytes, None)
}

fn start_large_files(roots: Vec<String>, min_bytes: i64, matched: Option<Vec<FileInfo>>) -> String {
    let task = task_id("large");
    let token = CancelToken::new();
    let (emit, _) = {
        let mut s = service().lock().unwrap();
        if let Some((_, old)) = s.large_cancel.take() { old.cancel(); }
        s.large_cancel = Some((task.clone(), token.clone()));
        (s.emit.clone().unwrap_or_else(|| Arc::new(|_, _| {})), s.data_dir.clone())
    };
    let worker_task = task.clone();
    std::thread::spawn(move || {
        let (mut entries, skipped) = match matched {
            Some(files) => (files, 0),
            None => { let (files, skipped, _) = collect_files(&roots, &token); (files, skipped) }
        };
        entries.retain(|e| e.size >= min_bytes);
        entries.sort_by(|a, b| b.size.cmp(&a.size).then(a.path.cmp(&b.path)));
        emit("sysmaint:largefiles:progress", json!({"taskId": worker_task, "stage": "analyzing", "filesScanned": entries.len(), "bytesScanned": 0, "elapsedMs": 0}));
        let scan = LargeScan { roots: roots.clone(), min_bytes, entries, skipped };
        let value = large_json(&worker_task, &scan, min_bytes);
        let mut s = service().lock().unwrap();
        s.large.insert(worker_task.clone(), scan);
        if s.large.len() > 8 { if let Some(old) = s.large.keys().min().cloned() { s.large.remove(&old); } }
        if s.large_cancel.as_ref().is_some_and(|(id, _)| id == &worker_task) { s.large_cancel = None; }
        drop(s);
        emit("sysmaint:largefiles:done", value);
    });
    task
}

fn start_duplicates(locations: Vec<String>, min_bytes: i64) -> String {
    start_duplicate_files(locations, min_bytes, None)
}

fn start_duplicate_files(locations: Vec<String>, min_bytes: i64, matched: Option<Vec<FileInfo>>) -> String {
    let task = task_id("duplicates");
    let token = CancelToken::new();
    let emit = { let mut s = service().lock().unwrap(); if let Some((_, old)) = s.dup_cancel.take() { old.cancel(); }
        s.dup_cancel = Some((task.clone(), token.clone())); s.emit.clone().unwrap_or_else(|| Arc::new(|_, _| {})) };
    let worker_task = task.clone();
    std::thread::spawn(move || {
        emit("sysmaint:duplicates:progress", json!({"taskId": worker_task, "stage": "analyzing", "currentPath": "", "filesScanned": 0, "bytesScanned": 0, "elapsedMs": 0}));
        let (files, skipped) = match matched {
            Some(files) => (files, 0),
            None => { let (files, skipped, _) = collect_files(&locations, &token); (files, skipped) }
        };
        let scan = build_duplicates(files, min_bytes, skipped, &token, &locations, &emit, &worker_task);
        let value = dup_json(&worker_task, &scan, 0, 100);
        let mut s = service().lock().unwrap();
        s.duplicates.insert(worker_task.clone(), scan);
        if s.duplicates.len() > 8 { if let Some(old) = s.duplicates.keys().min().cloned() { s.duplicates.remove(&old); } }
        if s.dup_cancel.as_ref().is_some_and(|(id, _)| id == &worker_task) { s.dup_cancel = None; }
        drop(s);
        emit("sysmaint:duplicates:done", value);
    });
    task
}

fn installer_ext(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.')?.1;
    match ext {
        "dmg" => Some("dmg"), "pkg" => Some("pkg"), "mpkg" => Some("pkg"),
        "exe" => Some("exe"), "msi" => Some("msi"), "iso" => Some("iso"),
        "deb" => Some("deb"), "rpm" => Some("rpm"), "appimage" => Some("appimage"),
        _ => None,
    }
}

fn scan_installers(roots: &[String]) -> Value {
    let roots = if roots.is_empty() { vec![home().join("Downloads").to_string_lossy().into_owned(), home().join("Desktop").to_string_lossy().into_owned()] } else { roots.to_vec() };
    let token = CancelToken::new();
    let (files, _, _) = collect_files(&roots, &token);
    let items: Vec<FileInfo> = files.into_iter().filter(|f| installer_ext(&f.name).is_some()).collect();
    let total: i64 = items.iter().map(|f| f.size).sum();
    let task = task_id("installer");
    {
        let mut s = service().lock().unwrap();
        s.installers.insert(task.clone(), items.clone());
        if s.installers.len() > 8 { if let Some(old) = s.installers.keys().min().cloned() { s.installers.remove(&old); } }
    }
    json!({"taskId": task, "roots": roots, "scannedAt": now(), "totalBytes": total,
        "items": items.iter().map(|f| json!({"name": f.name, "path": f.path, "size": f.size, "modified": f.modified,
            "source": f.parent, "kind": installer_ext(&f.name).unwrap_or("")})).collect::<Vec<_>>()})
}

fn rule_matches(rule: &Value, file: &FileInfo) -> bool {
    let roots = rule.get("roots").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>()).unwrap_or_default();
    if !roots.iter().any(|r| {
        let root = expand(r);
        Path::new(&file.path).strip_prefix(&root).is_ok()
    }) { return false; }
    let min = rule.get("minimumMB").and_then(Value::as_f64).unwrap_or(0.0).max(0.0) * 1024.0 * 1024.0;
    let max = rule.get("maximumMB").and_then(Value::as_f64).unwrap_or(-1.0) * 1024.0 * 1024.0;
    if (file.size as f64) < min || (max >= 0.0 && (file.size as f64) > max) { return false; }
    if let Some(patterns) = rule.get("namePatterns").and_then(Value::as_array) {
        if !patterns.is_empty() && !patterns.iter().filter_map(Value::as_str).any(|p| {
            glob::Pattern::new(p).map(|g| g.matches(&file.name)).unwrap_or(false)
        }) { return false; }
    }
    let days = rule.get("modifiedDays").and_then(Value::as_i64).unwrap_or(0).max(0);
    match rule.get("modifiedMode").and_then(Value::as_str).unwrap_or("any") {
        "before" if days > 0 && file.modified_ms > (chrono::Utc::now() - chrono::Duration::days(days)).timestamp_millis() => return false,
        "after" if days > 0 && file.modified_ms < (chrono::Utc::now() - chrono::Duration::days(days)).timestamp_millis() => return false,
        _ => {}
    }
    true
}

fn prepare_custom(prefs: &Value) -> Value {
    let rules = prefs.get("rules").and_then(Value::as_array).cloned().unwrap_or_default();
    let roots: Vec<String> = rules.iter().filter_map(|r| r.get("roots")).filter_map(Value::as_array).flatten()
        .filter_map(Value::as_str).map(str::to_string).collect();
    let mut files = Vec::new();
    let mut empty_dirs = Vec::new();
    let mut seen = HashSet::new();
    let mut truncated = false;
    let mut missing = 0;
    for rule in &rules {
        let recursive = rule.get("recursive").and_then(Value::as_bool).unwrap_or(true);
        let remove_empty = rule.get("removeEmptyDirectories").and_then(Value::as_bool).unwrap_or(false);
        let same_fs = rule.get("sameFilesystem").and_then(Value::as_bool).unwrap_or(false);
        let rule_roots = rule.get("roots").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>()).unwrap_or_default();
        for root_name in rule_roots {
            let root = expand(root_name);
            let root_meta = match std::fs::symlink_metadata(&root) {
                Ok(meta) if meta.is_dir() => meta,
                _ => { missing += 1; continue; }
            };
            let root_id = inode(&root_meta);
            let walker = if recursive {
                walkdir::WalkDir::new(&root).follow_links(false).same_file_system(same_fs)
            } else {
                walkdir::WalkDir::new(&root).follow_links(false).max_depth(1).same_file_system(same_fs)
            };
            let mut dirs: Vec<(PathBuf, bool)> = Vec::new();
            for entry in walker {
                let entry = match entry { Ok(e) => e, Err(_) => continue };
                if same_fs && entry.path() != root {
                    if let Ok(meta) = std::fs::symlink_metadata(entry.path()) {
                        if inode(&meta).0 != root_id.0 { continue; }
                    }
                }
                if entry.file_type().is_dir() {
                    dirs.push((entry.path().to_path_buf(), entry.depth() > 0));
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue; };
                if !meta.is_file() || files.len() >= 200_000 { if files.len() >= 200_000 { truncated = true; } continue; }
                let file = file_info(&meta, entry.path());
                if rule_matches(rule, &file) && seen.insert(file.path.clone()) { files.push(file); }
            }
            if remove_empty {
                dirs.sort_by_key(|(path, _)| std::cmp::Reverse(path.components().count()));
                for (dir, below_root) in dirs {
                    if !below_root { continue; }
                    if std::fs::read_dir(&dir).is_ok_and(|mut entries| entries.next().is_none())
                        && empty_dirs.len() < 200_000 { empty_dirs.push(dir.to_string_lossy().into_owned()); }
                }
            }
        }
    }
    let scan_id = task_id("custom");
    let rule_names: Vec<String> = rules.iter().filter_map(|r| r.get("name")).filter_map(Value::as_str).map(str::to_string).collect();
    {
        let mut s = service().lock().unwrap();
        s.custom.insert(scan_id.clone(), CustomScan { roots: roots.clone(), rule_names: rule_names.clone(), files: files.clone(), empty_dirs: empty_dirs.clone(), missing_roots: missing, truncated });
        if s.custom.len() > 8 { if let Some(old) = s.custom.keys().min().cloned() { s.custom.remove(&old); } }
    }
    json!({"scanId": scan_id, "fileCount": files.len(), "bytesCount": files.iter().map(|f| f.size).sum::<i64>(),
        "emptyDirCount": empty_dirs.len(), "missingRoots": missing, "truncated": truncated, "roots": roots, "ruleNames": rule_names})
}

fn delete_files(source: &str, scan_id: &str, paths: &[String], keep_one: bool) -> Value {
    let task = task_id(source);
    let mut s = service().lock().unwrap();
    let known: HashMap<String, FileInfo> = match source {
        "largefiles" => s.large.get(scan_id).map(|x| x.entries.iter().map(|f| (f.path.clone(), f.clone())).collect()).unwrap_or_default(),
        "duplicates" => s.duplicates.get(scan_id).map(|x| x.groups.iter().flat_map(|g| g.members.clone()).map(|f| (f.path.clone(), f)).collect()).unwrap_or_default(),
        "installer" => s.installers.get(scan_id).map(|x| x.iter().map(|f| (f.path.clone(), f.clone())).collect()).unwrap_or_default(),
        _ => HashMap::new(),
    };
    if known.is_empty() { return json!({"taskId": task, "deletedCount": 0, "skippedCount": 0, "failedCount": 1, "reclaimed": 0, "undoable": false,
        "items": [{"path": "", "status": "failed", "note": "扫描会话已失效，请重新扫描"}]}); }
    let registry = Registry::default();
    let policy = Policy::allow_user_dirs(&home(), &registry, false);
    let selected: HashSet<&str> = paths.iter().map(String::as_str).collect();
    let mut candidates = Vec::new();
    let mut items = Vec::new();
    let mut skipped = 0;
    let mut seen = HashSet::new();
    if keep_one {
        if let Some(scan) = s.duplicates.get(scan_id) {
            for group in &scan.groups {
                let chosen: Vec<_> = group.members.iter().filter(|m| selected.contains(m.path.as_str())).collect();
                if chosen.len() == group.members.len() && !chosen.is_empty() {
                    skipped += 1;
                    items.push(json!({"path": chosen[0].path, "status": "skipped", "note": "每组至少保留一个文件"}));
                }
            }
        }
    }
    for path in paths {
        if !seen.insert(path) { continue; }
        let Some(file) = known.get(path) else { skipped += 1; items.push(json!({"path": path, "status": "skipped", "note": "路径不在扫描结果中"})); continue; };
        if keep_one && s.duplicates.get(scan_id).is_some_and(|scan| scan.groups.iter().any(|g| g.members.len() > 1
            && g.members.iter().all(|m| selected.contains(m.path.as_str())) && g.members[0].path == *path)) { continue; }
        let p = Path::new(&file.path);
        let Ok(meta) = std::fs::symlink_metadata(p) else { skipped += 1; items.push(json!({"path": path, "status": "skipped", "note": "文件已不存在"})); continue; };
        let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
        if policy.check(p).is_err() || meta.len() as i64 != file.size || modified != file.modified_ms {
            skipped += 1; items.push(json!({"path": path, "status": "skipped", "note": "文件受保护或已变化"})); continue;
        }
        candidates.push(Candidate {
            rule_id: format!("{source}:{}", file.name), name: file.name.clone(), risk: Risk::Confirm, kind: Kind::Cache,
            category: "other".into(), vendor: String::new(), paths: vec![file.path.clone()], execute_paths: vec![file.path.clone()],
            path_mode: PathMode::Whole, command: Vec::new(), size_bytes: file.size, item_count: 1, regenerable: false,
            impact: String::new(), impact_warning: String::new(), selectable: true, selected: true, needs_review: true,
            path_sizes: Vec::new(), guide: Vec::new(), no_path_delete: false, min_age_days: 0,
        });
    }
    let options = CleanOptions { confirm_measure_only: true, ..Default::default() };
    let outcomes = clean::execute(&candidates, &options, Method::Trash, false, &policy, s.bin.as_ref());
    let mut deleted = 0; let mut failed = 0; let mut reclaimed = 0;
    for (c, o) in candidates.iter().zip(&outcomes) {
        if let Some(skip) = o.skipped.first() { failed += 1; items.push(json!({"path": c.paths[0], "status": "failed", "note": skip.reason})); }
        else if !o.moved.is_empty() { deleted += 1; reclaimed += o.freed_bytes; items.push(json!({"path": c.paths[0], "status": "deleted"})); }
    }
    let undoable = outcomes.iter().any(|o| !o.moved.is_empty());
    if undoable {
        s.ledger.record(&task, Method::Trash, outcomes);
        let _ = s.ledger.save(&s.data_dir.join("undo.json"));
        let record = json!({"id": task, "startedAt": now(), "reclaimedBytes": reclaimed, "deletedCount": deleted,
            "skippedCount": skipped, "failedCount": failed, "method": "trash", "results": [], "undoable": true, "source": source});
        s.history.entry(source.to_string()).or_default().insert(0, record);
        let _ = std::fs::write(s.data_dir.join(format!("{source}.json")), serde_json::to_vec_pretty(s.history.get(source).unwrap()).unwrap_or_default());
    }
    json!({"taskId": task, "deletedCount": deleted, "skippedCount": skipped, "failedCount": failed, "reclaimed": reclaimed, "undoable": undoable, "items": items})
}

fn undo(source: &str, id: &str) -> Value {
    let mut s = service().lock().unwrap();
    let Some(entry) = s.ledger.runs.remove(id) else { return json!(false); };
    let ok = clean::undo(&entry.results, s.bin.as_ref()).is_empty();
    if ok {
        let _ = s.ledger.save(&s.data_dir.join("undo.json"));
        let path = s.data_dir.join(format!("{source}.json"));
        if let Some(history) = s.history.get_mut(source) {
            for h in history.iter_mut() { if h["id"] == id { h["undoable"] = json!(false); } }
            let _ = std::fs::write(path, serde_json::to_vec_pretty(history).unwrap_or_default());
        }
    } else { s.ledger.runs.insert(id.to_string(), entry); }
    json!(ok)
}

pub fn dispatch(call: &str, args: Vec<Value>) -> Option<Value> {
    match call {
        "LargeFilesService.Scan" => {
            let roots = strings(&args, 0);
            let min = args.get(1).and_then(Value::as_i64).unwrap_or(100).max(0).saturating_mul(1024 * 1024);
            Some(json!(start_large(roots, min)))
        }
        "LargeFilesService.ScanCustom" => {
            let scan_id = args.first().and_then(Value::as_str).unwrap_or("");
            let min = args.get(2).and_then(Value::as_i64).unwrap_or(100).max(0).saturating_mul(1024 * 1024);
            let matched = { let s = service().lock().ok()?; s.custom.get(scan_id).map(|scan| (scan.roots.clone(), scan.files.clone())) };
            Some(json!(match matched {
                Some((roots, files)) => start_large_files(roots, min, Some(files)),
                None => String::new(),
            }))
        }
        "LargeFilesService.Filter" => {
            let id = args.first().and_then(Value::as_str).unwrap_or("");
            let min = args.get(1).and_then(Value::as_i64).unwrap_or(100).max(0).saturating_mul(1024 * 1024);
            let s = service().lock().ok()?;
            Some(s.large.get(id).map(|scan| large_json(id, scan, min)).unwrap_or_else(|| json!({"taskId": id, "roots": [], "entries": []})))
        }
        "LargeFilesService.Cancel" => {
            let mut s = service().lock().ok()?;
            Some(json!(if let Some((_, token)) = s.large_cancel.take() { token.cancel(); true } else { false }))
        }
        "LargeFilesService.Delete" => Some(delete_files("largefiles", args.first().and_then(Value::as_str).unwrap_or(""), &strings(&args, 1), false)),
        "LargeFilesService.Undo" => Some(undo("largefiles", args.first().and_then(Value::as_str).unwrap_or(""))),
        "LargeFilesService.History" => { let s = service().lock().ok()?; Some(json!(s.history.get("largefiles").cloned().unwrap_or_default())) }
        "LargeFilesService.ClearHistory" => clear_history("largefiles"),
        "DuplicatesService.Scan" => {
            let roots = strings(&args, 0);
            let min = args.get(1).and_then(Value::as_i64).unwrap_or(100).max(0).saturating_mul(1024);
            Some(json!(start_duplicates(roots, min)))
        }
        "DuplicatesService.ScanCustom" => {
            let scan_id = args.first().and_then(Value::as_str).unwrap_or("");
            let min = args.get(2).and_then(Value::as_i64).unwrap_or(100).max(0).saturating_mul(1024);
            let matched = { let s = service().lock().ok()?; s.custom.get(scan_id).map(|scan| (scan.roots.clone(), scan.files.clone())) };
            Some(json!(match matched {
                Some((roots, files)) => start_duplicate_files(roots, min, Some(files)),
                None => String::new(),
            }))
        }
        "DuplicatesService.GetGroups" => {
            let id = args.first().and_then(Value::as_str).unwrap_or("");
            let offset = args.get(1).and_then(Value::as_i64).unwrap_or(0).max(0) as usize;
            let limit = args.get(2).and_then(Value::as_i64).unwrap_or(100).clamp(1, 500) as usize;
            let s = service().lock().ok()?;
            Some(s.duplicates.get(id).map(|scan| dup_json(id, scan, offset, limit)).unwrap_or_else(|| json!({"taskId": id, "groups": [], "total": 0})))
        }
        "DuplicatesService.Cancel" => { let mut s = service().lock().ok()?; Some(json!(if let Some((_, token)) = s.dup_cancel.take() { token.cancel(); true } else { false })) }
        "DuplicatesService.Delete" => Some(delete_files("duplicates", args.first().and_then(Value::as_str).unwrap_or(""), &strings(&args, 1), true)),
        "DuplicatesService.Undo" => Some(undo("duplicates", args.first().and_then(Value::as_str).unwrap_or(""))),
        "DuplicatesService.History" => { let s = service().lock().ok()?; Some(json!(s.history.get("duplicates").cloned().unwrap_or_default())) }
        "DuplicatesService.ClearHistory" => clear_history("duplicates"),
        "InstallerService.DefaultRoots" => Some(json!([home().join("Downloads").to_string_lossy(), home().join("Desktop").to_string_lossy()])),
        "InstallerService.Scan" => Some(scan_installers(&strings(&args, 0))),
        "InstallerService.Delete" => Some(delete_files("installer", args.first().and_then(Value::as_str).unwrap_or(""), &strings(&args, 1), false)),
        "InstallerService.Undo" => Some(undo("installer", args.first().and_then(Value::as_str).unwrap_or(""))),
        "InstallerService.History" => { let s = service().lock().ok()?; Some(json!(s.history.get("installer").cloned().unwrap_or_default())) }
        "InstallerService.ClearHistory" => clear_history("installer"),
        "InstallerService.Reveal" => Some(json!(crate::disk::dispatch("DiskAnalysisService.Reveal", args).unwrap_or(Value::Null))),
        "CustomCleanupService.LoadPreferences" => { let s = service().lock().ok()?; Some(s.prefs.clone()) }
        "CustomCleanupService.SavePreferences" => {
            let prefs = args.first().cloned().unwrap_or(Value::Null);
            if let Ok(mut s) = service().lock() {
                s.prefs = prefs.clone();
                let _ = std::fs::create_dir_all(&s.data_dir);
                let _ = std::fs::write(s.data_dir.join("custom.json"), serde_json::to_vec_pretty(&prefs).unwrap_or_default());
            }
            Some(Value::Null)
        }
        "CustomCleanupService.PrepareScan" => Some(prepare_custom(args.first().unwrap_or(&Value::Null))),
        "CustomCleanupService.Reveal" => Some(json!(crate::disk::dispatch("DiskAnalysisService.Reveal", args).unwrap_or(Value::Null))),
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
        let id = start_large(vec![root.to_string_lossy().into_owned()], 1024);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let value = loop {
            let s = service().lock().unwrap();
            if let Some(scan) = s.large.get(&id) { break large_json(&id, scan, 1024); }
            assert!(std::time::Instant::now() < deadline);
            drop(s); std::thread::sleep(std::time::Duration::from_millis(10));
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
        std::fs::write(root.join("nested/other.txt"), vec![2u8; 4096]).unwrap();
        let prefs = json!({"rules": [{"name": "logs", "roots": [root.to_string_lossy()],
            "namePatterns": ["*.log"], "minimumMB": 0, "maximumMB": -1, "modifiedMode": "any",
            "modifiedDays": 0, "recursive": true, "sameFilesystem": true, "removeEmptyDirectories": true}]});
        let prepared = prepare_custom(&prefs);
        assert_eq!(prepared["fileCount"], 1);
        assert_eq!(prepared["emptyDirCount"], 1);
        let matched = service().lock().unwrap().custom.get(prepared["scanId"].as_str().unwrap()).unwrap().files.clone();
        let id = start_large_files(prepared["roots"].as_array().unwrap().iter().filter_map(Value::as_str).map(str::to_string).collect(),
            1024, Some(matched));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let value = { let s = service().lock().unwrap(); s.large.get(&id).map(|scan| large_json(&id, scan, 1024)) };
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
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cp-duplicates-delete-test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let a = root.join("a.bin"); let b = root.join("b.bin");
        std::fs::write(&a, b"same-content").unwrap(); std::fs::write(&b, b"same-content").unwrap();
        let emit: EmitFn = Arc::new(|_, _| {});
        let (files, skipped, _) = collect_files(&[root.to_string_lossy().into_owned()], &CancelToken::new());
        let scan = build_duplicates(files, 1, skipped, &CancelToken::new(), &[root.to_string_lossy().into_owned()], &emit, "test");
        let id = task_id("duplicates-test");
        service().lock().unwrap().duplicates.insert(id.clone(), scan);
        let paths = vec![a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned()];
        let result = delete_files("duplicates", &id, &paths, true);
        assert_eq!(result["deletedCount"], 1);
        assert!(a.exists() != b.exists());
        assert!(undo("duplicates", result["taskId"].as_str().unwrap()).as_bool().unwrap());
        assert!(a.exists() && b.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn duplicate_delete_skips_every_member_of_a_group() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cp-duplicates-keep-test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let a = root.join("a.bin"); let b = root.join("b.bin");
        std::fs::write(&a, b"same-content").unwrap(); std::fs::write(&b, b"same-content").unwrap();
        let emit: EmitFn = Arc::new(|_, _| {});
        let (files, skipped, _) = collect_files(&[root.to_string_lossy().into_owned()], &CancelToken::new());
        let scan = build_duplicates(files, 1, skipped, &CancelToken::new(), &[root.to_string_lossy().into_owned()], &emit, "test");
        let id = task_id("duplicates-keep-test");
        service().lock().unwrap().duplicates.insert(id.clone(), scan);
        let result = delete_files("duplicates", &id, &[a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned()], true);
        assert_eq!(result["deletedCount"], 0);
        assert!(a.exists() && b.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn duplicates_hash_real_content() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cp-duplicates-test");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.bin"), b"same-content").unwrap();
        std::fs::write(root.join("b.bin"), b"same-content").unwrap();
        std::fs::write(root.join("c.bin"), b"different!").unwrap();
        let (files, skipped, _) = collect_files(&[root.to_string_lossy().into_owned()], &CancelToken::new());
        let emit: EmitFn = Arc::new(|_, _| {});
        let scan = build_duplicates(files, 1, skipped, &CancelToken::new(), &[root.to_string_lossy().into_owned()], &emit, "test");
        assert_eq!(scan.groups.len(), 1);
        assert_eq!(scan.groups[0].members.len(), 2);
        assert_eq!(scan.groups[0].sha256.len(), 64);
        std::fs::remove_dir_all(root).unwrap();
    }
}

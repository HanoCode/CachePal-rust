//! 清理执行与撤销账本。闸门：risk → confirmations → safety → TOCTOU。
//! 与 Go internal/core/clean 对齐。

use crate::safety::Policy;
use crate::scan::Candidate;
use crate::trash::{Entry, Trash};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// 移入回收站，可撤销。
    Trash,
    /// 永久删除（需显式确认）。
    Permanent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Delete,
    Trash,
    Command,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skip {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanOutcome {
    pub rule_id: String,
    pub action: Action,
    pub dry_run: bool,
    pub paths: Vec<String>,
    pub freed_bytes: i64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub moved: Vec<Entry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<Skip>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CleanOptions {
    #[serde(default)]
    pub confirm_measure_only: bool,
    #[serde(default)]
    pub confirm_sensitive: bool,
    #[serde(default)]
    pub confirm_permanent: bool,
}

/// 清理前闸门。任何一条不通过都拒绝整个候选项。
pub fn gate(
    candidate: &Candidate,
    options: &CleanOptions,
    method: Method,
    policy: &Policy,
) -> Result<(), String> {
    if candidate.no_path_delete {
        return Err("rule forbids path deletion (guide only)".into());
    }
    if !candidate.command.is_empty() {
        return Err("command-based cleanup is not available in the path executor".into());
    }
    if !candidate.selectable {
        return Err(format!(
            "risk {} is structurally non-selectable",
            serde_json::to_string(&candidate.risk).unwrap_or_default()
        ));
    }
    if candidate.risk.needs_second_confirm() && !options.confirm_measure_only {
        return Err("measure_only requires explicit second confirmation".into());
    }
    if candidate.risk == crate::rule::Risk::Sensitive && !options.confirm_sensitive {
        return Err("sensitive item requires explicit confirmation".into());
    }
    if method == Method::Permanent && !options.confirm_permanent {
        return Err("permanent deletion requires explicit confirmation".into());
    }
    for p in candidate.execution_paths() {
        policy.check(&p)?;
        // TOCTOU：删除前再次确认路径身份未变（不存在则跳过，由执行层记录）。
        if let Ok(meta) = std::fs::symlink_metadata(&p)
            && meta.file_type().is_symlink()
        {
            return Err(format!("symlink refused: {}", p.display()));
        }
    }
    Ok(())
}

fn dir_size(path: &Path) -> i64 {
    if path.is_file() {
        return std::fs::metadata(path).map(|m| m.len() as i64).unwrap_or(0);
    }
    let mut total = 0i64;
    if let Ok(rd) = std::fs::read_dir(path) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                total += dir_size(&p);
            } else if let Ok(m) = e.metadata() {
                total += m.len() as i64;
            }
        }
    }
    total
}

/// 执行清理。返回逐项结果；dry_run 时只报告不改动文件系统。
pub fn execute(
    candidates: &[Candidate],
    options: &CleanOptions,
    method: Method,
    dry: bool,
    policy: &Policy,
    bin: &dyn Trash,
) -> Vec<CleanOutcome> {
    let mut out: Vec<CleanOutcome> = Vec::new();
    for c in candidates {
        if let Err(reason) = gate(c, options, method, policy) {
            out.push(CleanOutcome {
                rule_id: c.rule_id.clone(),
                action: Action::Delete,
                dry_run: dry,
                paths: vec![],
                freed_bytes: 0,
                moved: vec![],
                skipped: vec![Skip {
                    path: c.rule_id.clone(),
                    reason,
                }],
            });
            continue;
        }
        let paths = c.execution_paths();
        if let Err(reason) = crate::guard::pre_check(c, policy, &c.hook) {
            out.push(CleanOutcome {
                rule_id: c.rule_id.clone(),
                action: Action::Delete,
                dry_run: dry,
                paths: vec![],
                freed_bytes: 0,
                moved: vec![],
                skipped: vec![Skip {
                    path: c.rule_id.clone(),
                    reason,
                }],
            });
            continue;
        }
        let expected = c.size_bytes;
        if dry {
            out.push(CleanOutcome {
                rule_id: c.rule_id.clone(),
                action: if method == Method::Trash {
                    Action::Trash
                } else {
                    Action::Delete
                },
                dry_run: true,
                paths: paths
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
                freed_bytes: expected,
                moved: vec![],
                skipped: vec![],
            });
            continue;
        }

        let mut moved = Vec::new();
        let mut skipped = Vec::new();
        let mut freed = 0i64;
        let mut verified_paths = Vec::new();
        for (index, path) in paths.iter().enumerate() {
            if let Some(expected) = c.identities.get(index).copied()
                && let Err(reason) = crate::identity::verify(path, expected)
            {
                skipped.push(Skip {
                    path: path.to_string_lossy().into_owned(),
                    reason,
                });
                continue;
            }
            if let Err(reason) = policy.check_execution(path) {
                skipped.push(Skip {
                    path: path.to_string_lossy().into_owned(),
                    reason,
                });
                continue;
            }
            verified_paths.push(path.clone());
        }
        if verified_paths.is_empty() && !paths.is_empty() {
            out.push(CleanOutcome {
                rule_id: c.rule_id.clone(),
                action: Action::Delete,
                dry_run: false,
                paths: vec![],
                freed_bytes: 0,
                moved,
                skipped,
            });
            continue;
        }
        match method {
            Method::Trash => {
                if !bin.available() {
                    out.push(CleanOutcome {
                        rule_id: c.rule_id.clone(),
                        action: Action::Trash,
                        dry_run: false,
                        paths: vec![],
                        freed_bytes: 0,
                        moved: vec![],
                        skipped: vec![Skip {
                            path: c.rule_id.clone(),
                            reason: "trash backend unavailable; refusing hard delete".into(),
                        }],
                    });
                    continue;
                }
                match bin.move_paths(&verified_paths) {
                    Ok(entries) => {
                        for e in &entries {
                            freed += e.size;
                        }
                        moved = entries;
                    }
                    Err(err) => skipped.push(Skip {
                        path: c.rule_id.clone(),
                        reason: err,
                    }),
                }
            }
            Method::Permanent => {
                for p in &verified_paths {
                    let size = dir_size(p);
                    let result = if p.is_dir() {
                        std::fs::remove_dir_all(p)
                    } else {
                        std::fs::remove_file(p)
                    };
                    match result {
                        Ok(()) => freed += size,
                        Err(e) => skipped.push(Skip {
                            path: p.to_string_lossy().into_owned(),
                            reason: e.to_string(),
                        }),
                    }
                }
            }
        }
        let completed_paths: Vec<String> = verified_paths
            .iter()
            .filter(|p| !skipped.iter().any(|s| s.path == p.to_string_lossy()))
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        crate::guard::post_run(c, &completed_paths, &c.hook);
        out.push(CleanOutcome {
            rule_id: c.rule_id.clone(),
            action: if method == Method::Trash {
                Action::Trash
            } else {
                Action::Delete
            },
            dry_run: false,
            paths: paths
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            freed_bytes: freed,
            moved,
            skipped,
        });
    }
    out
}

/// 撤销一次清理：按账本把回收站项移回原位置。
pub fn undo(results: &[CleanOutcome], bin: &dyn Trash) -> Vec<Skip> {
    let mut failures = Vec::new();
    for r in results {
        for e in &r.moved {
            if let Err(reason) = bin.restore(e) {
                failures.push(Skip {
                    path: e.original_path.clone(),
                    reason,
                });
            }
        }
    }
    failures
}

/// 撤销账本条目：持久化到 JSON，供进程重启后 Undo。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub task_id: String,
    pub started_at: String,
    pub method: Method,
    pub results: Vec<CleanOutcome>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Ledger {
    #[serde(default)]
    pub runs: HashMap<String, LedgerEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalStatus {
    Running,
    Completed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    pub rule_id: String,
    pub name: String,
    pub paths: Vec<String>,
    pub moved: Vec<Entry>,
    pub error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Journal {
    pub version: u32,
    pub task_id: String,
    pub started_at: String,
    pub method: Method,
    pub status: JournalStatus,
    pub entries: Vec<JournalEntry>,
}

impl Journal {
    pub fn new(task_id: &str, method: Method, candidates: &[Candidate]) -> Self {
        Self {
            version: 1,
            task_id: task_id.into(),
            started_at: chrono::Utc::now().to_rfc3339(),
            method,
            status: JournalStatus::Running,
            entries: candidates
                .iter()
                .map(|c| JournalEntry {
                    rule_id: c.rule_id.clone(),
                    name: c.name.clone(),
                    paths: c
                        .execution_paths()
                        .iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect(),
                    moved: vec![],
                    error: false,
                })
                .collect(),
        }
    }
    pub fn record_result(&mut self, index: usize, moved: Vec<Entry>, error: bool) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.moved = moved;
            entry.error = error;
        }
    }
    pub fn mark_completed(&mut self) {
        self.status = JournalStatus::Completed;
    }
    pub fn moved_entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().flat_map(|e| e.moved.iter())
    }
}

pub fn save_journal(path: &Path, journal: &Journal) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(
        &tmp,
        serde_json::to_vec_pretty(journal).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(tmp, path).map_err(|e| e.to_string())
}
pub fn load_journal(path: &Path) -> Option<Journal> {
    std::fs::read(path)
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .filter(|j: &Journal| j.version == 1)
}
pub fn discard_journal(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

impl Ledger {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(
            &tmp,
            serde_json::to_string_pretty(self).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    pub fn record(&mut self, task_id: &str, method: Method, results: Vec<CleanOutcome>) {
        let started_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        self.runs.insert(
            task_id.to_string(),
            LedgerEntry {
                task_id: task_id.to_string(),
                started_at,
                method,
                results,
            },
        );
    }

    pub fn remove(&mut self, task_id: &str) -> Option<LedgerEntry> {
        self.runs.remove(task_id)
    }
}

pub fn task_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("task-{nanos}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule::Registry;
    use crate::rule::{Kind, Risk};
    use crate::safety::Policy;
    use crate::trash::Trash;
    use std::path::PathBuf;

    struct FakeTrash;
    impl Trash for FakeTrash {
        fn name(&self) -> &str {
            "fake"
        }
        fn available(&self) -> bool {
            true
        }
        fn move_paths(&self, paths: &[PathBuf]) -> Result<Vec<Entry>, String> {
            Ok(paths
                .iter()
                .map(|p| Entry {
                    original_path: p.to_string_lossy().into_owned(),
                    trashed_name: p.to_string_lossy().into_owned(),
                    size: 1,
                    moved_at: String::new(),
                })
                .collect())
        }
    }

    #[test]
    fn dry_run_does_not_delete() {
        let tmp = std::env::temp_dir().join(format!("cp-clean-dry-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).ok();
        let file = tmp.join("x.bin");
        std::fs::write(&file, b"data").unwrap();
        let c = Candidate {
            rule_id: "x".into(),
            name: "x".into(),
            risk: Risk::Safe,
            kind: Kind::Other,
            category: String::new(),
            vendor: String::new(),
            paths: vec![file.to_string_lossy().into_owned()],
            execute_paths: vec![file.to_string_lossy().into_owned()],
            execution_paths_authoritative: true,
            path_mode: crate::rule::PathMode::Whole,
            command: vec![],
            size_bytes: 4,
            item_count: 1,
            regenerable: true,
            impact: String::new(),
            impact_warning: String::new(),
            selectable: true,
            selected: true,
            needs_review: false,
            path_sizes: vec![],
            guide: vec![],
            no_path_delete: false,
            min_age_days: 0,
            identities: vec![],
            hook: String::new(),
        };
        let policy = Policy::new(&tmp, &Registry::default(), false);
        let results = execute(
            &[c],
            &CleanOptions::default(),
            Method::Trash,
            true,
            &policy,
            &FakeTrash,
        );
        assert_eq!(results.len(), 1);
        assert!(results[0].dry_run);
        assert!(file.exists());
        std::fs::remove_dir_all(&tmp).ok();
    }
}

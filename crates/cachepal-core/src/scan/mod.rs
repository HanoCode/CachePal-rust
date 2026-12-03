//! 真实扫描引擎：遍历规则路径、统计体积/文件数、安全闸门、取消令牌。
//! 与 Go internal/core/scan 对齐；输出 Candidate 供 clean 与 DTO 使用。

use crate::rule::{PathMode, Registry, Risk, Rule};
use crate::safety::{Policy, Verdict};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::SystemTime;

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
}

impl Candidate {
    pub fn execution_paths(&self) -> Vec<PathBuf> {
        let raw = if self.execute_paths.is_empty() {
            &self.paths
        } else {
            &self.execute_paths
        };
        raw.iter().map(PathBuf::from).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathSize {
    pub path: String,
    pub bytes: i64,
    pub count: i64,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanReason {
    PermissionDenied,
    ReadErrors,
    Excluded,
}

impl ScanReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PermissionDenied => "permissionDenied",
            Self::ReadErrors => "readErrors",
            Self::Excluded => "excluded",
        }
    }
}

/// 协作式取消令牌。
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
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

/// 测量一个路径的递归体积；返回 (bytes, count)。
/// 受安全闸门约束：受保护路径、symlink、deny glob 都跳过。
fn measure_path(path: &Path, policy: &Policy) -> Result<(i64, i64, Vec<PathSize>), ScanReason> {
    if policy.check(path).is_err() {
        return Err(ScanReason::Excluded);
    }
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            return Err(ScanReason::PermissionDenied)
        }
        Err(_) => return Err(ScanReason::ReadErrors),
    };
    if meta.file_type().is_symlink() {
        return Err(ScanReason::Excluded);
    }
    if meta.is_file() {
        // recency 与受保护名/扩展名在 judge 中处理。
        let (verdict, _) = policy.judge(path, meta.modified().ok());
        if verdict == Verdict::Denied {
            return Err(ScanReason::Excluded);
        }
        return Ok((meta.len() as i64, 1, vec![]));
    }

    let mut bytes = 0i64;
    let mut count = 0i64;
    let mut sizes = Vec::new();
    let walker = walkdir::WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            let p = e.path();
            // 每一级都过安全闸门；受保护子目录整枝剪掉。
            policy.check(p).is_ok()
        });
    for entry in walker {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                if e.io_error()
                    .map(|x| x.kind() == std::io::ErrorKind::PermissionDenied)
                    .unwrap_or(false)
                {
                    return Err(ScanReason::PermissionDenied);
                }
                return Err(ScanReason::ReadErrors);
            }
        };
        let p = entry.path();
        if p.is_symlink() {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.is_file() {
            let (verdict, _) = policy.judge(p, meta.modified().ok());
            if verdict != Verdict::Denied {
                bytes += meta.len() as i64;
                count += 1;
            }
        } else if meta.is_dir() && p != path {
            count += 1;
        }
    }
    if bytes >= 1024 * 1024 {
        sizes.push(PathSize {
            path: path.to_string_lossy().into_owned(),
            bytes,
            count,
        });
    }
    Ok((bytes, count, sizes))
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
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            keep_recent_days: 30,
            agent_deep_clean: false,
            custom_rules: None,
            min_mb: 0,
        }
    }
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
    let mut plan = Plan::default();
    let mut merged = registry.clone();
    if let Some(custom) = &options.custom_rules {
        merged.merge_from(custom);
    }

    let total = merged.rules.len() as i64;
    let mut done = 0i64;
    let mut files_checked = 0i64;
    let mut bytes_scanned = 0i64;

    for rule in &merged.rules {
        if cancel.is_cancelled() {
            return (Plan::default(), true);
        }
        done += 1;
        if let Some(cb) = progress {
            cb(Progress {
                current: rule.name.clone(),
                done,
                total,
                files_checked,
                bytes_scanned,
            });
        }
        if !rule.applies_to(std::env::consts::OS) {
            continue;
        }
        if rule.needs_opt_in && !options.agent_deep_clean {
            continue;
        }
        // measure_only 在无用户显式选择时只读测量，仍纳入结果但不勾选。
        let mut paths = expand_rule_paths(rule, home);
        if rule.is_command_based() || paths.is_empty() {
            continue;
        }

        let mut size_bytes = 0i64;
        let mut item_count = 0i64;
        let mut path_sizes = Vec::new();
        let mut execute_paths = Vec::new();
        let mut needs_review = false;

        for p in &paths {
            if cancel.is_cancelled() {
                return (Plan::default(), true);
            }
            match measure_path(p, policy) {
                Ok((bytes, count, ps)) => {
                    if bytes < options.min_mb.saturating_mul(1024 * 1024) {
                        continue;
                    }
                    size_bytes += bytes;
                    item_count += count;
                    files_checked += count;
                    bytes_scanned += bytes;
                    path_sizes.extend(ps);
                    // contents 模式：只删除安全子项，保留根目录本身。
                    if rule.effective_mode() == PathMode::Contents && p.is_dir() {
                        if let Ok(rd) = std::fs::read_dir(p) {
                            for entry in rd.flatten() {
                                let child = entry.path();
                                if policy.check(&child).is_ok() {
                                    execute_paths.push(child.to_string_lossy().into_owned());
                                }
                            }
                        }
                    } else {
                        execute_paths.push(p.to_string_lossy().into_owned());
                    }
                    // recency guard：24h 内修改的项不默认勾选。
                    if let Ok(meta) = std::fs::metadata(p) {
                        if let Ok(modified) = meta.modified() {
                            if let Ok(age) = SystemTime::now().duration_since(modified) {
                                if age < crate::safety::RECENCY {
                                    needs_review = true;
                                }
                            }
                        }
                    }
                }
                Err(reason) => {
                    *plan.skipped_counts
                        .entry(reason.as_str().to_string())
                        .or_insert(0) += 1;
                    if plan.skipped.len() < 200 {
                        plan.skipped.push(Skipped {
                            path: p.to_string_lossy().into_owned(),
                            reason: reason.as_str().to_string(),
                        });
                    }
                }
            }
        }

        if size_bytes == 0 {
            continue;
        }
        paths.retain(|p| p.exists());
        // Go 语义：recency 只影响默认勾选，结构性可选性只由 Risk 决定。
        let selectable = rule.risk.selectable();
        let selected = rule.risk.default_selected() && !needs_review && !rule.no_path_delete;
        let candidate = Candidate {
            rule_id: rule.id.clone(),
            name: rule.name.clone(),
            risk: rule.risk,
            kind: rule.effective_kind(),
            category: rule.category.clone(),
            vendor: rule.vendor.clone(),
            paths: paths.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
            execute_paths,
            path_mode: rule.effective_mode(),
            command: rule.command.clone(),
            size_bytes,
            item_count,
            regenerable: rule.regenerable,
            impact: rule.impact.clone(),
            impact_warning: rule.impact_warning.clone(),
            selectable,
            selected,
            needs_review,
            path_sizes,
            guide: rule.guide.clone(),
            no_path_delete: rule.no_path_delete,
            min_age_days: rule.min_age_days,
        };
        plan.measured.push(Measured {
            rule_id: rule.id.clone(),
            name: rule.name.clone(),
            bytes: size_bytes,
            items: item_count,
        });
        if candidate.selected {
            plan.total_bytes += size_bytes;
            plan.total_selected += 1;
        }
        plan.candidates.push(candidate);
    }

    plan.candidates.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    (plan, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_token_works() {
        let token = CancelToken::default();
        assert!(!token.is_cancelled());
        token.cancel();
        assert!(token.is_cancelled());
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
        std::fs::File::open(&cache).unwrap().set_modified(old).unwrap();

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
        assert_eq!(c.execute_paths.len(), 1);

        std::fs::remove_dir_all(&tmp).ok();
    }
}

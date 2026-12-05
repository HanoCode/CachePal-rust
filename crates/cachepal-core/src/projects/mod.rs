//! 按「项目」而不是「规则」重新组织构建缓存，并附上 git 状态。
//!
//! 一个项目一条记录，带它全部的构建缓存与工作树状态，回答「这个仓库现在
//! 能不能清」。verdict 语义刻意保守：缓存本身永远可再生，verdict 判断的是
//! 「用户是否可能正在依赖这份构建状态」。

use crate::gitstate::{self, State};
use crate::rule::Registry;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 项目进入报告的默认门槛，避免列出几十个空项目。
pub const MIN_PROJECT_MB: i64 = 50;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cache {
    #[serde(rename = "ruleId")]
    pub rule_id: String,
    #[serde(rename = "ruleName")]
    pub rule_name: String,
    pub path: String,
    #[serde(rename = "sizeBytes")]
    pub size_bytes: i64,
    #[serde(rename = "itemCount")]
    pub item_count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub root: String,
    pub name: String,
    #[serde(rename = "totalBytes")]
    pub total_bytes: i64,
    pub caches: Vec<Cache>,
    pub git: State,
    /// clean | review | blocked
    pub verdict: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    #[serde(rename = "scannedAt")]
    pub scanned_at: String,
    pub roots: Vec<String>,
    pub projects: Vec<Project>,
    #[serde(rename = "totalBytes")]
    pub total_bytes: i64,
    /// verdict=clean 的项目缓存总量，即「无需确认就能清」的部分。
    #[serde(rename = "safeBytes")]
    pub safe_bytes: i64,
    #[serde(rename = "countsByVerdict")]
    pub counts: BTreeMap<String, i64>,
    /// 无项目时给出提示；为空时不下发该键（对齐 Go 版 omitempty）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentReport {
    pub scanned_at: String,
    pub roots: Vec<String>,
    pub environments: Vec<Environment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub path: String,
    pub kind: String,
    pub size_bytes: i64,
    pub file_count: i64,
    pub last_activity_days_ago: i64,
    pub project_root: Option<String>,
    pub orphaned: bool,
    pub reason: String,
}

/// 发现项目中的 .venv/node_modules；只有找不到项目锚点时才标记 orphaned。
pub fn discover_environments(roots: &[String], max_depth: usize) -> EnvironmentReport {
    let mut out = EnvironmentReport {
        scanned_at: chrono::Utc::now().to_rfc3339(),
        roots: roots.to_vec(),
        environments: Vec::new(),
    };
    for root in roots {
        let walker = walkdir::WalkDir::new(root)
            .follow_links(false)
            .max_depth(max_depth.max(1));
        for entry in walker.into_iter().flatten() {
            if !entry.file_type().is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy();
            if name != ".venv" && name != "node_modules" {
                continue;
            }
            let path = entry.path();
            let (size, count) = measure_dir(path);
            let activity = newest_days(path);
            let project = find_project_root(path);
            let orphaned = project.is_none();
            out.environments.push(Environment {
                path: path.to_string_lossy().into_owned(),
                kind: name.into_owned(),
                size_bytes: size,
                file_count: count,
                last_activity_days_ago: activity,
                project_root: project,
                orphaned,
                reason: if orphaned {
                    "未找到项目锚点（package.json/pyproject.toml/Cargo.toml/.git）".into()
                } else {
                    "存在项目锚点".into()
                },
            });
        }
    }
    out.environments
        .sort_by_key(|e| std::cmp::Reverse(e.size_bytes));
    out
}

fn find_project_root(path: &Path) -> Option<String> {
    let mut cur = path.parent();
    while let Some(dir) = cur {
        if [
            ".git",
            "package.json",
            "pyproject.toml",
            "Cargo.toml",
            "go.mod",
        ]
        .iter()
        .any(|n| dir.join(n).exists())
        {
            return Some(dir.to_string_lossy().into_owned());
        }
        cur = dir.parent();
    }
    None
}

fn newest_days(root: &Path) -> i64 {
    let newest = walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .flatten()
        .filter_map(|e| e.metadata().ok()?.modified().ok())
        .max();
    newest
        .map(|t| {
            std::time::SystemTime::now()
                .duration_since(t)
                .unwrap_or_default()
                .as_secs() as i64
                / 86_400
        })
        .unwrap_or(-1)
}

/// 把 git 状态翻译成清理建议。
pub fn verdict(g: &State) -> (&'static str, String) {
    if !g.error.is_empty() {
        return (
            "blocked",
            format!("cannot determine git state: {}", g.error),
        );
    }
    if !g.is_repo {
        return (
            "review",
            "not a git repository; working-tree state cannot be verified".into(),
        );
    }
    if g.dirty {
        return ("review", g.reason());
    }
    if g.ahead > 0 {
        return ("review", g.reason());
    }
    if g.is_active() {
        return ("review", g.reason());
    }
    ("clean", g.reason())
}

/// 汇总规则里声明的发现根目录，按出现顺序去重。
pub fn default_roots(reg: &Registry, home: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for r in &reg.rules {
        if !r.is_discovered() {
            continue;
        }
        for raw in &r.discover_roots {
            let p = expand_home(raw, home);
            if p.is_empty() || !seen.insert(p.clone()) {
                continue;
            }
            out.push(p);
        }
    }
    out
}

fn expand_home(p: &str, home: &str) -> String {
    if p == "~" {
        return home.to_string();
    }
    if let Some(rest) = p.strip_prefix("~/")
        && !home.is_empty()
    {
        return Path::new(home).join(rest).to_string_lossy().into_owned();
    }
    p.to_string()
}

/// 从「项目/子目录」反推项目根。subdir 可能是多级（如 .next/cache）。
pub fn project_root(dir: &str, subdir: &str) -> String {
    if subdir.is_empty() {
        return dir.to_string();
    }
    let suffix = subdir.replace('\\', "/");
    let needle = format!("/{suffix}");
    match dir.strip_suffix(&needle) {
        Some(trimmed) if !trimmed.is_empty() => trimmed.to_string(),
        _ => dir.to_string(),
    }
}

/// 扫描 roots 下的项目，汇总其构建缓存并读取 git 状态。
pub fn discover(reg: &Registry, roots: &[String], min_mb: i64) -> Report {
    let home = std::env::var("HOME").unwrap_or_default();
    let min_mb = if min_mb <= 0 { MIN_PROJECT_MB } else { min_mb };
    let roots: Vec<String> = if roots.is_empty() {
        default_roots(reg, &home)
    } else {
        roots.to_vec()
    };
    let inspector = gitstate::Inspector::new();
    let mut by_root: BTreeMap<String, Project> = BTreeMap::new();
    let mut seen = std::collections::HashSet::new();
    for r in &reg.rules {
        if !r.is_discovered() {
            continue;
        }
        for raw_root in &r.discover_roots {
            let base = expand_home(raw_root, &home);
            if base.is_empty() {
                continue;
            }
            let subdir = r.discover_subdir.clone();
            for dir in discover_dirs(&base, &r.discover_marker, &subdir, r.discover_depth) {
                let root = project_root(&dir, &subdir);
                if !seen.insert(root.clone()) {
                    continue;
                }
                let (size, count) = measure_dir(Path::new(&dir));
                let entry = by_root.entry(root.clone()).or_insert_with(|| Project {
                    root: root.clone(),
                    name: Path::new(&root)
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| root.clone()),
                    ..Project::default()
                });
                entry.caches.push(Cache {
                    rule_id: r.id.clone(),
                    rule_name: r.name.clone(),
                    path: dir,
                    size_bytes: size,
                    item_count: count,
                });
                entry.total_bytes += size;
            }
        }
    }
    let mut report = Report {
        scanned_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        roots,
        projects: Vec::new(),
        counts: BTreeMap::new(),
        ..Report::default()
    };
    let min_bytes = min_mb << 20;
    let mut projects: Vec<Project> = by_root
        .into_values()
        .filter(|p| p.total_bytes >= min_bytes)
        .collect();
    for p in &mut projects {
        p.caches.sort_by_key(|c| std::cmp::Reverse(c.size_bytes));
        p.git = inspector.inspect(&p.root);
        let (v, reason) = verdict(&p.git);
        p.verdict = v.to_string();
        p.reason = reason;
        report.total_bytes += p.total_bytes;
        *report.counts.entry(p.verdict.clone()).or_default() += 1;
        if p.verdict == "clean" {
            report.safe_bytes += p.total_bytes;
        }
    }
    projects.sort_by_key(|p| std::cmp::Reverse(p.total_bytes));
    report.projects = projects;
    if report.projects.is_empty() {
        report.note =
            "no project caches above the threshold were found; pass --roots or lower --min-mb"
                .into();
    }
    report
}

/// 在 base 下按标记文件/子目录发现候选目录（复用 scan 的共享发现语义）。
fn discover_dirs(base: &str, marker: &str, subdir: &str, depth: i64) -> Vec<String> {
    if marker.is_empty() || subdir.is_empty() {
        return Vec::new();
    }
    let max_depth = if depth > 0 {
        depth as usize
    } else {
        crate::scan::DEFAULT_DISCOVER_DEPTH
    };
    crate::scan::discover_project_dirs(&[PathBuf::from(base)], marker, subdir, max_depth)
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

fn measure_dir(root: &Path) -> (i64, i64) {
    // 对齐 Go 版 scan.MeasurePath：不跟随符号链接（只计链接自身）；
    // 硬链接按 inode 只计一次，避免重复计入可回收空间；目录本身计入条目数。
    let mut size = 0i64;
    let mut count = 0i64;
    let mut seen: std::collections::HashSet<(u64, u64)> = std::collections::HashSet::new();
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if entry.file_type().is_symlink() {
            count += 1;
            continue;
        }
        if meta.is_dir() {
            count += 1;
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // 同一 inode 已计入：大小与条目数都不重复计（对齐 Go 版）。
            if meta.nlink() > 1 && !seen.insert((meta.dev(), meta.ino())) {
                continue;
            }
        }
        size += meta.len() as i64;
        count += 1;
    }
    (size, count)
}

/// 清理项目缓存的判定：blocked 的项目永不清理。
pub fn purgable(p: &Project) -> bool {
    p.verdict != "blocked"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_is_conservative() {
        let blocked = State {
            error: "git missing".into(),
            ..State::default()
        };
        assert_eq!(verdict(&blocked).0, "blocked");
        let not_repo = State::default();
        assert_eq!(verdict(&not_repo).0, "review");
        let dirty = State {
            is_repo: true,
            dirty: true,
            dirty_files: 2,
            ..State::default()
        };
        assert_eq!(verdict(&dirty).0, "review");
        let active = State {
            is_repo: true,
            idle_days: 1,
            ..State::default()
        };
        assert_eq!(verdict(&active).0, "review");
        let clean = State {
            is_repo: true,
            idle_days: 90,
            ..State::default()
        };
        assert_eq!(verdict(&clean).0, "clean");
    }

    #[test]
    fn blocked_projects_are_never_purgable() {
        let p = Project {
            verdict: "blocked".into(),
            ..Project::default()
        };
        assert!(!purgable(&p));
        let review = Project {
            verdict: "review".into(),
            ..Project::default()
        };
        assert!(purgable(&review));
    }

    #[test]
    fn project_root_strips_subdir() {
        assert_eq!(
            project_root("/home/u/proj/.next/cache", ".next/cache"),
            "/home/u/proj"
        );
        assert_eq!(project_root("/home/u/proj", ""), "/home/u/proj");
    }

    #[test]
    fn environment_discovery_marks_unanchored_dirs_orphaned() {
        let dir = tempfile::tempdir().unwrap();
        let orphan = dir.path().join("orphan/.venv");
        std::fs::create_dir_all(&orphan).unwrap();
        std::fs::write(orphan.join("pyvenv.cfg"), "home = python").unwrap();
        let report = discover_environments(&[dir.path().to_string_lossy().into_owned()], 5);
        assert_eq!(report.environments.len(), 1);
        assert!(report.environments[0].orphaned);
    }
}

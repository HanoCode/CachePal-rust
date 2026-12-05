//! 内置规则的静态体检：路径字面前缀是否还存在、规则是否有可执行目标、
//! 结构性错误（重复 id / 缺 impact / exclude 覆盖全部 / 命令型规则缺命令）。
//!
//! 两个关键判断，避免把「正常」误报成「坏了」：
//!  1. 跨平台路径：一条规则常同时声明 macOS / Windows / Linux 三套路径，
//!     因此先按路径形态推断平台；
//!  2. 「工具没装」与「工具装了但路径没了」是两件事：前者是 info，后者才是
//!     规则腐烂的信号（warn）——判据是最近一个存在的祖先目录是否具体。

use crate::rule::{Registry, Rule};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const ERROR: &str = "error";
pub const WARN: &str = "warn";
pub const INFO: &str = "info";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Issue {
    #[serde(rename = "ruleId")]
    pub rule_id: String,
    #[serde(rename = "ruleName", skip_serializing_if = "String::is_empty")]
    pub rule_name: String,
    pub severity: String,
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub anchor: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Result {
    pub goos: String,
    pub home: String,
    pub total: usize,
    pub applicable: usize,
    #[serde(rename = "withTargets")]
    pub with_targets: usize,
    #[serde(rename = "withoutTargets")]
    pub without_targets: usize,
    pub issues: Vec<Issue>,
    #[serde(rename = "countsBySeverity")]
    pub counts: std::collections::BTreeMap<String, usize>,
    #[serde(rename = "countsByCode")]
    pub by_code: std::collections::BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl Result {
    fn add(&mut self, issue: Issue) {
        *self.counts.entry(issue.severity.clone()).or_default() += 1;
        *self.by_code.entry(issue.code.clone()).or_default() += 1;
        self.issues.push(issue);
    }
}

fn issue(rule: &Rule, severity: &str, code: &str, message: String) -> Issue {
    Issue {
        rule_id: rule.id.clone(),
        rule_name: rule.name.clone(),
        severity: severity.into(),
        code: code.into(),
        message,
        path: String::new(),
        anchor: String::new(),
    }
}

/// 体检整个注册表。`goos` 为空时按当前平台推断。
pub fn run(registry: &Registry, home: impl AsRef<Path>, goos: &str) -> Result {
    let home = home.as_ref().to_path_buf();
    let goos = if goos.is_empty() {
        platform_name()
    } else {
        goos
    };
    let mut out = Result {
        goos: goos.into(),
        home: home.display().to_string(),
        total: registry.rules.len(),
        applicable: 0,
        with_targets: 0,
        without_targets: 0,
        issues: Vec::new(),
        counts: Default::default(),
        by_code: Default::default(),
        note: String::new(),
    };
    let mut seen = std::collections::HashSet::new();
    for rule in &registry.rules {
        if !seen.insert(rule.id.clone()) {
            out.add(issue(
                rule,
                ERROR,
                "duplicateId",
                "rule id is declared more than once; only the first one is reachable".into(),
            ));
        }
        if !rule.applies_to(goos) {
            out.add(issue(
                rule,
                INFO,
                "otherPlatform",
                format!("rule does not apply on {goos}"),
            ));
            continue;
        }
        out.applicable += 1;
        if rule.impact.trim().is_empty() {
            out.add(issue(
                rule,
                WARN,
                "noImpact",
                "impact is empty; the UI shows no explanation for what deletion costs".into(),
            ));
        }
        if check_targets(&mut out, rule, &home, goos) {
            out.with_targets += 1;
        } else {
            out.without_targets += 1;
        }
    }
    if out.by_code.get("pathGone").copied().unwrap_or(0) > 0 {
        out.note = "pathGone means the tool directory still exists but the cache path is gone: the tool likely changed its layout and the rule needs updating".into();
    } else if out.without_targets > 0 {
        out.note = "withoutTargets usually means the tool is not installed on this machine, not that the rule is wrong".into();
    }
    out
}

/// 当前平台标识（对齐 Go 的 runtime.GOOS：macOS 上是 "darwin"）。
pub fn platform_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

/// 检查一条规则是否有现存目标，并记录路径级问题。
fn check_targets(res: &mut Result, rule: &Rule, home: &Path, goos: &str) -> bool {
    let mut alive = false;
    if rule.is_discovered() {
        alive = check_discover_roots(res, rule, home);
    } else if !rule.paths.is_empty() {
        alive = check_paths(res, rule, home, goos);
    }
    if !rule.command.is_empty() {
        if !crate::executil::exists_in_path(&rule.command[0]) {
            let severity = if !alive && rule.paths.is_empty() && !rule.is_discovered() {
                ERROR
            } else {
                WARN
            };
            res.add(issue(
                rule,
                severity,
                "missingCommand",
                format!("cleanup command is not installed: {}", rule.command[0]),
            ));
        } else if !alive && rule.paths.is_empty() && !rule.is_discovered() {
            alive = true;
        }
    }
    if !rule.is_discovered() && rule.paths.is_empty() && rule.command.is_empty() {
        res.add(issue(
            rule,
            ERROR,
            "noTarget",
            "rule declares no paths, no command and no discover_roots; it can never match anything"
                .into(),
        ));
        return false;
    }
    alive
}

fn check_discover_roots(res: &mut Result, rule: &Rule, home: &Path) -> bool {
    if rule.discover_roots.is_empty() {
        res.add(issue(
            rule,
            ERROR,
            "noTarget",
            "discover rule declares no discover_roots".into(),
        ));
        return false;
    }
    for root in &rule.discover_roots {
        let p = expand_home(root, home);
        if p.is_dir() {
            return true;
        }
    }
    let mut i = issue(
        rule,
        WARN,
        "noDiscoverRoot",
        "none of the discover_roots exist; the rule can never find a project".into(),
    );
    i.path = rule.discover_roots.join(",");
    res.add(i);
    false
}

fn check_paths(res: &mut Result, rule: &Rule, home: &Path, goos: &str) -> bool {
    let mut alive = false;
    for p in &rule.paths {
        let expanded = expand_home(p, home);
        if expanded.as_os_str().is_empty() {
            continue;
        }
        // 跨平台规则：跳过明显属于其它平台的路径。
        let expanded_text = expanded.to_string_lossy().into_owned();
        let plat = path_platform(&expanded_text);
        if !plat.is_empty() && plat != goos {
            continue;
        }
        let prefix = static_prefix(&expanded_text);
        if prefix.as_os_str().is_empty() {
            continue;
        }
        if prefix.exists() {
            alive = true;
            continue;
        }
        let (anchor, specific) = existing_anchor(&prefix, home);
        let mut i = if !specific {
            issue(
                rule,
                INFO,
                "pathMissing",
                "not present on this machine; the tool is probably not installed".into(),
            )
        } else {
            issue(
                rule,
                WARN,
                "pathGone",
                "the tool directory exists but this cache path does not; the tool may have changed its layout".into(),
            )
        };
        i.path = prefix.display().to_string();
        i.anchor = anchor;
        res.add(i);
    }
    alive
}

/// 向上找到最近一个存在的祖先目录，并判断它是否「具体」。
fn existing_anchor(p: &Path, home: &Path) -> (String, bool) {
    let mut dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
    loop {
        if dir.is_dir() {
            return (dir.display().to_string(), is_specific_dir(&dir, home));
        }
        let Some(parent) = dir.parent().map(Path::to_path_buf) else {
            return (String::new(), false);
        };
        if parent == dir {
            return (String::new(), false);
        }
        dir = parent;
    }
}

/// 「存在也不说明任何工具装过」的通用目录。
const GENERIC_CONTAINERS: &[&str] = &[".cache", ".config", ".local", "Caches", "Library"];

fn is_specific_dir(dir: &Path, home: &Path) -> bool {
    let clean = normalize(dir);
    if clean == Path::new("/") || clean == normalize(home) {
        return false;
    }
    // Windows 盘符根。
    let text = clean.to_string_lossy();
    if text.len() == 3
        && text.as_bytes()[1] == b':'
        && (text.as_bytes()[2] == b'\\' || text.as_bytes()[2] == b'/')
    {
        return false;
    }
    let base = clean
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if GENERIC_CONTAINERS.contains(&base.as_str()) {
        return false;
    }
    // 用户目录的父目录（/Users、/home）不算具体。
    if let Some(home_parent) = normalize(home).parent()
        && clean == home_parent
    {
        return false;
    }
    true
}

/// 按路径形态推断它属于哪个平台；无法判断时返回空串。
pub fn path_platform(p: &str) -> &'static str {
    let lower = p.to_ascii_lowercase();
    if lower.contains("appdata")
        || lower.contains("programdata")
        || p.contains('\\')
        || (p.len() > 2
            && p.as_bytes()[1] == b':'
            && (p.as_bytes()[2] == b'\\' || p.as_bytes()[2] == b'/'))
    {
        return "windows";
    }
    if lower.starts_with("~/library")
        || lower.contains("/library/")
        || lower.contains("com.apple")
        || lower.starts_with("/users/")
        || lower.starts_with("/applications/")
        // macOS 的临时目录与 /var 私有视图，必须先于下面的 Linux /var/ 规则判断。
        || lower.starts_with("/var/folders/")
        || lower.starts_with("/private/var/")
    {
        return "darwin";
    }
    if lower.starts_with("/var/")
        || lower.starts_with("/etc/")
        || lower.starts_with("/usr/")
        || lower.starts_with("/home/")
        || lower.starts_with("/opt/")
        || lower.starts_with("/snap/")
        || lower.starts_with("/mnt/")
    {
        return "linux";
    }
    ""
}

/// 截取 glob 模式里第一个通配符之前的字面前缀。
pub fn static_prefix(p: &str) -> PathBuf {
    let idx = p.find(['*', '?', '[']);
    let Some(idx) = idx else {
        return PathBuf::from(p);
    };
    let mut prefix = &p[..idx];
    // 退到最后一个分隔符，避免把半截文件名当目录。
    if let Some(cut) = prefix.rfind(['/', '\\']) {
        prefix = &prefix[..cut];
    }
    PathBuf::from(prefix)
}

fn expand_home(p: &str, home: &Path) -> PathBuf {
    if p == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = p.strip_prefix("~/") {
        return home.join(rest);
    }
    PathBuf::from(p)
}

/// 规范化路径（去掉 `.` / `..` 与多余分隔符）。
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule::{Rule, builtin_registry};

    fn rule_with_paths(paths: &[&str]) -> Rule {
        Rule {
            id: "demo".into(),
            name: "Demo".into(),
            impact: "x".into(),
            paths: paths.iter().map(|s| s.to_string()).collect(),
            ..Rule::default()
        }
    }

    #[test]
    fn path_platform_heuristics() {
        assert_eq!(path_platform("/Users/x/Library/Caches"), "darwin");
        assert_eq!(path_platform("C:\\Users\\x\\AppData"), "windows");
        assert_eq!(path_platform("/home/x/.cache"), "linux");
        assert_eq!(path_platform("~/somewhere"), "");
    }

    #[test]
    fn static_prefix_stops_at_last_separator() {
        assert_eq!(
            static_prefix("/Users/x/Library/Caches/Google/*/Cache"),
            PathBuf::from("/Users/x/Library/Caches/Google")
        );
        assert_eq!(
            static_prefix("/Users/x/plain"),
            PathBuf::from("/Users/x/plain")
        );
    }

    #[test]
    fn missing_paths_are_info_not_warn() {
        let home = std::env::temp_dir().join("cachepal-lint-home");
        std::fs::create_dir_all(&home).unwrap();
        let reg = Registry {
            rules: vec![rule_with_paths(&["~/Library/Caches/does-not-exist-xyz"])],
            ..Registry::default()
        };
        let res = run(&reg, &home, "darwin");
        assert_eq!(res.total, 1);
        assert_eq!(res.applicable, 1);
        assert_eq!(res.without_targets, 1);
        assert!(res.issues.iter().any(|i| i.code == "pathMissing"));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn rule_without_targets_is_error() {
        let reg = Registry {
            rules: vec![Rule {
                id: "empty".into(),
                name: "Empty".into(),
                ..Rule::default()
            }],
            ..Registry::default()
        };
        let res = run(&reg, std::env::temp_dir(), "darwin");
        assert!(res.issues.iter().any(|i| i.code == "noTarget"));
        assert_eq!(res.counts.get("error"), Some(&1));
    }

    #[test]
    fn builtin_registry_lints_without_panicking() {
        let home = std::env::temp_dir();
        let res = run(&builtin_registry(), home, platform_name());
        assert_eq!(res.total, 109);
        assert!(res.applicable > 0);
        assert!(res.issues.len() <= res.total * 4);
    }
}

//! Static diagnostics for declarative cleanup rules.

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

pub fn run(registry: &Registry, home: impl AsRef<Path>, goos: &str) -> Result {
    let home = home.as_ref().to_path_buf();
    let mut out = Result {
        goos: goos.into(),
        home: home.display().to_string(),
        total: registry.rules.len(),
        applicable: 0,
        with_targets: 0,
        without_targets: 0,
        issues: vec![],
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
                "rule id is declared more than once; only the first one is reachable",
                "",
                "",
            ));
        }
        if !rule.applies_to(goos) {
            out.add(issue(
                rule,
                INFO,
                "otherPlatform",
                &format!("rule does not apply on {goos}"),
                "",
                "",
            ));
            continue;
        }
        out.applicable += 1;
        if rule.impact.trim().is_empty() {
            out.add(issue(
                rule,
                WARN,
                "noImpact",
                "impact is empty; the UI shows no explanation for what deletion costs",
                "",
                "",
            ));
        }
        if targets(&mut out, rule, &home, registry) {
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

fn targets(out: &mut Result, rule: &Rule, home: &Path, registry: &Registry) -> bool {
    let mut alive = false;
    if rule.is_discovered() {
        if rule.discover_roots.is_empty() {
            out.add(issue(
                rule,
                ERROR,
                "noTarget",
                "discover rule declares no discover_roots",
                "",
                "",
            ));
        } else if rule.discover_roots.iter().any(|p| expand(p, home).is_dir()) {
            alive = true;
        } else {
            out.add(issue(
                rule,
                WARN,
                "noDiscoverRoot",
                "none of the discover_roots exist; the rule can never find a project",
                &rule.discover_roots.join(","),
                "",
            ));
        }
    } else {
        for raw in &rule.paths {
            let expanded = expand_string(raw, home);
            let prefix = static_prefix(&expanded.to_string_lossy());
            if prefix.as_os_str().is_empty() {
                continue;
            }
            if prefix.exists() {
                alive = true;
            } else if let Some(anchor) = existing_anchor(&prefix, home) {
                out.add(issue(rule, WARN, "pathGone", "the tool directory exists but this cache path does not; the tool may have changed its layout", &prefix.display().to_string(), &anchor.display().to_string()));
            } else {
                out.add(issue(
                    rule,
                    INFO,
                    "pathMissing",
                    "not present on this machine; the tool is probably not installed",
                    &prefix.display().to_string(),
                    "",
                ));
            }
            if protected(&expanded, registry) {
                out.add(issue(
                    rule,
                    WARN,
                    "protectedPath",
                    "path overlaps a protected location; policy will refuse to delete it",
                    raw,
                    "",
                ));
            }
            if rule
                .exclude
                .iter()
                .any(|ex| expand_string(ex, home) == expanded)
            {
                out.add(issue(
                    rule,
                    ERROR,
                    "excludeAll",
                    "exclude pattern equals a path pattern; nothing would ever be cleaned",
                    raw,
                    "",
                ));
            }
        }
    }
    if let Some(command) = rule.command.first() {
        if which(command).is_none() {
            out.add(issue(
                rule,
                if alive { WARN } else { ERROR },
                "missingCommand",
                &format!("cleanup command is not installed: {command}"),
                "",
                "",
            ));
        } else if rule.paths.is_empty() && !rule.is_discovered() {
            alive = true;
        }
    }
    if rule.paths.is_empty() && rule.command.is_empty() && !rule.is_discovered() {
        out.add(issue(
            rule,
            ERROR,
            "noTarget",
            "rule declares no paths, no command and no discover_roots; it can never match anything",
            "",
            "",
        ));
    }
    alive
}

fn issue(
    rule: &Rule,
    severity: &str,
    code: &str,
    message: &str,
    path: &str,
    anchor: &str,
) -> Issue {
    Issue {
        rule_id: rule.id.clone(),
        rule_name: rule.name.clone(),
        severity: severity.into(),
        code: code.into(),
        message: message.into(),
        path: path.into(),
        anchor: anchor.into(),
    }
}
impl Result {
    fn add(&mut self, i: Issue) {
        *self.counts.entry(i.severity.clone()).or_default() += 1;
        *self.by_code.entry(i.code.clone()).or_default() += 1;
        self.issues.push(i);
    }
}
fn expand_string(value: &str, home: &Path) -> PathBuf {
    if value == "~" {
        home.to_path_buf()
    } else if let Some(rest) = value
        .strip_prefix("~/")
        .or_else(|| value.strip_prefix("~\\"))
    {
        home.join(rest)
    } else {
        PathBuf::from(value)
    }
}
fn expand(value: &str, home: &Path) -> PathBuf {
    expand_string(value, home)
}
fn static_prefix(path: &str) -> PathBuf {
    let index = path.find(['*', '?', '[']);
    let prefix = index.map(|i| &path[..i]).unwrap_or(path);
    PathBuf::from(prefix.rsplit_once('/').map(|(p, _)| p).unwrap_or(prefix))
}
fn existing_anchor(path: &Path, home: &Path) -> Option<PathBuf> {
    let mut current = path.parent();
    while let Some(dir) = current {
        if dir.exists() {
            let clean = dir.to_path_buf();
            if clean != home
                && clean.parent() != home.parent()
                && !matches!(
                    clean.file_name().and_then(|x| x.to_str()),
                    Some(".cache" | ".config" | ".local" | "Library" | "Caches")
                )
            {
                return Some(clean);
            }
        }
        current = dir.parent();
    }
    None
}
fn protected(path: &Path, registry: &Registry) -> bool {
    registry
        .protected
        .iter()
        .chain(registry.protected_paths.iter())
        .map(PathBuf::from)
        .any(|p| path == p || path.starts_with(&p))
}
fn which(command: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|p| p.join(command))
            .find(|p| p.is_file())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reports_platform_and_empty_target() {
        let mut r = Registry::default();
        r.rules.push(Rule {
            id: "x".into(),
            name: "X".into(),
            risk: crate::rule::Risk::Safe,
            paths: vec![],
            command: vec![],
            ..Default::default()
        });
        let result = run(&r, "/definitely-missing", "darwin");
        assert_eq!(result.applicable, 1);
        assert!(result.by_code.contains_key("noTarget"));
    }
}

//! Persistent per-rule scan statistics. This ledger is deliberately independent
//! of cleanup decisions and ignores hits for rules outside the scan denominator.

use crate::rule::Registry;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Hit {
    pub name: String,
    pub bytes: i64,
    pub items: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RuleStat {
    #[serde(rename = "ruleId")]
    pub rule_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub scans: u64,
    pub hits: u64,
    #[serde(rename = "hitRate")]
    pub hit_rate: f64,
    pub bytes: i64,
    pub items: i64,
    #[serde(rename = "lastBytes")]
    pub last_bytes: i64,
    #[serde(
        rename = "lastHitAt",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub last_hit_at: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    #[serde(rename = "generatedAt")]
    pub generated_at: String,
    #[serde(rename = "totalScans")]
    pub total_scans: u64,
    pub rules: Vec<RuleStat>,
}

pub fn eligible_ids(registry: &Registry, platform: &str) -> Vec<String> {
    let mut ids = registry
        .rules
        .iter()
        .filter(|r| !r.id.is_empty() && r.applies_to(platform))
        .map(|r| r.id.clone())
        .collect::<Vec<_>>();
    ids.sort();
    ids.dedup();
    ids
}
pub fn load(path: &Path) -> Report {
    std::fs::read(path)
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .map(|mut r: Report| {
            recalculate(&mut r);
            r
        })
        .unwrap_or_default()
}
pub fn record(
    path: &Path,
    at: &str,
    eligible: &[String],
    hits: &std::collections::HashMap<String, Hit>,
) -> std::io::Result<Report> {
    let mut report = load(path);
    report.generated_at = at.into();
    for id in eligible.iter().filter(|id| !id.is_empty()) {
        let stat = report.rules.iter_mut().find(|s| s.rule_id == *id);
        let stat = match stat {
            Some(s) => s,
            None => {
                report.rules.push(RuleStat {
                    rule_id: id.clone(),
                    ..Default::default()
                });
                report.rules.last_mut().unwrap()
            }
        };
        stat.scans += 1;
        if let Some(hit) = hits.get(id).filter(|h| h.bytes > 0 || h.items > 0) {
            stat.hits += 1;
            stat.bytes += hit.bytes;
            stat.items += hit.items;
            stat.last_bytes = hit.bytes;
            stat.last_hit_at = at.into();
            if !hit.name.is_empty() {
                stat.name = hit.name.clone();
            }
        }
    }
    recalculate(&mut report);
    let raw = serde_json::to_vec_pretty(&report).unwrap();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, raw)?;
    std::fs::rename(temp, path)?;
    Ok(report)
}
fn recalculate(report: &mut Report) {
    report.total_scans = report.rules.iter().map(|r| r.scans).max().unwrap_or(0);
    for rule in &mut report.rules {
        rule.hit_rate = if rule.scans == 0 {
            0.0
        } else {
            rule.hits as f64 / rule.scans as f64
        };
    }
    report.rules.sort_by(|a, b| a.rule_id.cmp(&b.rule_id));
}
pub fn default_path(state_dir: &Path) -> PathBuf {
    state_dir.join("rule-stats.json")
}

/// 规则统计的状态目录（默认在用户配置目录下）。
/// 状态目录：优先 `UserConfigDir/CachePal`，失败回退 `~/.cachepal`（对齐 Go 版）。
pub fn state_dir() -> PathBuf {
    dirs::config_dir()
        .map(|d| d.join("CachePal"))
        .unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".cachepal")
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    #[test]
    fn denominator_and_hits_are_stable() {
        let path = std::env::temp_dir().join(format!("cachepal-rule-stats-{}", std::process::id()));
        let ids = vec!["a".into(), "b".into()];
        let mut hits = HashMap::new();
        hits.insert(
            "a".into(),
            Hit {
                name: "A".into(),
                bytes: 10,
                items: 1,
            },
        );
        let report = record(&path, "2026-01-01T00:00:00Z", &ids, &hits).unwrap();
        assert_eq!(report.total_scans, 1);
        assert_eq!(report.rules[0].hits, 1);
        assert_eq!(report.rules[1].hits, 0);
        let _ = std::fs::remove_file(path);
    }
}

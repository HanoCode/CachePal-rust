//! 把「磁盘用了多少」和「CachePal 解释了多少」对上账。
//!
//! 磁盘用了 480G、CachePal 只列出 120G 时，剩下的 360G 在「未归因」里。
//! 承认这一点比假装覆盖全盘更有用——用户能立刻看出清理工具不是磁盘占用的
//! 全部解释。

use crate::rule::Risk;
use crate::scan::Candidate;
use crate::space::Usage;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub key: String,
    pub label: String,
    pub bytes: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub volume: Usage,
    #[serde(rename = "volumeKnown")]
    pub volume_known: bool,
    /// 所有被规则命中的字节（含不可清理项）。
    #[serde(rename = "attributedBytes")]
    pub attributed: i64,
    /// 可勾选的部分，即「现在就能清」的上限。
    #[serde(rename = "reclaimableBytes")]
    pub reclaimable: i64,
    /// 被风险模型锁住的部分（protected / unknown / measure_only）。
    #[serde(rename = "lockedBytes")]
    pub locked: i64,
    /// 已用 - 已归因；可能是负值（扫描期间文件变化），下限归零。
    #[serde(rename = "unattributedBytes")]
    pub unattributed: i64,
    #[serde(rename = "byRisk")]
    pub by_risk: BTreeMap<String, i64>,
    #[serde(rename = "byCategory")]
    pub by_category: BTreeMap<String, i64>,
    pub segments: Vec<Segment>,
    /// 已归因占已用的比例（0-1）；卷未知时为 0。
    pub coverage: f64,
    #[serde(default)]
    pub note: String,
}

/// 用一次扫描的候选与卷容量算出账本。vol_ok=false 时只报已归因部分。
pub fn build(vol: Usage, vol_ok: bool, cands: &[Candidate]) -> Report {
    let mut r = Report {
        volume: vol,
        volume_known: vol_ok,
        by_risk: BTreeMap::new(),
        by_category: BTreeMap::new(),
        ..Report::default()
    };
    for c in cands {
        r.attributed += c.size_bytes;
        *r.by_risk.entry(risk_name(c.risk)).or_default() += c.size_bytes;
        let cat = if c.category.is_empty() {
            "other".to_string()
        } else {
            c.category.clone()
        };
        *r.by_category.entry(cat).or_default() += c.size_bytes;
        if c.selectable && c.risk != Risk::MeasureOnly {
            r.reclaimable += c.size_bytes;
        } else {
            // measure_only 虽然「可选」，但删除需要二次确认（模型权重、共享 blob），
            // 归到受保护侧更接近用户的实际可行动范围。
            r.locked += c.size_bytes;
        }
    }
    if vol_ok && r.volume.used > 0 {
        r.unattributed = (r.volume.used - r.attributed).max(0);
        r.coverage = r.attributed as f64 / r.volume.used as f64;
    }
    if vol_ok {
        r.segments = vec![
            Segment {
                key: "reclaimable".into(),
                label: "可清理".into(),
                bytes: r.reclaimable,
            },
            Segment {
                key: "locked".into(),
                label: "受保护/仅测量".into(),
                bytes: r.locked,
            },
            Segment {
                key: "unattributed".into(),
                label: "未归因".into(),
                bytes: r.unattributed,
            },
        ];
    } else {
        r.segments = vec![
            Segment {
                key: "reclaimable".into(),
                label: "可清理".into(),
                bytes: r.reclaimable,
            },
            Segment {
                key: "locked".into(),
                label: "受保护/仅测量".into(),
                bytes: r.locked,
            },
        ];
        r.note = "volume usage is unavailable on this platform; only attributed bytes are reported"
            .into();
    }
    if vol_ok && r.coverage < 0.05 && r.volume.used > 10 << 30 {
        r.note = format!(
            "CachePal explains only {:.1}% of used space; the rest is OS, apps, media and documents, not cache",
            r.coverage * 100.0
        );
    }
    r
}

fn risk_name(risk: Risk) -> String {
    match risk {
        Risk::Protected => "protected".into(),
        Risk::Sensitive => "sensitive".into(),
        Risk::Regret => "regret".into(),
        Risk::Confirm => "confirm".into(),
        Risk::Safe => "safe".into(),
        Risk::Unknown => "unknown".into(),
        Risk::MeasureOnly => "measure_only".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Candidate 的其余字段用零值填充（core 里 Candidate 未实现 Default）。
    fn candidate_fields() -> Candidate {
        Candidate {
            rule_id: String::new(),
            name: String::new(),
            risk: Risk::Safe,
            kind: crate::rule::Kind::Cache,
            category: String::new(),
            vendor: String::new(),
            paths: Vec::new(),
            execute_paths: Vec::new(),
            execution_paths_authoritative: false,
            path_mode: crate::rule::PathMode::Contents,
            command: Vec::new(),
            size_bytes: 0,
            item_count: 0,
            regenerable: false,
            impact: String::new(),
            impact_warning: String::new(),
            selectable: false,
            selected: false,
            needs_review: false,
            path_sizes: Vec::new(),
            guide: Vec::new(),
            no_path_delete: false,
            min_age_days: 0,
            hook: String::new(),
            identities: Vec::new(),
        }
    }

    fn candidate(risk: Risk, selectable: bool, size: i64) -> Candidate {
        Candidate {
            rule_id: "r".into(),
            name: "n".into(),
            risk,
            category: "cache".into(),
            size_bytes: size,
            selectable,
            selected: false,
            ..candidate_fields()
        }
    }

    #[test]
    fn ledger_splits_reclaimable_and_locked() {
        let cands = vec![
            candidate(Risk::Safe, true, 100),
            candidate(Risk::Protected, false, 50),
            candidate(Risk::MeasureOnly, true, 25),
        ];
        let r = build(
            Usage {
                path: "/".into(),
                total: 1000,
                used: 500,
                free: 500,
            },
            true,
            &cands,
        );
        assert_eq!(r.attributed, 175);
        assert_eq!(r.reclaimable, 100);
        assert_eq!(r.locked, 75);
        assert_eq!(r.unattributed, 325);
        assert!((r.coverage - 0.35).abs() < 1e-9);
        assert_eq!(r.segments.len(), 3);
        assert_eq!(r.segments[0].key, "reclaimable");
    }

    #[test]
    fn unknown_volume_reports_only_attributed() {
        let cands = vec![candidate(Risk::Safe, true, 42)];
        let r = build(Usage::default(), false, &cands);
        assert_eq!(r.segments.len(), 2);
        assert!(!r.note.is_empty());
        assert_eq!(r.coverage, 0.0);
    }
}

//! Resource headroom gate used before scans, cleanup, and between batches.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    #[default]
    Allow,
    Degrade,
    Block,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Scan,
    Clean,
    Batch,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub enabled: bool,
    pub min_free_gb_scan: f64,
    pub min_free_gb_clean: f64,
    pub max_load: f64,
    pub min_mem_gb: f64,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Result {
    pub decision: Decision,
    pub reasons: Vec<String>,
    pub free_gb: f64,
    pub load: f64,
}
#[derive(Debug, Clone, Copy, Default)]
pub struct Snapshot {
    pub load: Option<f64>,
    pub free_bytes: Option<u64>,
    pub logical_cpus: usize,
}

pub fn check(stage: Stage, config: &Config, sample: Snapshot) -> Result {
    if !config.enabled {
        return Result {
            decision: Decision::Allow,
            ..Default::default()
        };
    }
    let mut result = Result {
        decision: Decision::Allow,
        ..Default::default()
    };
    let minimum = if matches!(stage, Stage::Clean | Stage::Batch) {
        config.min_free_gb_clean
    } else {
        config.min_free_gb_scan
    };
    if minimum > 0.0
        && let Some(bytes) = sample.free_bytes
    {
        result.free_gb = bytes as f64 / (1u64 << 30) as f64;
        if result.free_gb < minimum {
            result.reasons.push(format!(
                "磁盘可用 {:.1} GB，低于门禁 {:.0} GB",
                result.free_gb, minimum
            ));
            result.decision = Decision::Block;
        }
    }
    if config.max_load > 0.0
        && let Some(load) = sample.load
    {
        result.load = load;
        if load > config.max_load * 2.0 {
            result
                .reasons
                .push(format!("CPU 负载 {:.1} 过高，已暂停", load));
            result.decision = Decision::Block;
        } else if load > config.max_load {
            result
                .reasons
                .push(format!("CPU 负载 {:.1} 偏高，已降速", load));
            if result.decision == Decision::Allow {
                result.decision = Decision::Degrade;
            }
        }
    }
    result
}
pub fn should_degrade(result: &Result) -> bool {
    result.decision == Decision::Degrade
}
pub fn blocked(result: &Result) -> bool {
    result.decision == Decision::Block
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disabled_allows() {
        let r = check(
            Stage::Scan,
            &Config {
                enabled: false,
                min_free_gb_scan: 100.0,
                min_free_gb_clean: 100.0,
                max_load: 0.1,
                min_mem_gb: 0.0,
            },
            Snapshot::default(),
        );
        assert_eq!(r.decision, Decision::Allow);
    }
    #[test]
    fn high_load_blocks() {
        let c = Config {
            enabled: true,
            min_free_gb_scan: 0.0,
            min_free_gb_clean: 0.0,
            max_load: 1.0,
            min_mem_gb: 0.0,
        };
        assert_eq!(
            check(
                Stage::Scan,
                &c,
                Snapshot {
                    load: Some(2.1),
                    ..Default::default()
                }
            )
            .decision,
            Decision::Block
        );
    }
}

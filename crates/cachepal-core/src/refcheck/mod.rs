//! 引用检查：候选路径是否仍被活跃项目代码/配置引用，还是只出现在历史里。
//!
//! 刻意保守：只检查少量 Kind（worktree / snapshot / version / session），
//! 缓存与日志跳过以保持扫描速度。结果是证据不是结论：Consumer 命中会阻止
//! 删除，其它情况仍由既有安全闸门决定。每项与全局都有预算；超时报告
//! Unknown，绝不静默放行或拒绝。

use crate::rule::Kind;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    #[default]
    None,
    Historical,
    Consumer,
    /// 检查未在预算内完成。
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub file: String,
    pub line: i64,
    /// "consumer" | "historical"
    pub kind: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Result {
    pub verdict: Verdict,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Evidence>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

/// 判断某个 Kind 是否适用引用检查。
pub fn applicable(k: Kind) -> bool {
    matches!(
        k,
        Kind::Worktree | Kind::Snapshot | Kind::Version | Kind::Session
    )
}

/// 历史文件名特征（出现在历史里不算活跃引用）。
fn is_historical_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains(".bak")
        || lower.contains(".old")
        || lower.contains(".orig")
        || lower.contains("~")
        || lower.contains(".history")
}

/// 执行有预算的引用检查。全局预算在一次运行内共享。
pub struct Checker {
    roots: Vec<String>,
    per_item: Duration,
    global: Duration,
    state: Mutex<State>,
}

struct State {
    deadline: Option<Instant>,
    started: bool,
}

impl Checker {
    /// roots 是要搜索的目录（通常是当前项目）。空 roots 时一律返回 None。
    pub fn new(roots: Vec<String>, per_item_ms: u64, global_ms: u64) -> Self {
        let per_item = if per_item_ms == 0 {
            Duration::from_millis(200)
        } else {
            Duration::from_millis(per_item_ms)
        };
        let global = if global_ms == 0 {
            Duration::from_secs(30)
        } else {
            Duration::from_millis(global_ms)
        };
        Self {
            roots,
            per_item,
            global,
            state: Mutex::new(State {
                deadline: None,
                started: false,
            }),
        }
    }

    /// 检查 paths 是否仍被 roots 下的文件引用。
    pub fn check(&self, kind: Kind, paths: &[String]) -> Result {
        if !applicable(kind) || self.roots.is_empty() || paths.is_empty() {
            return Result {
                verdict: Verdict::None,
                ..Result::default()
            };
        }
        let deadline = {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if !st.started {
                st.deadline = Some(Instant::now() + self.global);
                st.started = true;
            }
            st.deadline.unwrap_or_else(|| Instant::now() + self.global)
        };
        if Instant::now() > deadline {
            return Result {
                verdict: Verdict::Unknown,
                ..Result::default()
            };
        }
        let item_deadline = std::cmp::min(deadline, Instant::now() + self.per_item);
        let needles: Vec<String> = paths
            .iter()
            .filter_map(|p| {
                let base = Path::new(p)
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())?;
                if base.chars().count() >= 4 {
                    Some(base)
                } else {
                    None
                }
            })
            .collect();
        if needles.is_empty() {
            return Result {
                verdict: Verdict::None,
                ..Result::default()
            };
        }
        let mut result = Result {
            verdict: Verdict::None,
            ..Result::default()
        };
        'roots: for root in &self.roots {
            for entry in walkdir::WalkDir::new(root)
                .follow_links(false)
                .into_iter()
                .flatten()
            {
                if Instant::now() > item_deadline {
                    result.verdict = Verdict::Unknown;
                    result.truncated = true;
                    break 'roots;
                }
                if !entry.file_type().is_file() {
                    continue;
                }
                let path = entry.path();
                let ext = path
                    .extension()
                    .map(|e| e.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                if matches!(
                    ext.as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "pdf" | "zip" | "gz" | "gguf" | "safetensors"
                ) {
                    continue;
                }
                let historical =
                    is_historical_name(&path.file_name().unwrap_or_default().to_string_lossy());
                let Ok(content) = std::fs::read_to_string(path) else {
                    continue;
                };
                for (idx, line) in content.lines().enumerate() {
                    for needle in &needles {
                        if line.contains(needle.as_str()) {
                            let kind = if historical { "historical" } else { "consumer" };
                            result.evidence.push(Evidence {
                                file: path.to_string_lossy().into_owned(),
                                line: idx as i64 + 1,
                                kind: kind.into(),
                            });
                            if kind == "consumer" {
                                result.verdict = Verdict::Consumer;
                            } else if result.verdict == Verdict::None {
                                result.verdict = Verdict::Historical;
                            }
                            if result.evidence.len() >= 3 {
                                break;
                            }
                        }
                    }
                    if result.evidence.len() >= 3 {
                        break;
                    }
                }
                if result.evidence.len() >= 3 {
                    break;
                }
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-refcheck-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn consumer_hit_blocks() {
        let root = temp_dir("consumer");
        std::fs::write(
            root.join("app.rs"),
            "fn main() { let x = \"target-cache\"; }",
        )
        .unwrap();
        let c = Checker::new(vec![root.to_string_lossy().into_owned()], 500, 2000);
        let r = c.check(Kind::Worktree, &["/somewhere/target-cache".to_string()]);
        assert_eq!(r.verdict, Verdict::Consumer);
        assert!(!r.evidence.is_empty());
        assert_eq!(r.evidence[0].kind, "consumer");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn historical_only_is_not_consumer() {
        let root = temp_dir("historical");
        std::fs::write(root.join("app.rs.bak"), "target-cache").unwrap();
        let c = Checker::new(vec![root.to_string_lossy().into_owned()], 500, 2000);
        let r = c.check(Kind::Worktree, &["/x/target-cache".to_string()]);
        assert_eq!(r.verdict, Verdict::Historical);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cache_kind_is_not_checked() {
        let c = Checker::new(vec!["/tmp".into()], 100, 1000);
        let r = c.check(Kind::Cache, &["/x/target-cache".to_string()]);
        assert_eq!(r.verdict, Verdict::None);
    }

    #[test]
    fn no_roots_disables_checking() {
        let c = Checker::new(Vec::new(), 100, 1000);
        let r = c.check(Kind::Worktree, &["/x/target-cache".to_string()]);
        assert_eq!(r.verdict, Verdict::None);
    }
}

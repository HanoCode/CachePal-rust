//! CachePal 领域内核：只放与 UI、传输层无关的数据结构和安全语义。
//! 与 Go 版 internal/core 对齐：rule / safety / scan / clean / trash。
//! 原则：core 不写 cfg(target_os)，平台差异收敛到 trash 与 services 层。

pub mod aiagent;
pub mod aicost;
pub mod aimodels;
pub mod appcatalog;
pub mod archive;
pub mod attribution;
pub mod audit;
pub mod cache;
pub mod clean;
pub mod contextmenu;
pub mod customcleanup;
pub mod dirindex;
pub mod diskanalysis;
pub mod diskusage;
pub mod elevate;
pub mod executil;
pub mod explain;
pub mod extras;
pub mod fda;
pub mod gate;
pub mod gitstate;
pub mod guard;
pub mod identity;
pub mod mcp_grant;
pub mod openpath;
pub mod procmon;
pub mod projects;
pub mod quarantine;
pub mod refcheck;
pub mod regresidue;
pub mod rule;
pub mod rulelint;
pub mod rulestats;
pub mod rulestore;
pub mod safety;
pub mod scan;
pub mod sessions;
pub mod sessionsync;
pub mod skills;
pub mod snapshot;
pub mod space;
pub mod sysmaint_optimization;
pub mod sysmaint_privacy;
pub mod sysmaint_process;
pub mod sysmaint_refresh;
pub mod sysmaint_slim;
pub mod sysmaint_startup;
pub mod sysmaint_uninstall;
pub mod sysres;
pub mod sysstatus;
pub mod trash;
pub mod update;

use std::fmt;

pub type CoreResult<T> = Result<T, CoreError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    InvalidInput(String),
    Unsupported(&'static str),
    Io(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(msg) => write!(f, "无效输入: {msg}"),
            Self::Unsupported(what) => write!(f, "尚未实现: {what}"),
            Self::Io(msg) => write!(f, "IO 错误: {msg}"),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<std::io::Error> for CoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// 前端唯一的删除风险轴。与 Go services/regenerabilityFor 一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Regenerability {
    Regenerable,
    Redownload,
    Destructive,
}

pub fn regenerability_for(risk: rule::Risk) -> Regenerability {
    match risk {
        rule::Risk::Safe => Regenerability::Regenerable,
        rule::Risk::Sensitive | rule::Risk::Regret => Regenerability::Redownload,
        _ => Regenerability::Destructive,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risk_axis_is_distinct_from_kind_axis() {
        assert_eq!(
            regenerability_for(rule::Risk::Safe),
            Regenerability::Regenerable
        );
        assert_eq!(
            regenerability_for(rule::Risk::Sensitive),
            Regenerability::Redownload
        );
        assert_eq!(
            regenerability_for(rule::Risk::Protected),
            Regenerability::Destructive
        );
    }
}

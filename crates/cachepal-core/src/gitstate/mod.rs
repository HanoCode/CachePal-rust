//! 读取项目目录的 git 状态，回答「删掉构建缓存会不会丢掉正在做的工作」。
//!
//! 只读、只调用 git 查询子命令（`GIT_OPTIONAL_LOCKS=0` 连 index 锁都不取）。
//! git 不可用时返回带 `err` 的状态，由上层决定拒绝还是降级，不静默当作干净。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

/// 单条 git 命令的上限。仓库损坏或网络文件系统上 git 可能长时间不返回。
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(3);
/// 之内有提交的项目视为「活跃」，缓存清理降级为需确认。
pub const ACTIVE_WINDOW_DAYS: i64 = 3;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    /// 该目录位于一个 git 工作树内。
    #[serde(rename = "isRepo")]
    pub is_repo: bool,
    /// 当前分支名（detached 时为 HEAD）。
    #[serde(default)]
    pub branch: String,
    /// 有已跟踪文件被修改但未提交。
    pub dirty: bool,
    /// 未提交的已跟踪文件数。
    #[serde(rename = "dirtyFiles")]
    pub dirty_files: i64,
    /// 领先上游的提交数；没有上游时为 0。
    pub ahead: i64,
    /// 最后一次提交时间（RFC3339），空表示未知。
    #[serde(default, rename = "lastCommit")]
    pub last_commit: String,
    /// 距最后一次提交的天数；-1 表示未知。
    #[serde(rename = "idleDays")]
    pub idle_days: i64,
    /// 非空表示无法判定（git 缺失、目录不可读、命令超时）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
}

impl State {
    /// 项目是否在活跃窗口内（近期有提交）。
    pub fn is_active(&self) -> bool {
        self.idle_days >= 0 && self.idle_days < ACTIVE_WINDOW_DAYS
    }

    /// 是否需要在清理前让用户确认。它判断的是「用户是否可能正在依赖这份
    /// 构建状态」，不是「缓存能否删除」——缓存永远可再生。
    pub fn needs_review(&self) -> bool {
        if !self.error.is_empty() || !self.is_repo {
            return true;
        }
        self.dirty || self.ahead > 0 || self.is_active()
    }

    /// 把状态翻译成一句人话，供 CLI / MCP / UI 直接展示。
    pub fn reason(&self) -> String {
        if !self.error.is_empty() {
            return self.error.clone();
        }
        if !self.is_repo {
            return "not a git repository".into();
        }
        if self.dirty {
            return plural(
                self.dirty_files,
                "tracked file modified but not committed",
                "tracked files modified but not committed",
            );
        }
        if self.ahead > 0 {
            return plural(self.ahead, "unpushed commit", "unpushed commits");
        }
        if self.is_active() {
            return format!("committed within the last {ACTIVE_WINDOW_DAYS} days");
        }
        "no uncommitted or unpushed work".into()
    }
}

fn plural(n: i64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// 在一次清理流程内复用 git 查询结果：同一项目的多个缓存目录只跑一次 git。
pub struct Inspector {
    cache: Mutex<HashMap<String, State>>,
}

impl Default for Inspector {
    fn default() -> Self {
        Self::new()
    }
}

impl Inspector {
    pub fn new() -> Self {
        Self {
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// 返回 dir 所在仓库的状态。dir 可以是项目根，也可以是项目内任意目录。
    pub fn inspect(&self, dir: &str) -> State {
        if let Ok(map) = self.cache.lock()
            && let Some(st) = map.get(dir)
        {
            return st.clone();
        }
        let st = inspect(dir);
        if let Ok(mut map) = self.cache.lock() {
            map.insert(dir.to_string(), st.clone());
        }
        st
    }
}

/// 检查一个目录的 git 状态。
pub fn inspect(dir: &str) -> State {
    let mut st = State {
        idle_days: -1,
        ..State::default()
    };
    if std::fs::metadata(dir).is_err() {
        st.error = format!("cannot access {dir}");
        return st;
    }
    let Some(root) = repo_root(dir) else {
        st.error = "git is unavailable or not a repository".into();
        return st;
    };
    st.is_repo = true;
    if let Ok(out) = run_git(&root, &["rev-parse", "--abbrev-ref", "HEAD"]) {
        st.branch = out;
    }
    // -uno：只看已跟踪文件。未跟踪文件里通常就有刚生成的构建产物，
    // 把它们算成「有未提交改动」会让每个项目都变成 dirty。
    if let Ok(out) = run_git(&root, &["status", "--porcelain=v1", "-uno"]) {
        let dirty_files = count_lines(&out);
        st.dirty_files = dirty_files;
        st.dirty = dirty_files > 0;
    }
    // 没有上游时 rev-list 会失败，这不是错误，只是「无从判断」。
    if let Ok(out) = run_git(&root, &["rev-list", "--count", "@{u}..HEAD"]) {
        st.ahead = out.trim().parse().unwrap_or(0);
    }
    if let Ok(out) = run_git(&root, &["log", "-1", "--format=%cI"]) {
        st.last_commit = out.clone();
        if let Ok(t) = chrono::DateTime::parse_from_rfc3339(out.trim()) {
            let days = (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_days();
            st.idle_days = days.max(0);
        }
    }
    st
}

/// dir 所在仓库的根目录；不是仓库时返回空串。
pub fn repo_root(dir: &str) -> Option<String> {
    let out = run_git(dir, &["rev-parse", "--show-toplevel"]).ok()?;
    if out.trim().is_empty() {
        None
    } else {
        Some(out)
    }
}

/// 执行一条只读 git 命令（固定系统目录解析 git，不读 PATH）。
fn run_git(dir: &str, args: &[&str]) -> Result<String, String> {
    let git = crate::executil::lookup("git")?;
    let mut cmd = std::process::Command::new(git);
    cmd.arg("-C").arg(dir).arg("--no-pager");
    cmd.args(args);
    cmd.env("GIT_OPTIONAL_LOCKS", "0");
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn count_lines(s: &str) -> i64 {
    let s = s.trim();
    if s.is_empty() {
        return 0;
    }
    s.lines().count() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_repo_is_review_needed() {
        let st = State {
            is_repo: false,
            idle_days: -1,
            ..State::default()
        };
        assert!(st.needs_review());
        assert_eq!(st.reason(), "not a git repository");
    }

    #[test]
    fn dirty_or_active_requires_review() {
        let dirty = State {
            is_repo: true,
            dirty: true,
            dirty_files: 1,
            ..State::default()
        };
        assert!(dirty.needs_review());
        assert_eq!(dirty.reason(), "1 tracked file modified but not committed");
        let active = State {
            is_repo: true,
            idle_days: 1,
            ..State::default()
        };
        assert!(active.needs_review());
        let clean = State {
            is_repo: true,
            idle_days: 30,
            ..State::default()
        };
        assert!(!clean.needs_review());
        assert_eq!(clean.reason(), "no uncommitted or unpushed work");
    }

    #[test]
    fn inspect_missing_dir_reports_error() {
        let st = inspect("/definitely/not/here");
        assert!(!st.is_repo);
        assert!(!st.error.is_empty());
        assert!(st.needs_review());
    }

    #[test]
    fn inspector_caches_results() {
        let i = Inspector::new();
        let a = i.inspect("/definitely/not/here");
        let b = i.inspect("/definitely/not/here");
        assert_eq!(a.error, b.error);
    }
}

//! 清理相关的规则 Hook 与进程守卫。
//!
//! Hook 只能拒绝或记录，不能修改候选路径，也不能绕过 safety policy。

use crate::safety::Policy;
use crate::scan::Candidate;
use std::collections::HashMap;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

pub type HookFn = fn(&Candidate, &Policy) -> Result<(), String>;
pub type PostHookFn = fn(&Candidate, &[String]);

#[derive(Clone, Copy)]
struct Hook {
    pre: Option<HookFn>,
    post: Option<PostHookFn>,
}

static HOOKS: OnceLock<Mutex<HashMap<String, Hook>>> = OnceLock::new();
fn hooks() -> &'static Mutex<HashMap<String, Hook>> {
    HOOKS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 注册只有前置检查的 hook，保留旧调用方兼容性。
pub fn register(name: impl Into<String>, hook: HookFn) {
    register_lifecycle(name, Some(hook), None);
}

pub fn register_lifecycle(name: impl Into<String>, pre: Option<HookFn>, post: Option<PostHookFn>) {
    if let Ok(mut map) = hooks().lock() {
        map.insert(name.into(), Hook { pre, post });
    }
}

pub fn unregister(name: &str) {
    if let Ok(mut map) = hooks().lock() {
        map.remove(name);
    }
}

pub fn names() -> Vec<String> {
    let mut out: Vec<String> = hooks()
        .lock()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    out.sort();
    out
}

pub fn pre_check(candidate: &Candidate, policy: &Policy, name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Ok(());
    }
    let hook = hooks().lock().ok().and_then(|m| m.get(name).copied());
    match hook.and_then(|h| h.pre) {
        Some(f) => f(candidate, policy).map_err(|e| format!("hook {name:?} pre-check failed: {e}")),
        None => Ok(()),
    }
}

/// 后置 hook 不影响已完成的清理；调用方可将其结果作为诊断事件记录。
pub fn post_run(candidate: &Candidate, paths: &[String], name: &str) {
    if name.is_empty() {
        return;
    }
    let hook = hooks().lock().ok().and_then(|m| m.get(name).copied());
    if let Some(f) = hook.and_then(|h| h.post) {
        f(candidate, paths);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    Running,
    Stopped,
}

#[derive(Debug, Clone, Default)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub processes: Vec<String>,
    pub rule_ids: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct AgentStatus {
    pub id: String,
    pub name: String,
    pub running: bool,
    pub matched_processes: Vec<String>,
}

#[derive(Debug, Default)]
pub struct AgentRegistry {
    agents: Vec<Agent>,
    states: HashMap<String, AgentState>,
    matched: HashMap<String, Vec<String>>,
}

impl AgentRegistry {
    pub fn with_agents(agents: Vec<Agent>) -> Self {
        Self {
            agents,
            ..Self::default()
        }
    }
    pub fn register(&mut self, agent: Agent) {
        self.agents.retain(|a| a.id != agent.id);
        self.agents.push(agent);
    }
    pub fn check(&self, name: &str) -> bool {
        self.states
            .get(name)
            .copied()
            .unwrap_or(AgentState::Stopped)
            == AgentState::Running
    }
    pub fn start(&mut self, name: impl Into<String>) {
        self.states.insert(name.into(), AgentState::Running);
    }
    pub fn stop(&mut self, name: &str) {
        self.states.insert(name.to_string(), AgentState::Stopped);
        self.matched.remove(name);
    }

    /// 用一次进程名快照更新状态。匹配是大小写不敏感的精确 basename 匹配。
    pub fn refresh(&mut self, process_names: &[String]) -> Vec<AgentStatus> {
        let names: Vec<_> = process_names
            .iter()
            .map(|p| p.to_ascii_lowercase())
            .collect();
        self.agents
            .iter()
            .map(|a| {
                let matched: Vec<_> = a
                    .processes
                    .iter()
                    .filter(|p| names.iter().any(|n| n == &p.to_ascii_lowercase()))
                    .cloned()
                    .collect();
                let running = !matched.is_empty();
                self.states.insert(
                    a.id.clone(),
                    if running {
                        AgentState::Running
                    } else {
                        AgentState::Stopped
                    },
                );
                self.matched.insert(a.id.clone(), matched.clone());
                AgentStatus {
                    id: a.id.clone(),
                    name: a.name.clone(),
                    running,
                    matched_processes: matched,
                }
            })
            .collect()
    }

    /// 运行中的 agent 只否决自己拥有的规则，未知状态 fail-closed。
    pub fn veto(&self, rule_id: &str) -> Result<(), String> {
        for a in &self.agents {
            if a.rule_ids.iter().any(|r| r == rule_id) && self.check(&a.id) {
                let ps = self
                    .matched
                    .get(&a.id)
                    .cloned()
                    .unwrap_or_default()
                    .join(", ");
                return Err(format!(
                    "{} 正在运行（进程 {}），请先退出后再清理",
                    a.name, ps
                ));
            }
        }
        Ok(())
    }

    pub fn statuses(&self) -> Vec<AgentStatus> {
        self.agents
            .iter()
            .map(|a| AgentStatus {
                id: a.id.clone(),
                name: a.name.clone(),
                running: self.check(&a.id),
                matched_processes: self.matched.get(&a.id).cloned().unwrap_or_default(),
            })
            .collect()
    }

    /// 枚举当前系统进程并刷新注册表。命令失败时拒绝放行。
    pub fn check_processes(&mut self) -> Result<Vec<AgentStatus>, String> {
        let output = if cfg!(target_os = "windows") {
            Command::new("tasklist")
                .args(["/FO", "CSV", "/NH"])
                .output()
        } else {
            Command::new("ps").args(["-eo", "comm="]).output()
        }
        .map_err(|e| format!("进程检测失败: {e}"))?;
        if !output.status.success() {
            return Err(format!("进程检测失败: exit {:?}", output.status.code()));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let names: Vec<String> = if cfg!(target_os = "windows") {
            text.lines()
                .filter_map(|line| line.split(',').next())
                .map(|name| {
                    name.trim_matches('"')
                        .trim()
                        .trim_end_matches(".exe")
                        .to_string()
                })
                .collect()
        } else {
            text.lines()
                .filter_map(|line| {
                    std::path::Path::new(line.trim())
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                })
                .collect()
        };
        Ok(self.refresh(&names))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn agent_veto_only_applies_to_owned_rule() {
        let mut r = AgentRegistry::with_agents(vec![Agent {
            id: "codex".into(),
            name: "Codex".into(),
            processes: vec!["codex".into()],
            rule_ids: vec!["codex-cache".into()],
        }]);
        r.refresh(&["CODEX".into()]);
        assert!(r.veto("codex-cache").is_err());
        assert!(r.veto("other-cache").is_ok());
    }
}

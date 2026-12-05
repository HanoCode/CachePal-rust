//! 进程清单与结束进程能力（系统维护模块）。
//!
//! 信息全部来自 ps / lsof，只读；结束仅限当前用户进程，他人进程直接拒绝。
//! 解析失败的字段留空，不整行丢弃；端口查询失败静默跳过。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub pid: i32,
    pub ppid: i32,
    /// ps pcpu 原样。
    pub cpu: f64,
    /// 字节（ps rss KB * 1024）。
    pub rss: i64,
    /// ps etime 原样（如 "3-02:11:45"），展示用。
    #[serde(rename = "startTime")]
    pub start_time: String,
    /// 完整 args，供「如何启动」展示。
    pub command: String,
    /// 属主用户名；空表示未知（未取到不阻塞清单）。
    pub user: String,
    /// 监听端口（去重升序）；端口查询失败时为空，不阻塞清单。
    pub ports: Vec<i32>,
}

impl Info {
    /// 进程名：Command 第一个 token 的 basename。Command 为空时退化为 PID。
    pub fn name(&self) -> String {
        let trimmed = self.command.trim();
        if trimmed.is_empty() {
            return self.pid.to_string();
        }
        let first = trimmed.split(' ').next().unwrap_or("");
        Path::new(first.trim_end_matches(':'))
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| first.to_string())
    }
}

/// 解析一行 ps 输出（user pid ppid pcpu rss etime args）；异常行返回 None。
pub fn parse_ps_line(line: &str) -> Option<Info> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() < 7 {
        return None;
    }
    // ps 的列间空格数量不固定；先取固定前六列，再把剩余部分作为完整命令行。
    let mut command_start = 0usize;
    for part in &parts[..6] {
        let idx = line[command_start..].find(part)?;
        command_start += idx + part.len();
    }
    let command = line[command_start..].trim();
    if command.is_empty() {
        return None;
    }
    let pid: i32 = parts[1].trim().parse().ok()?;
    let ppid: i32 = parts[2].trim().parse().ok()?;
    let cpu: f64 = parts[3].trim().parse().ok()?;
    let rss_kb: i64 = parts[4].trim().parse().ok()?;
    Some(Info {
        user: parts[0].trim().to_string(),
        pid,
        ppid,
        cpu,
        rss: rss_kb * 1024,
        start_time: parts[5].trim().to_string(),
        command: command.to_string(),
        ports: Vec::new(),
    })
}

/// lsof/netstat 输出按 PID 聚合监听端口；去重升序。
pub fn ports_by_pid(out: &str) -> HashMap<i32, Vec<i32>> {
    let mut by_pid: HashMap<i32, Vec<i32>> = HashMap::new();
    for owner in parse_port_owners(out, &[]) {
        let entry = by_pid.entry(owner.pid).or_default();
        if !entry.contains(&owner.port) {
            entry.push(owner.port);
        }
    }
    for v in by_pid.values_mut() {
        v.sort_unstable();
        v.dedup();
    }
    by_pid
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortOwner {
    pub port: i32,
    pub pid: i32,
    pub name: String,
    pub address: String,
}

/// 同时支持 lsof -nP -iTCP -sTCP:LISTEN 与 netstat -ano -p tcp 的输出。
/// allowed 为空切片时返回全部监听端口。
pub fn parse_port_owners(out: &str, allowed: &[i32]) -> Vec<PortOwner> {
    let all = allowed.is_empty();
    let want: std::collections::HashSet<i32> = allowed.iter().copied().collect();
    let mut owners = Vec::new();
    for line in out.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 5 {
            continue;
        }
        let (pid, addr, name);
        if (fields[0] == "TCP" || fields[0] == "TCP6" || fields[0] == "TCPv6")
            && fields[3].to_uppercase().starts_with("LISTEN")
        {
            // netstat: Proto Local Foreign State PID
            let Ok(p) = fields[4].parse::<i32>() else {
                continue;
            };
            pid = p;
            addr = fields[1].to_string();
            name = String::new();
        } else if fields.len() >= 9 && fields[1] != "PID" {
            // lsof: COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME
            let Ok(p) = fields[1].parse::<i32>() else {
                continue;
            };
            pid = p;
            // NAME 列形如 "TCP 127.0.0.1:3000 (LISTEN)"，从后往前找地址。
            addr = fields
                .iter()
                .rev()
                .find(|f| f.contains(':'))
                .map(|s| s.to_string())
                .unwrap_or_default();
            name = fields[0].to_string();
        } else {
            continue;
        }
        let port = port_from_address(&addr);
        if !all && !want.contains(&port) {
            continue;
        }
        owners.push(PortOwner {
            port,
            pid,
            name,
            address: addr,
        });
    }
    owners
}

fn port_from_address(addr: &str) -> i32 {
    let Some(i) = addr.rfind(':') else {
        return 0;
    };
    if i == addr.len() - 1 {
        return 0;
    }
    let mut s = &addr[i + 1..];
    if let Some(j) = s.find([' ', '(', '[']) {
        s = &s[..j];
    }
    s.parse().unwrap_or(0)
}

/// 查询监听端口并聚合到进程清单；失败静默跳过。
pub fn fill_ports(infos: &mut [Info]) {
    let Ok(out) = std::process::Command::new("lsof")
        .args(["-nP", "-iTCP", "-sTCP:LISTEN"])
        .output()
    else {
        return;
    };
    let by_pid = ports_by_pid(&String::from_utf8_lossy(&out.stdout));
    for info in infos.iter_mut() {
        if let Some(ports) = by_pid.get(&info.pid) {
            info.ports = ports.clone();
        }
    }
}

/// 枚举当前可见进程（ps 行解析失败的跳过，不给整批返回错误）。
pub fn list() -> Result<Vec<Info>, String> {
    let out = std::process::Command::new("ps")
        .args(["-axo", "user=,pid=,ppid=,pcpu=,rss=,etime=,args="])
        .output()
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut result: Vec<Info> = text.lines().filter_map(parse_ps_line).collect();
    fill_ports(&mut result);
    Ok(result)
}

/// 当前属主名；取不到时为空，届时 Kill 走保守拒绝路径。
pub fn current_user() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KillOutcome {
    Ok,
    /// 他人进程，直接拒绝。
    Denied,
    /// 进程已退出。
    NotFound,
    /// 系统调用失败（EPERM 等）。
    Failed,
    /// 目标是 CachePal 自身，拒绝。
    OwnCurrent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KillRequest {
    pub pid: i32,
    /// 目标进程的属主（来自清单）。
    pub user: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KillResult {
    pub outcome: KillOutcome,
    pub message: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorPolicy {
    pub enabled: bool,
    pub interval_seconds: u64,
    pub max_cpu_percent: f64,
    pub max_memory_bytes: u64,
    pub explain_only: bool,
}

impl Default for MonitorPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_seconds: 30,
            max_cpu_percent: 90.0,
            max_memory_bytes: 0,
            explain_only: true,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorEvent {
    pub at: String,
    pub kind: String,
    pub pid: i32,
    pub process: String,
    pub explanation: String,
    pub action: String,
}

pub fn monitor_snapshot(policy: &MonitorPolicy) -> serde_json::Value {
    let items = if !policy.enabled {
        Vec::new()
    } else {
        list()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| {
                p.cpu >= policy.max_cpu_percent
                    || (policy.max_memory_bytes > 0 && p.rss >= policy.max_memory_bytes as i64)
            })
            .map(|p| BehaviorEvent {
                at: chrono::Utc::now().to_rfc3339(),
                kind: "resource_threshold".into(),
                pid: p.pid,
                process: p.name(),
                explanation: format!("进程资源使用超过用户设置阈值（CPU {:.1}%）", p.cpu),
                action: "explain_only".into(),
            })
            .collect()
    };
    serde_json::json!({"enabled": policy.enabled, "intervalSeconds": policy.interval_seconds, "explainOnly": policy.explain_only, "events": items})
}

/// 结束一个当前用户进程（先 SIGTERM）。他人/未知属主进程一律拒绝。
pub fn kill_user(req: &KillRequest, current_user: &str) -> KillResult {
    // 保守：属主未知或与当前用户不一致 → 拒绝，不尝试。
    if current_user.is_empty() || req.user.is_empty() || req.user != current_user {
        return KillResult {
            outcome: KillOutcome::Denied,
            message: "仅允许结束当前用户的进程".into(),
        };
    }
    // CachePal 自身保护：结束自己会让托盘与窗口全部消失。
    if req.pid == std::process::id() as i32 {
        return KillResult {
            outcome: KillOutcome::OwnCurrent,
            message: "不能结束 CachePal 自身".into(),
        };
    }
    if req.pid <= 1 {
        return KillResult {
            outcome: KillOutcome::Denied,
            message: "拒绝终止系统进程".into(),
        };
    }
    // kill(2) 的错误分类：ESRCH=不存在，EPERM=无权限。
    let ret = unsafe { libc_kill(req.pid, 15) };
    if ret != 0 {
        let errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        return match errno {
            3 => KillResult {
                outcome: KillOutcome::NotFound,
                message: "进程不存在或已退出".into(),
            },
            1 => KillResult {
                outcome: KillOutcome::Denied,
                message: "没有权限结束该进程".into(),
            },
            _ => KillResult {
                outcome: KillOutcome::Failed,
                message: format!("kill 失败（errno {errno}）"),
            },
        };
    }
    KillResult {
        outcome: KillOutcome::Ok,
        message: format!("已发送 SIGTERM 到 PID {}", req.pid),
    }
}

#[cfg(unix)]
unsafe fn libc_kill(pid: i32, sig: i32) -> i32 {
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    unsafe { kill(pid, sig) }
}
#[cfg(not(unix))]
unsafe fn libc_kill(_pid: i32, _sig: i32) -> i32 {
    -1
}

/// 报告进程名是否命中某个 agent 的进程名单（大小写不敏感精确匹配）。
pub fn agent_match(proc_name: &str, agent_names: &[String]) -> bool {
    let lower = proc_name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    agent_names
        .iter()
        .any(|n| n.trim().to_ascii_lowercase() == lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_name_uses_first_token_basename() {
        let i = Info {
            pid: 42,
            command: "/Applications/Safari.app/Contents/MacOS/Safari --flag".into(),
            ..Info::default()
        };
        assert_eq!(i.name(), "Safari");
        let empty = Info {
            pid: 7,
            ..Info::default()
        };
        assert_eq!(empty.name(), "7");
        let colon = Info {
            pid: 8,
            command: "sshd:".into(),
            ..Info::default()
        };
        assert_eq!(colon.name(), "sshd");
    }

    #[test]
    fn parse_ps_line_skips_header_and_bad_rows() {
        let ok = parse_ps_line("bws   101   1  0.5  2048 3-02:11:45 /usr/sbin/syslogd");
        assert!(ok.is_some());
        let i = ok.unwrap();
        assert_eq!(i.pid, 101);
        assert_eq!(i.ppid, 1);
        assert!((i.cpu - 0.5).abs() < 1e-9);
        assert_eq!(i.rss, 2048 * 1024);
        assert_eq!(i.start_time, "3-02:11:45");
        assert_eq!(i.command, "/usr/sbin/syslogd");
        assert!(parse_ps_line("  USER PID PPID %CPU RSS ELAPSED COMMAND").is_none());
        assert!(parse_ps_line("").is_none());
        assert!(parse_ps_line("bws 101 1 0.5 2048").is_none()); // 列数不足
    }

    #[test]
    fn ports_parse_lsof_and_netstat() {
        let lsof = "COMMAND   PID USER   FD   TYPE DEVICE SIZE/OFF NODE NAME\n\
                    hniaosys 123  bws    12u  IPv4  0x0      0t0  TCP 127.0.0.1:3000 (LISTEN)\n\
                    httpd     456  www    10u  IPv6  0x0      0t0  TCP *:8080 (LISTEN)\n";
        let owners = parse_port_owners(lsof, &[]);
        assert_eq!(owners.len(), 2);
        assert_eq!(owners[0].port, 3000);
        assert_eq!(owners[0].pid, 123);
        let by_pid = ports_by_pid(lsof);
        assert_eq!(by_pid.get(&123).map(Vec::as_slice), Some(&[3000][..]));
        // 端口过滤
        let filtered = parse_port_owners(lsof, &[8080]);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].pid, 456);
        // netstat 形态
        let netstat = "TCP 127.0.0.1:9000 127.0.0.1:5000 LISTEN 789\n";
        let owners2 = parse_port_owners(netstat, &[]);
        assert_eq!(owners2.len(), 1);
        assert_eq!(owners2[0].pid, 789);
        assert_eq!(owners2[0].port, 9000);
    }

    #[test]
    fn kill_denies_non_owner_and_self() {
        let r = kill_user(
            &KillRequest {
                pid: 999,
                user: "other".into(),
            },
            "bws",
        );
        assert_eq!(r.outcome, KillOutcome::Denied);
        let self_pid = std::process::id() as i32;
        let r2 = kill_user(
            &KillRequest {
                pid: self_pid,
                user: "bws".into(),
            },
            "bws",
        );
        assert_eq!(r2.outcome, KillOutcome::OwnCurrent);
        let r3 = kill_user(
            &KillRequest {
                pid: 1,
                user: "bws".into(),
            },
            "bws",
        );
        assert_eq!(r3.outcome, KillOutcome::Denied);
    }

    #[test]
    fn agent_match_is_exact_and_case_insensitive() {
        let agents = vec!["Claude".to_string(), "codex".to_string()];
        assert!(agent_match("claude", &agents));
        assert!(agent_match(" CODEX ", &agents));
        assert!(!agent_match("claude-code", &agents));
        assert!(!agent_match("", &agents));
    }

    #[test]
    fn list_handles_permission_restrictions() {
        // 沙箱/CI 中 `ps` 可能因 EPERM 失败；此时允许空结果，但仍验证
        // 成功路径的每条记录 PID 合法（不把权限问题伪装成解析成功）。
        match list() {
            Ok(procs) => assert!(procs.iter().all(|p| p.pid > 0)),
            Err(e) => assert!(
                e.contains("Operation not permitted") || e.contains("permission"),
                "unexpected list error: {e}"
            ),
        }
    }
}

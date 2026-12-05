//! 只读进程/端口诊断，以及受控的端口进程终止。
//!
//! 与 Go `internal/core/procmon` 一一对应：
//! - 僵尸进程（Z 状态）只能报告父进程，不提供 kill；
//! - 端口扫描只覆盖 DefaultPorts 三个开发端口；
//! - 终止策略（二次确认/PID 复核/agent 白名单）在服务层，本模块只执行。

use serde::{Deserialize, Serialize};

/// 允许诊断与终止的常见本地开发端口。
pub const DEFAULT_PORTS: &[i32] = &[3000, 5173, 8000];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub pid: i32,
    pub ppid: i32,
    pub state: String,
    pub name: String,
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Zombie {
    pub pid: i32,
    pub ppid: i32,
    pub name: String,
    pub parent_name: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PortOwner {
    pub port: i32,
    pub pid: i32,
    pub name: String,
    pub address: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub zombies: Vec<Zombie>,
    pub ports: Vec<PortOwner>,
    pub errors: Vec<String>,
    pub checked_at: String,
}

/// 解析 `ps -axo pid=,ppid=,stat=,command=` 的输出。
pub fn parse_processes(out: &str) -> Vec<Process> {
    let mut procs = Vec::new();
    for line in out.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 4 {
            continue;
        }
        let Ok(pid) = fields[0].parse::<i32>() else {
            continue;
        };
        if pid <= 0 {
            continue;
        }
        let Ok(ppid) = fields[1].parse::<i32>() else {
            continue;
        };
        if ppid < 0 {
            continue;
        }
        let command = fields[3..].join(" ");
        let name = command
            .split_whitespace()
            .next()
            .map(|s| {
                let trimmed = s.trim_matches(|c| c == '"' || c == '\'');
                std::path::Path::new(trimmed)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        procs.push(Process {
            pid,
            ppid,
            state: fields[2].to_string(),
            name,
            command,
        });
    }
    procs
}

/// 解析 Windows `tasklist /FO CSV /NH` 输出。
#[cfg(windows)]
pub fn parse_tasklist(out: &str) -> Vec<Process> {
    let mut procs = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // CSV: "name","pid","session","mem"
        let cols: Vec<String> = line
            .split(',')
            .map(|c| c.trim().trim_matches('"').to_string())
            .collect();
        if cols.len() < 2 {
            continue;
        }
        let Ok(pid) = cols[1].parse::<i32>() else {
            continue;
        };
        if pid <= 0 {
            continue;
        }
        let raw = &cols[0];
        let name = raw
            .strip_suffix(".exe")
            .unwrap_or(raw)
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(raw)
            .to_string();
        procs.push(Process {
            pid,
            ppid: 0,
            state: String::new(),
            name,
            command: raw.clone(),
        });
    }
    procs
}

/// 挑出 Z 状态进程，补父进程名。
pub fn zombies_from(procs: &[Process]) -> Vec<Zombie> {
    let mut by_pid = std::collections::HashMap::new();
    for p in procs {
        by_pid.insert(p.pid, p);
    }
    let mut out = Vec::new();
    for p in procs {
        if !p.state.starts_with('Z') {
            continue;
        }
        let parent = by_pid
            .get(&p.ppid)
            .filter(|pp| !pp.name.is_empty())
            .map(|pp| pp.name.clone())
            .unwrap_or_else(|| "未知".into());
        out.push(Zombie {
            pid: p.pid,
            ppid: p.ppid,
            name: p.name.clone(),
            parent_name: parent,
            note: "僵尸进程已退出，无法直接终止；请重启或等待其父进程回收".into(),
        });
    }
    out
}

/// 从地址末段提取端口（支持 `TCP 127.0.0.1:3000 (LISTEN)` 等）。
pub fn port_from_address(addr: &str) -> i32 {
    let Some(i) = addr.rfind(':') else { return 0 };
    if i == addr.len() - 1 {
        return 0;
    }
    let s = &addr[i + 1..];
    let s = s.find([' ', '(', '[']).map(|j| &s[..j]).unwrap_or(s);
    s.parse().unwrap_or(0)
}

/// 同时支持 lsof 与 netstat 输出。allowed 为空表示不匹配任何端口。
pub fn parse_ports(out: &str, allowed: &[i32]) -> Vec<PortOwner> {
    let want: std::collections::HashSet<i32> = allowed.iter().copied().collect();
    let mut owners = Vec::new();
    for line in out.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 5 {
            continue;
        }
        let (pid, addr, name) = {
            let upper = fields[3].to_ascii_uppercase();
            if matches!(fields[0], "TCP" | "TCP6" | "TCPv6") && upper.starts_with("LISTEN") {
                let Ok(p) = fields[4].parse::<i32>() else {
                    continue;
                };
                (p, fields[1], "")
            } else if fields.len() >= 9 && fields[1] != "PID" {
                let Ok(p) = fields[1].parse::<i32>() else {
                    continue;
                };
                let addr = fields
                    .iter()
                    .rev()
                    .find(|f| f.contains(':'))
                    .copied()
                    .unwrap_or("");
                (p, addr, fields[0])
            } else {
                continue;
            }
        };
        let port = port_from_address(addr);
        if !want.contains(&port) {
            continue;
        }
        owners.push(PortOwner {
            port,
            pid,
            name: name.to_string(),
            address: addr.to_string(),
        });
    }
    owners
}

#[cfg(not(windows))]
fn process_command() -> (&'static str, Vec<&'static str>) {
    ("ps", vec!["-axo", "pid=,ppid=,stat=,command="])
}
#[cfg(windows)]
fn process_command() -> (&'static str, Vec<&'static str>) {
    ("tasklist", vec!["/FO", "CSV", "/NH"])
}
#[cfg(not(windows))]
fn port_command() -> (&'static str, Vec<&'static str>) {
    ("lsof", vec!["-nP", "-iTCP", "-sTCP:LISTEN"])
}
#[cfg(windows)]
fn port_command() -> (&'static str, Vec<&'static str>) {
    ("netstat", vec!["-ano", "-p", "tcp"])
}

fn run(name: &str, args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new(name)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("命令 {name} 执行失败: {}", out.status));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// 采集一次进程与端口状态。子项失败只记 Errors，不影响其他部分。
pub fn snapshot() -> Snapshot {
    let mut out = Snapshot {
        checked_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        ..Default::default()
    };
    let (pcmd, pargs) = process_command();
    let procs = match run(pcmd, &pargs) {
        Ok(text) => {
            #[cfg(not(windows))]
            let parsed = parse_processes(&text);
            #[cfg(windows)]
            let parsed = parse_tasklist(&text);
            parsed
        }
        Err(e) => {
            out.errors.push(format!("进程枚举失败: {e}"));
            Vec::new()
        }
    };
    out.zombies = zombies_from(&procs);
    let (lcmd, largs) = port_command();
    match run(lcmd, &largs) {
        Ok(text) => {
            let mut owners = parse_ports(&text, DEFAULT_PORTS);
            for o in &mut owners {
                if let Some(p) = procs.iter().find(|p| p.pid == o.pid)
                    && !p.name.is_empty()
                {
                    o.name = p.name.clone();
                }
            }
            out.ports = owners;
        }
        Err(e) => out.errors.push(format!("端口扫描失败: {e}")),
    }
    out
}

/// 向目标进程发送 SIGTERM（Windows taskkill，不含 /T）。
pub fn terminate(pid: i32) -> Result<(), String> {
    if pid <= 1 {
        return Err(format!("拒绝终止系统进程 {pid}"));
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::process::CommandExt;
        let mut cmd = std::process::Command::new("kill");
        cmd.arg("-TERM").arg(pid.to_string());
        unsafe {
            cmd.pre_exec(|| {
                // 不继承 stdout/stderr，避免IO干扰。
                Ok(())
            });
        }
        let out = cmd.output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!("终止进程 {pid} 失败: {}", out.status));
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        let out = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string()])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!("终止进程 {pid} 失败: {}", out.status));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PS: &str =
        "  100 1 S /usr/bin/node server.js\n  200 100 Z (defunct)\n  300 100 S node other.js\n";
    const LSOF: &str = "COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\nnode 300 bws 12u IPv4 0x1 0t0 TCP 127.0.0.1:3000 (LISTEN)\nfoo 100 bws 3u IPv4 0x2 0t0 TCP *:5173 (LISTEN)\n";
    const NETSTAT: &str = "Proto Local Address Foreign Address State PID\nTCP 0.0.0.0:8000 0.0.0.0:0 LISTENING 4242\n";

    #[test]
    fn parse_ps_finds_zombie_parent() {
        let procs = parse_processes(PS);
        assert_eq!(procs.len(), 3);
        let z = zombies_from(&procs);
        assert_eq!(z.len(), 1);
        assert_eq!(z[0].pid, 200);
        assert_eq!(z[0].parent_name, "node");
    }

    #[test]
    fn parse_lsof_and_netstat_filter_allowed_ports() {
        let a = parse_ports(LSOF, DEFAULT_PORTS);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].port, 3000);
        assert!(a.iter().all(|p| DEFAULT_PORTS.contains(&p.port)));
        let b = parse_ports(NETSTAT, DEFAULT_PORTS);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].pid, 4242);
        assert_eq!(b[0].port, 8000);
        let c = parse_ports(LSOF, &[9000]);
        assert!(c.is_empty());
    }

    #[test]
    fn port_from_address_edge_cases() {
        assert_eq!(port_from_address("TCP 127.0.0.1:3000 (LISTEN)"), 3000);
        assert_eq!(port_from_address("*:5173"), 5173);
        assert_eq!(port_from_address("bad"), 0);
    }
}

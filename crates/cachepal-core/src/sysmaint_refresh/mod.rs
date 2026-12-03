//! 有明确边界的系统缓存刷新动作。
//!
//! 每个动作都是用户显式触发的单条命令；不删除文件，不修改用户配置，
//! 失败时返回可读原因。命令字符串只用于展示，实际执行走 `command_for`。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub id: String,
    pub name: String,
    pub detail: String,
    /// 仅展示，实际执行走 `command_for`。
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Result_ {
    pub id: String,
    pub ok: bool,
    pub message: String,
}

/// 磁盘健康的只读评估。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskHealth {
    /// Healthy / Warning / Unhealthy / Unknown
    pub status: String,
    pub detail: String,
    /// 只读建议：trim / reindex / none
    pub optimized: String,
}

/// 返回当前平台的刷新动作清单。
pub fn actions() -> Vec<Action> {
    if cfg!(target_os = "macos") {
        vec![
            Action {
                id: "dns".into(),
                name: "刷新 DNS 缓存".into(),
                detail: "重建 macOS DNS 解析缓存，网络短暂波动属正常".into(),
                command: "sudo dscacheutil -flushcache; sudo killall -HUP mDNSResponder".into(),
            },
            Action {
                id: "quicklook".into(),
                name: "刷新 QuickLook 预览".into(),
                detail: "重置预览生成器，用于修复缩略图异常".into(),
                command: "qlmanage -r".into(),
            },
            Action {
                id: "icons".into(),
                name: "重建图标缓存".into(),
                detail: "重启 Dock 以重建图标服务缓存，Dock 会短暂重启".into(),
                command: "killall Dock".into(),
            },
        ]
    } else if cfg!(target_os = "windows") {
        vec![
            Action {
                id: "dns".into(),
                name: "刷新 DNS 缓存".into(),
                detail: "执行 ipconfig /flushdns，无需管理员".into(),
                command: "ipconfig /flushdns".into(),
            },
            Action {
                id: "arp".into(),
                name: "清除 ARP 缓存".into(),
                detail: "执行 netsh interface ip delete arpcache，需管理员".into(),
                command: "netsh interface ip delete arpcache".into(),
            },
        ]
    } else {
        Vec::new()
    }
}

/// 按稳定 ID 返回 argv，前端不能传任意命令。
pub fn command_for(id: &str) -> Result<Vec<String>, String> {
    if cfg!(target_os = "macos") {
        return match id {
            "dns" => Ok(vec!["/usr/sbin/dscacheutil".into(), "-flushcache".into()]),
            "quicklook" => Ok(vec!["/usr/bin/qlmanage".into(), "-r".into()]),
            "icons" => Ok(vec!["/usr/bin/killall".into(), "Dock".into()]),
            other => Err(format!("未知的刷新动作: {other}")),
        };
    }
    if cfg!(target_os = "windows") {
        return match id {
            "dns" => Ok(vec!["ipconfig.exe".into(), "/flushdns".into()]),
            "arp" => Ok(vec![
                "netsh.exe".into(),
                "interface".into(),
                "ip".into(),
                "delete".into(),
                "arpcache".into(),
            ]),
            other => Err(format!("未知的刷新动作: {other}")),
        };
    }
    Err(format!("未知的刷新动作: {id}"))
}

/// 执行一次刷新动作；命令来自内置白名单，固定系统目录解析，不经 PATH。
pub fn run(id: &str) -> Result_ {
    let argv = match command_for(id) {
        Ok(a) => a,
        Err(e) => {
            return Result_ {
                id: id.into(),
                ok: false,
                message: e,
            };
        }
    };
    let out = match run_fixed(&argv) {
        Ok(o) => o,
        Err(e) => {
            return Result_ {
                id: id.into(),
                ok: false,
                message: e,
            };
        }
    };
    // macOS DNS：第二步需要管理员，失败时保留第一步成功的事实并提示。
    if cfg!(target_os = "macos")
        && id == "dns"
        && let Err(e) = run_fixed(&[
            "/usr/bin/killall".to_string(),
            "-HUP".to_string(),
            "mDNSResponder".to_string(),
        ])
    {
        return Result_ {
            id: id.into(),
            ok: true,
            message: format!("DNS 缓存已刷新；mDNSResponder 重载需要管理员权限：{e}"),
        };
    }
    let _ = out;
    Result_ {
        id: id.into(),
        ok: true,
        message: "已完成".into(),
    }
}

/// 固定系统目录解析 argv[0] 后执行。
fn run_fixed(argv: &[String]) -> Result<String, String> {
    let exe = resolve_fixed(&argv[0])?;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(&argv[1..]);
    let out = cmd.output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let msg = if err.is_empty() { text } else { err };
        return Err(if msg.is_empty() {
            format!("命令失败: {}", argv[0])
        } else {
            msg
        });
    }
    Ok(text)
}

/// 固定目录白名单解析可执行文件；绝对路径直接使用（并确认存在）。
fn resolve_fixed(name: &str) -> Result<String, String> {
    if name.contains('/') {
        return if std::path::Path::new(name).is_file() {
            Ok(name.to_string())
        } else {
            Err(format!("命令不存在: {name}"))
        };
    }
    for base in ["/usr/bin", "/bin", "/usr/sbin", "/sbin", "/usr/local/bin"] {
        let p = format!("{base}/{name}");
        if std::path::Path::new(&p).is_file() {
            return Ok(p);
        }
    }
    Err(format!("命令不可用: {name}"))
}

/// 磁盘健康的只读评估。非 Windows 平台返回 Unknown（SMART 由设备状态页提供）。
pub fn read_disk_health() -> DiskHealth {
    // SMART 信息由设备状态页提供，此处不重复实现不同厂商的接口。
    DiskHealth {
        status: "Unknown".into(),
        detail: "请使用设备状态页中的 SSD 健康信息".into(),
        optimized: "none".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_are_platform_specific_and_stable() {
        let acts = actions();
        if cfg!(target_os = "macos") {
            assert_eq!(acts.len(), 3);
            assert!(acts.iter().any(|a| a.id == "dns"));
            // 展示用命令字符串不得为空。
            assert!(acts.iter().all(|a| !a.command.is_empty()));
        } else if cfg!(target_os = "windows") {
            assert_eq!(acts.len(), 2);
        } else {
            assert!(acts.is_empty());
        }
    }

    #[test]
    fn command_for_rejects_unknown_ids() {
        assert!(command_for("definitely-not-an-action").is_err());
        if cfg!(target_os = "macos") {
            let argv = command_for("dns").unwrap();
            assert_eq!(argv[0], "/usr/sbin/dscacheutil");
            assert!(argv[0].starts_with('/'), "argv[0] 必须是绝对路径");
        }
    }

    #[test]
    fn run_unknown_action_reports_failure() {
        let r = run("definitely-not-an-action");
        assert!(!r.ok);
        assert!(!r.message.is_empty());
    }

    #[test]
    fn disk_health_is_readonly_and_unknown() {
        let h = read_disk_health();
        assert_eq!(h.status, "Unknown");
        assert_eq!(h.optimized, "none");
    }
}

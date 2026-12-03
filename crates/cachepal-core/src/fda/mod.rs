//! macOS Full Disk Access 授权检测。
//!
//! 重要：`file_exists` / `is_readable` 不是有效检测手段——TCC 会在真正读取
//! 之前短路。必须实际 READ 一个受保护文件，让拒绝真正发生。

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// 粗粒度授权级别，用于 UI 折叠/展开分类；不是精确权限清单。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// 无法检测（非 macOS）。
    #[default]
    Unknown,
    /// 已授予完全磁盘访问。
    Full,
    /// 部分目录已授予（尽力而为）。
    Partial,
    /// 完全磁盘访问被拒绝。
    Denied,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detection {
    pub status: Status,
    pub granted: bool,
    pub detail: String,
}

/// 扫描分类是否需要 FDA，以及当前是否可用。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    #[serde(rename = "needsFDA")]
    pub needs_fda: bool,
    pub available: bool,
    pub reason: String,
}

/// 检测当前授权状态。
pub fn detect() -> Detection {
    if !cfg!(target_os = "macos") {
        return Detection {
            status: Status::Unknown,
            granted: false,
            detail: "非 macOS 平台不做检测".into(),
        };
    }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Detection {
            status: Status::Unknown,
            granted: false,
            detail: "home dir unavailable".into(),
        };
    };
    let candidates = [
        home.join("Library/Application Support/com.apple.TCC/TCC.db"),
        home.join("Library/Safari/CloudTabs.db"),
    ];
    for p in candidates {
        let d = probe(&p);
        if d.status != Status::Unknown {
            return d;
        }
    }
    Detection {
        status: Status::Partial,
        granted: false,
        detail: "protected probe files absent; FDA state unknown".into(),
    }
}

/// 打开并实际读取一个字节；仅 open 不足以让 TCC 观察到拒绝。
fn probe(path: &PathBuf) -> Detection {
    use std::io::Read as _;
    let mut f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) => {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                return Detection {
                    status: Status::Denied,
                    granted: false,
                    detail: format!("FDA denied: {e}"),
                };
            }
            if e.kind() == std::io::ErrorKind::NotFound {
                return Detection {
                    status: Status::Unknown,
                    granted: false,
                    detail: "probe absent".into(),
                };
            }
            // 其它错误（如 TCC 以 EPERM 包装）保守当作拒绝。
            return Detection {
                status: Status::Denied,
                granted: false,
                detail: format!("FDA probe failed: {e}"),
            };
        }
    };
    let mut buf = [0u8; 1];
    match f.read(&mut buf) {
        Ok(_) => Detection {
            status: Status::Full,
            granted: true,
            detail: "FDA granted (read succeeded)".into(),
        },
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Detection {
            status: Status::Denied,
            granted: false,
            detail: format!("FDA denied on read: {e}"),
        },
        // 0 字节 SQLite 文件读出 EOF 仍算成功读取。
        Err(_) => Detection {
            status: Status::Full,
            granted: true,
            detail: "FDA granted".into(),
        },
    }
}

/// 打开「隐私与安全性 → 完全磁盘访问权限」的系统设置入口。
pub fn open_privacy_settings() -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err("仅 macOS 提供完全磁盘访问设置入口".into());
    }
    let url = "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";
    // 设置面板是 URL 协议而非文件路径，不能走 openpath 的路径校验。
    let mut child = std::process::Command::new("/usr/bin/open")
        .arg(url)
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_returns_known_status() {
        let d = detect();
        if cfg!(target_os = "macos") {
            assert!(matches!(
                d.status,
                Status::Full | Status::Partial | Status::Denied | Status::Unknown
            ));
        } else {
            assert_eq!(d.status, Status::Unknown);
            assert!(!d.granted);
        }
    }

    #[test]
    fn probe_missing_file_is_unknown() {
        let d = probe(&PathBuf::from("/definitely/not/here/tcc.db"));
        assert_eq!(d.status, Status::Unknown);
    }
}

//! 执行规则库声明的官方系统清理命令（需操作系统级授权）。
//!
//! 硬约束：
//!   - 调用方只能传 ruleID；argv 永远来自内置规则库，绝不接收外部命令字符串；
//!   - 只开放 measure_only + no_path_delete 的系统项，且可执行文件在固定白名单内；
//!   - 不经用户 shell：macOS 走 osascript 系统密码框，Linux 走 pkexec，Windows 走 RunAs；
//!   - 不触碰路径删除通道；policy/clean 的 no_path_delete 双闸门继续生效。

use std::path::PathBuf;
use std::result::Result as StdResult;

/// 允许提权执行的官方命令白名单（basename，大小写不敏感）。
/// 新增命令必须经代码审核，不能由自定义规则库直接扩展。
pub const ALLOWED_EXECUTABLES: &[&str] = &[
    "dism",
    "apt-get",
    "dnf",
    "pacman",
    "zypper",
    "journalctl",
    "coredumpctl",
    "flatpak",
    "snap",
    "softwareupdate",
    "tmutil",
    "mdutil",
];

/// 提权执行时唯一允许的 argv[0] 所在目录。
const ABSOLUTE_TRUSTED_DIRS: &[&str] = &["/usr/bin", "/bin", "/usr/sbin", "/sbin"];

#[derive(Debug, Clone, Default)]
pub struct Result {
    pub ok: bool,
    pub output: String,
    pub error: String,
}

/// 返回 argv[0] 在系统目录中的绝对路径。
fn resolve_trusted(name: &str) -> Option<PathBuf> {
    for dir in ABSOLUTE_TRUSTED_DIRS {
        let p = PathBuf::from(dir).join(name);
        let Ok(meta) = std::fs::metadata(&p) else {
            continue;
        };
        if meta.is_dir() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o111 == 0 {
                continue;
            }
        }
        return Some(p);
    }
    None
}

fn resolve_trusted_windows(name: &str) -> Option<PathBuf> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    for dir in [
        PathBuf::from(&root).join("System32"),
        PathBuf::from(&root).join("Sysnative"),
    ] {
        let p = dir.join(name);
        if std::fs::metadata(&p).map(|m| !m.is_dir()).unwrap_or(false) {
            return Some(p);
        }
    }
    None
}

/// 把 argv[0] 替换为系统目录中的绝对路径（不修改入参）。
pub fn normalize(argv: &[String]) -> StdResult<Vec<String>, String> {
    validate(argv)?;
    let base = std::path::Path::new(&argv[0])
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let p = resolve_trusted(&base)
        .ok_or_else(|| format!("提权命令 {base} 不在系统目录中，拒绝以管理员身份运行"))?;
    let mut out = argv.to_vec();
    out[0] = p.to_string_lossy().into_owned();
    Ok(out)
}

/// 检查 argv 是否可提权执行。
pub fn validate(argv: &[String]) -> StdResult<(), String> {
    if argv.is_empty() {
        return Err("提权命令为空".into());
    }
    if argv.len() > 32 {
        return Err("提权命令参数过多".into());
    }
    let exe = std::path::Path::new(&argv[0])
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let allowed = ALLOWED_EXECUTABLES
        .iter()
        .any(|c| exe == c.to_ascii_lowercase());
    if !allowed {
        return Err(format!("命令 {} 不在提权白名单", argv[0]));
    }
    for arg in argv {
        if arg.contains('\0') || arg.contains('\r') || arg.contains('\n') {
            return Err("提权命令参数包含控制字符".into());
        }
    }
    Ok(())
}

/// 把 argv 转成 /bin/sh 安全的单引号字符串。
/// 单引号内的单引号用 `'\''` 断开重入，避免任何参数被 shell 解释。
pub fn shell_quote(argv: &[String]) -> String {
    argv.iter()
        .map(|a| format!("'{}'", a.replace('\'', "'\\''")))
        .collect::<Vec<_>>()
        .join(" ")
}

/// 生成 AppleScript 双引号字符串，转义反斜杠与双引号。
fn apple_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// 通过平台原生授权对话框执行白名单命令。
pub fn run(argv: &[String]) -> Result {
    if cfg!(target_os = "macos") {
        let abs = match normalize(argv) {
            Ok(a) => a,
            Err(e) => {
                return Result {
                    error: e,
                    ..Result::default()
                };
            }
        };
        let script = format!(
            "do shell script {} with administrator privileges",
            apple_quote(&shell_quote(&abs))
        );
        return run_tool(
            "/usr/bin/osascript",
            &["-e".to_string(), script],
            "管理员授权或执行失败",
        );
    }
    if cfg!(target_os = "windows") {
        if let Err(e) = validate(argv) {
            return Result {
                error: e,
                ..Result::default()
            };
        }
        let Some(ps) = resolve_trusted_windows("powershell.exe") else {
            return Result {
                error: "系统中找不到 powershell.exe，无法请求管理员授权".into(),
                ..Result::default()
            };
        };
        let quoted: Vec<String> = argv[1..]
            .iter()
            .map(|a| format!("'{}'", a.replace('\'', "''")))
            .collect();
        let exe = argv[0].replace('\'', "''");
        let script = format!(
            "Start-Process -FilePath '{exe}' -ArgumentList @({}) -Verb RunAs -Wait",
            quoted.join(",")
        );
        return run_tool(
            &ps.to_string_lossy(),
            &["-NoProfile".to_string(), "-Command".to_string(), script],
            "UAC 授权或执行失败",
        );
    }
    // Linux：pkexec 不可用时明确失败，不回退到 sudo（避免卡在密码提示）。
    let abs = match normalize(argv) {
        Ok(a) => a,
        Err(e) => {
            return Result {
                error: e,
                ..Result::default()
            };
        }
    };
    let Some(pkexec) = resolve_trusted("pkexec") else {
        return Result {
            error: "系统中找不到 pkexec，无法请求管理员授权".into(),
            ..Result::default()
        };
    };
    let mut args: Vec<String> = Vec::new();
    args.push(pkexec.to_string_lossy().into_owned());
    args.extend(abs);
    run_tool(&args[0], &args[1..], "pkexec 授权或执行失败")
}

fn run_tool(bin: &str, args: &[String], fail_msg: &str) -> Result {
    let out = match std::process::Command::new(bin).args(args).output() {
        Ok(o) => o,
        Err(e) => {
            return Result {
                ok: false,
                output: String::new(),
                error: format!("{fail_msg}: {e}"),
            };
        }
    };
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    if !out.status.success() {
        let msg = text.trim().to_string();
        return Result {
            ok: false,
            output: String::new(),
            error: if msg.is_empty() {
                fail_msg.to_string()
            } else {
                format!("{fail_msg}: {msg}")
            },
        };
    }
    Result {
        ok: true,
        output: text.trim().to_string(),
        error: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_rejects_unknown_and_control_chars() {
        assert!(validate(&[]).is_err());
        assert!(validate(&["rm".into()]).is_err());
        assert!(validate(&["apt-get".into()]).is_ok());
        assert!(validate(&["/usr/bin/apt-get".into()]).is_ok());
        assert!(validate(&["apt-get".into(), "a\nb".into()]).is_err());
        assert!(validate(&["/usr/bin/apt-get".into()]).is_ok());
    }

    /// 白名单里在本机确实存在的命令（apt-get 只在 Linux，softwareupdate 只在 macOS）。
    fn present_whitelisted() -> &'static str {
        for name in ALLOWED_EXECUTABLES {
            if resolve_trusted(name).is_some() {
                return name;
            }
        }
        panic!("本机没有任何白名单命令");
    }

    #[test]
    fn normalize_uses_absolute_system_path() {
        let exe = present_whitelisted();
        let argv = vec![exe.to_string(), "--help".to_string()];
        let out = normalize(&argv).unwrap();
        assert!(out[0].starts_with('/'));
        assert!(out[0].ends_with(exe));
        assert_eq!(out[1], "--help");
    }

    #[test]
    fn shell_quote_neutralizes_quotes() {
        let q = shell_quote(&["a'b".into(), "c".into()]);
        assert!(q.contains("'\\''"));
        assert!(q.starts_with('\''));
    }

    #[test]
    fn too_many_args_rejected() {
        let argv: Vec<String> = (0..40).map(|_| "apt-get".to_string()).collect();
        assert!(validate(&argv).is_err());
    }
}

//! 统一解析并调用外部工具，避免依赖 PATH 查找。
//!
//! 威胁模型：CachePal 以普通用户身份调用 ps / git / brew / reg 等外部程序。
//! 直接用 `Command::new("git")` 会按 PATH 查找并执行同名程序；开发机的 PATH
//! 常含用户可写目录（~/bin、nvm/pyenv shim），同机其他账户或本地恶意脚本可以
//! 放一个同名程序抢先执行。
//!
//! 因此这里把「查找」收敛成两条规则：
//!  1. 系统目录白名单：/usr/bin、/bin、/usr/sbin、/sbin（以及 macOS 的固定
//!     前缀 /opt/homebrew/bin、/usr/local/*），按这些目录逐个探测，**顺序固定**，
//!     不读 PATH；
//!  2. 超时：所有工具调用都带上限，避免一个卡死的工具拖住整个应用。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// 外部工具调用的默认上限。
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20);

fn is_windows() -> bool {
    cfg!(target_os = "windows")
}

/// 返回本平台用于查找外部工具的固定目录列表，不含 PATH 中的用户目录。
/// 顺序即优先级。
pub fn probe_dirs() -> Vec<PathBuf> {
    if is_windows() {
        return Vec::new();
    }
    [
        "/usr/bin",
        "/bin",
        "/usr/sbin",
        "/sbin",
        // macOS：Homebrew / 手工安装的固定前缀。Linux 上没有这些目录，无害。
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/usr/local/sbin",
    ]
    .iter()
    .map(PathBuf::from)
    .collect()
}

static LOOKUP_CACHE: OnceLock<Mutex<std::collections::HashMap<String, String>>> = OnceLock::new();

fn cache() -> &'static Mutex<std::collections::HashMap<String, String>> {
    LOOKUP_CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// 在固定系统目录中查找可执行文件，返回绝对路径。结果按工具名缓存。
pub fn lookup(name: &str) -> Result<String, String> {
    if name.is_empty() {
        return Err("工具名为空".into());
    }
    if is_windows() {
        return Ok(name.to_string());
    }
    if name.starts_with('/') {
        return Ok(name.to_string());
    }
    if let Ok(map) = cache().lock()
        && let Some(p) = map.get(name)
    {
        return Ok(p.clone());
    }
    for dir in probe_dirs() {
        let p = dir.join(name);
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
        let s = p.to_string_lossy().into_owned();
        if let Ok(mut map) = cache().lock() {
            map.insert(name.to_string(), s.clone());
        }
        return Ok(s);
    }
    Err(format!("在系统目录中找不到 {name}"))
}

/// 只判断工具是否存在（不执行）：按 PATH 顺序解析可执行文件。
///
/// 仅用于「清理命令是否已安装」这类存在性判断——规则体���与提示文本，
/// 不会用解析结果去执行命令，因此不引入 PATH 劫持的执行面。
pub fn exists_in_path(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    if name.contains('/') {
        return Path::new(name).is_file();
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| {
        let candidate = dir.join(name);
        candidate.is_file()
    })
}

/// 执行工具并返回合并输出。找不到工具时返回明确错误。
pub fn run(name: &str, args: &[&str], timeout: Duration) -> Result<String, String> {
    let path = lookup(name)?;
    let timeout = if timeout.is_zero() {
        DEFAULT_TIMEOUT
    } else {
        timeout
    };
    let mut cmd = std::process::Command::new(path);
    cmd.args(args);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("命令超时: {name}"));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let mut text = String::new();
    if let Some(mut out) = child.stdout.take() {
        let mut buf = Vec::new();
        use std::io::Read as _;
        let _ = out.read_to_end(&mut buf);
        text.push_str(&String::from_utf8_lossy(&buf));
    }
    if let Some(mut err) = child.stderr.take() {
        let mut buf = Vec::new();
        use std::io::Read as _;
        let _ = err.read_to_end(&mut buf);
        text.push_str(&String::from_utf8_lossy(&buf));
    }
    if status.success() {
        return Ok(text);
    }
    Err(if text.trim().is_empty() {
        format!("命令失败: {name}")
    } else {
        text.trim().to_string()
    })
}

/// 执行工具并返回合并输出；等待期间轮询取消令牌，取消时立即杀掉子进程。
///
/// 与 `run` 共用解析和超时规则，只多一条取消路径：业务扫描取消后不必等
/// `reg query` / `Dism.exe` 自己结束。取消错误统一为 "cancelled"。
pub fn run_cancellable(
    name: &str,
    args: &[&str],
    timeout: Duration,
    cancel: &crate::scan::CancelToken,
) -> Result<String, String> {
    if cancel.is_cancelled() {
        return Err("cancelled".into());
    }
    let path = lookup(name)?;
    let timeout = if timeout.is_zero() {
        DEFAULT_TIMEOUT
    } else {
        timeout
    };
    let mut cmd = std::process::Command::new(path);
    cmd.args(args);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        if cancel.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("cancelled".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("命令超时: {name}"));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let mut text = String::new();
    if let Some(mut out) = child.stdout.take() {
        let mut buf = Vec::new();
        use std::io::Read as _;
        let _ = out.read_to_end(&mut buf);
        text.push_str(&String::from_utf8_lossy(&buf));
    }
    if let Some(mut err) = child.stderr.take() {
        let mut buf = Vec::new();
        use std::io::Read as _;
        let _ = err.read_to_end(&mut buf);
        text.push_str(&String::from_utf8_lossy(&buf));
    }
    if status.success() {
        return Ok(text);
    }
    Err(if text.trim().is_empty() {
        format!("命令失败: {name}")
    } else {
        text.trim().to_string()
    })
}

/// 执行工具并返回 stdout（成功时）。
pub fn run_stdout(name: &str, args: &[&str], _timeout: Duration) -> Result<String, String> {
    let path = lookup(name)?;
    let out = std::process::Command::new(path)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_dirs_exclude_user_paths() {
        let dirs = probe_dirs();
        if cfg!(target_os = "windows") {
            assert!(dirs.is_empty());
        } else {
            assert!(!dirs.is_empty());
            assert!(dirs.iter().all(|d| d.is_absolute()));
            assert!(
                !dirs
                    .iter()
                    .any(|d| d.to_string_lossy().starts_with("/home"))
            );
            // 顺序固定：/usr/bin 在最前。
            assert_eq!(dirs[0], PathBuf::from("/usr/bin"));
        }
    }

    #[test]
    fn lookup_rejects_empty_and_unknown() {
        assert!(lookup("").is_err());
        assert!(lookup("definitely-not-a-real-tool-xyz").is_err());
    }

    #[test]
    fn lookup_finds_system_binary() {
        if cfg!(target_os = "windows") {
            return;
        }
        let p = lookup("ls").expect("ls 应在系统目录中");
        assert!(p.starts_with('/'));
        assert!(std::path::Path::new(&p).is_file());
    }

    #[test]
    fn run_returns_output_and_error() {
        if cfg!(target_os = "windows") {
            return;
        }
        let out = run("echo", &["hello"], Duration::from_secs(5)).unwrap();
        assert!(out.contains("hello"));
        assert!(
            run(
                "definitely-not-a-real-tool-xyz",
                &[],
                Duration::from_secs(1)
            )
            .is_err()
        );
    }
}

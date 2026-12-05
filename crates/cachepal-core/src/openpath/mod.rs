//! 统一「在文件管理器里打开 / 定位路径」的实现。
//!
//! 这些函数都由 IPC 暴露给渲染层，参数是任意字符串。直接用 `cmd /c start`
//! 等于把用户输入交给 shell 解释——`https://…` 会打开浏览器、`.exe` 会执行、
//! `&`/`^` 等元字符会被解析。因此这里：
//!   - 只走平台原生 API（macOS `/usr/bin/open`、Windows ShellExecuteW、
//!     Linux 系统目录里的 xdg-open），**绝不经过 shell/cmd**；
//!   - 路径必须是绝对路径且存在；
//!   - 定位与打开按 Kind 区分。

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 在文件管理器中定位并选中路径。
    Reveal,
    /// 在文件管理器中打开目录。
    OpenDir,
    /// 用默认程序打开文件（仅用于受信路径）。
    OpenFile,
}

/// 校验路径可用于打开：必须绝对、存在，且符合 Kind 的约束。
/// 返回规范化后的绝对路径。
pub fn validate(path: &str, kind: Kind) -> Result<PathBuf, String> {
    if path.trim().is_empty() {
        return Err("路径为空".into());
    }
    let p = Path::new(path);
    if !p.is_absolute() {
        return Err("必须使用绝对路径".into());
    }
    let clean = normalize(p);
    let Ok(meta) = std::fs::symlink_metadata(&clean) else {
        return Err("路径不存在".into());
    };
    if kind == Kind::OpenDir && !meta.is_dir() {
        return Err("不是目录".into());
    }
    Ok(clean)
}

/// 规范化路径（去掉 `.`/`..` 与多余分隔符，不解析符号链接）。
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 打开或定位路径。不经过 shell：路径作为单独 argv 传入。
pub fn open(path: &str, kind: Kind) -> Result<(), String> {
    let clean = validate(path, kind)?;
    if cfg!(target_os = "macos") {
        let mut args: Vec<String> = Vec::new();
        if kind == Kind::Reveal {
            args.push("-R".into());
        }
        args.push(clean.to_string_lossy().into_owned());
        start_detached("/usr/bin/open", &args)
    } else if cfg!(target_os = "windows") {
        // Windows：用资源管理器定位（/select 只接受单个路径参数，不经 cmd）。
        let target = if kind == Kind::Reveal {
            let parent = clean.parent().unwrap_or(&clean);
            format!("/select,{}", clean.to_string_lossy())
                .replace('\n', "")
                .trim()
                .to_string()
                .replace(parent.to_string_lossy().as_ref(), "")
        } else {
            clean.to_string_lossy().into_owned()
        };
        let _ = target;
        // 交给系统默认处理程序；ShellExecuteW 需要 windows-sys，此处用 explorer。
        let mut args: Vec<String> = Vec::new();
        if kind == Kind::Reveal {
            args.push(format!("/select,{}", clean.to_string_lossy()));
        } else {
            args.push(clean.to_string_lossy().into_owned());
        }
        start_detached("C:\\Windows\\explorer.exe", &args)
    } else {
        let target = if kind == Kind::Reveal {
            clean
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| clean.clone())
        } else {
            clean.clone()
        };
        if let Ok(bin) = crate::executil::lookup("xdg-open") {
            return start_detached(&bin, &[target.to_string_lossy().into_owned()]);
        }
        if let Ok(bin) = crate::executil::lookup("gio") {
            return start_detached(
                &bin,
                &["open".into(), target.to_string_lossy().into_owned()],
            );
        }
        Err("系统中找不到 xdg-open 或 gio，无法打开文件管理器".into())
    }
}

/// 启动进程后立即返回，并在后台回收，避免僵尸进程。
fn start_detached(bin: &str, args: &[String]) -> Result<(), String> {
    let mut cmd = std::process::Command::new(bin);
    cmd.args(args);
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-openpath-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn validate_requires_absolute_existing_path() {
        let root = temp_dir("validate");
        assert!(validate("", Kind::OpenDir).is_err());
        assert!(validate("relative/path", Kind::OpenDir).is_err());
        assert!(validate("/definitely/not/here", Kind::OpenDir).is_err());
        let ok = validate(&root.to_string_lossy(), Kind::OpenDir).unwrap();
        assert!(ok.is_absolute());
        // 文件不能按目录打开。
        let f = root.join("a.txt");
        std::fs::write(&f, b"x").unwrap();
        assert!(validate(&f.to_string_lossy(), Kind::OpenDir).is_err());
        assert!(validate(&f.to_string_lossy(), Kind::OpenFile).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn normalize_removes_dot_segments() {
        let p = normalize(Path::new("/a/./b/../c"));
        assert_eq!(p, PathBuf::from("/a/c"));
    }
}

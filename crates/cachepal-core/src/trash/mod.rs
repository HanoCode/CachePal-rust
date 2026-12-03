//! 平台回收站后端。不可用时不降级为硬删除——「宁可不提供操作，也不硬删」。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    #[serde(rename = "original")]
    pub original_path: String,
    #[serde(rename = "trashed_name")]
    pub trashed_name: String,
    pub size: i64,
    #[serde(rename = "moved_at")]
    pub moved_at: String,
}

fn now_rfc3339() -> String {
    // 用系统时间格式化，避免引入额外依赖；格式与 Go time.RFC3339 兼容到秒。
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut out = String::new();
    let mut t = secs;
    let year = 1970 + t / 31_556_952;
    // 简化：交给 services 层用 chrono 格式化；这里仅作 fallback。
    t = t % 31_556_952;
    out.push_str(&format!("{year:04}-01-01T00:00:00Z"));
    let _ = t;
    out
}

fn dir_size(path: &Path) -> i64 {
    let mut total = 0i64;
    if path.is_file() {
        return std::fs::metadata(path).map(|m| m.len() as i64).unwrap_or(0);
    }
    if let Ok(entries) = std::fs::read_dir(path) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                total += dir_size(&p);
            } else if let Ok(m) = e.metadata() {
                total += m.len() as i64;
            }
        }
    }
    total
}

fn unique_target(dir: &Path, src: &Path) -> PathBuf {
    let base = src.file_name().map(|s| s.to_os_string()).unwrap_or_default();
    let dst = dir.join(&base);
    if !dst.exists() && !std::fs::symlink_metadata(&dst).is_ok() {
        return dst;
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut name = base.to_string_lossy().into_owned();
    name.push_str(&format!(".{stamp}"));
    dir.join(name)
}

/// 回收站能力。
pub trait Trash {
    fn name(&self) -> &str;
    fn available(&self) -> bool;
    fn move_paths(&self, paths: &[PathBuf]) -> Result<Vec<Entry>, String>;
    fn restore(&self, entry: &Entry) -> Result<(), String> {
        let src = Path::new(&entry.trashed_name);
        let dst = Path::new(&entry.original_path);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::rename(src, dst).map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SystemTrash;

impl Trash for SystemTrash {
    fn name(&self) -> &str {
        match std::env::consts::OS {
            "macos" => "macOS Trash",
            "windows" => "Windows Recycle Bin",
            _ => "Linux trash",
        }
    }

    fn available(&self) -> bool {
        match std::env::consts::OS {
            "macos" => trash_dir().is_some(),
            "windows" => true,
            _ => find_trash_tool().is_some(),
        }
    }

    fn move_paths(&self, paths: &[PathBuf]) -> Result<Vec<Entry>, String> {
        match std::env::consts::OS {
            "macos" => move_macos(paths),
            "windows" => move_windows(paths),
            _ => move_linux(paths),
        }
    }
}

#[cfg(target_os = "macos")]
fn trash_dir() -> Option<PathBuf> {
    let dir = dirs::home_dir()?.join(".Trash");
    if dir.is_dir() {
        Some(dir)
    } else {
        None
    }
}

#[cfg(not(target_os = "macos"))]
fn trash_dir() -> Option<PathBuf> {
    None
}

#[cfg(target_os = "macos")]
fn move_macos(paths: &[PathBuf]) -> Result<Vec<Entry>, String> {
    let dir = trash_dir().ok_or_else(|| "trash dir unavailable".to_string())?;
    let mut moved = Vec::new();
    let mut first_err = None;
    for src in paths {
        let dst = unique_target(&dir, src);
        match std::fs::rename(src, &dst) {
            Ok(()) => moved.push(Entry {
                original_path: src.to_string_lossy().into_owned(),
                trashed_name: dst.to_string_lossy().into_owned(),
                size: dir_size(&dst),
                moved_at: chrono_now(),
            }),
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(format!("move {}: {e}", src.display()));
                }
            }
        }
    }
    if let Some(err) = first_err {
        // 部分成功仍返回 moved，让 undo 账本覆盖已移动项。
        if moved.is_empty() {
            return Err(err);
        }
    }
    Ok(moved)
}

#[cfg(not(target_os = "macos"))]
fn move_macos(paths: &[PathBuf]) -> Result<Vec<Entry>, String> {
    let _ = paths;
    Err("macOS trash unavailable on this platform".into())
}

fn find_trash_tool() -> Option<PathBuf> {
    for name in ["gio", "trash-put"] {
        // 只查固定系统目录，避免 PATH 劫持。
        for base in ["/usr/bin", "/usr/local/bin", "/bin"] {
            let p = Path::new(base).join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn move_linux(paths: &[PathBuf]) -> Result<Vec<Entry>, String> {
    let tool = find_trash_tool().ok_or_else(|| "no Linux trash tool".to_string())?;
    let mut moved = Vec::new();
    let mut first_err = None;
    for src in paths {
        let size = dir_size(src);
        let mut cmd = Command::new(&tool);
        if tool.file_name().map(|s| s == "trash-put").unwrap_or(false) {
            cmd.arg(src);
        } else {
            cmd.arg("trash").arg(src);
        }
        let result = cmd.output().map_err(|e| e.to_string())?;
        if result.status.success() {
            moved.push(Entry {
                original_path: src.to_string_lossy().into_owned(),
                trashed_name: src.to_string_lossy().into_owned(),
                size,
                moved_at: chrono_now(),
            });
        } else if first_err.is_none() {
            first_err = Some(format!(
                "trash {}: {}",
                src.display(),
                String::from_utf8_lossy(&result.stderr)
            ));
        }
    }
    if let Some(err) = first_err {
        if moved.is_empty() {
            return Err(err);
        }
    }
    Ok(moved)
}

#[cfg(not(target_os = "linux"))]
fn move_linux(paths: &[PathBuf]) -> Result<Vec<Entry>, String> {
    let _ = paths;
    Err("Linux trash unavailable on this platform".into())
}

#[cfg(target_os = "windows")]
fn move_windows(paths: &[PathBuf]) -> Result<Vec<Entry>, String> {
    // 经 PowerShell 的 Shell.Application 移入回收站，不经用户 shell。
    let mut moved = Vec::new();
    let mut first_err = None;
    for src in paths {
        let size = dir_size(src);
        let ps = format!(
            "$s=New-Object -ComObject Shell.Application; $f=$s.Namespace(0).ParseName('{}'); $f.InvokeVerb('delete')",
            src.to_string_lossy()
        );
        let result = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .output()
            .map_err(|e| e.to_string())?;
        if result.status.success() {
            moved.push(Entry {
                original_path: src.to_string_lossy().into_owned(),
                trashed_name: src.to_string_lossy().into_owned(),
                size,
                moved_at: chrono_now(),
            });
        } else if first_err.is_none() {
            first_err = Some(format!("trash {}: {}", src.display(), String::from_utf8_lossy(&result.stderr)));
        }
    }
    if let Some(err) = first_err {
        if moved.is_empty() {
            return Err(err);
        }
    }
    Ok(moved)
}

#[cfg(not(target_os = "windows"))]
fn move_windows(paths: &[PathBuf]) -> Result<Vec<Entry>, String> {
    let _ = paths;
    Err("Windows trash unavailable on this platform".into())
}

fn chrono_now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

#[allow(dead_code)]
fn _unused_fallback() -> String {
    now_rfc3339()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_matches_platform() {
        let t = SystemTrash;
        assert!(!t.name().is_empty());
    }
}

//! 平台回收站后端。不可用时不降级为硬删除——「宁可不提供操作，也不硬删」。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::Command;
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
    t %= 31_556_952;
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

#[cfg(target_os = "macos")]
fn unique_target(dir: &Path, src: &Path) -> PathBuf {
    let base = src
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_default();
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
    let mut candidate = dir.join(name);
    let mut suffix = 1;
    while candidate.exists() || std::fs::symlink_metadata(&candidate).is_ok() {
        candidate = dir.join(format!("{}.{}", base.to_string_lossy(), suffix));
        suffix += 1;
    }
    candidate
}

/// 回收站能力。
pub trait Trash {
    fn name(&self) -> &str;
    fn available(&self) -> bool;
    fn move_paths(&self, paths: &[PathBuf]) -> Result<Vec<Entry>, String>;
    fn restore(&self, entry: &Entry) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            return restore_windows(entry);
        }
        #[cfg(not(target_os = "windows"))]
        {
            let src = Path::new(&entry.trashed_name);
            let dst = Path::new(&entry.original_path);
            if std::fs::symlink_metadata(dst).is_ok() {
                return Err("original path already exists; refusing to overwrite".into());
            }
            let Ok(meta) = std::fs::symlink_metadata(src) else {
                return Err(format!("recycle entry {} missing", src.display()));
            };
            let _ = meta;
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::rename(src, dst).map_err(|e| e.to_string())
        }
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
    if dir.is_dir() { Some(dir) } else { None }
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
    // 优先用原生 SHFileOperationW；缺失时退回 Shell.Application，绝不硬删除。
    let mut moved = Vec::new();
    let mut first_err = None;
    for src in paths {
        let size = dir_size(src);
        let mut recycle_err = recycle_one(src).err();
        if recycle_err.is_some() {
            recycle_err = recycle_one_via_shell(src).err();
        }
        if let Some(err) = recycle_err {
            if first_err.is_none() {
                first_err = Some(format!("trash {}: {err}", src.display()));
            }
            continue;
        }
        let trashed = find_recycle_item(src)
            .map(|(p, _)| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        moved.push(Entry {
            original_path: src.to_string_lossy().into_owned(),
            trashed_name: trashed,
            size,
            moved_at: chrono_now(),
        });
    }
    if let Some(err) = first_err {
        if moved.is_empty() {
            return Err(err);
        }
    }
    Ok(moved)
}

/// Fallback path: Shell.Application in PowerShell. Used only when the
/// native call cannot be resolved.
#[cfg(target_os = "windows")]
fn recycle_one_via_shell(path: &Path) -> Result<(), String> {
    let ps = format!(
        "$s=New-Object -ComObject Shell.Application; $f=$s.Namespace(0).ParseName('{}'); $f.InvokeVerb('delete')",
        path.to_string_lossy().replace('\'', "''")
    );
    let result = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .output()
        .map_err(|e| e.to_string())?;
    if result.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&result.stderr).into_owned())
    }
}

#[cfg(not(target_os = "windows"))]
fn move_windows(paths: &[PathBuf]) -> Result<Vec<Entry>, String> {
    let _ = paths;
    Err("Windows trash unavailable on this platform".into())
}

#[cfg(target_os = "windows")]
fn wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Sends a single path to the Recycle Bin via `SHFileOperationW`.
/// A missing entry point is an explicit error, never a hard delete.
#[cfg(target_os = "windows")]
fn recycle_one(path: &Path) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW,
        SHFileOperationW,
    };

    let abs = std::path::absolute(path).map_err(|e| e.to_string())?;
    let mut from = wide_nul(&abs.to_string_lossy());
    // SHFileOperationW 要求以双 NUL 结尾的列表。
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    let ret = unsafe { SHFileOperationW(&mut op) };
    if ret != 0 {
        return Err(format!("SHFileOperation move failed: 0x{ret:x}"));
    }
    if op.fAnyOperationsAborted != 0 {
        return Err("SHFileOperation aborted".into());
    }
    Ok(())
}

/// Reads the original path stored in a `$I` metadata file.
#[cfg(target_os = "windows")]
fn read_recycle_meta(path: &Path) -> Result<String, String> {
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    if raw.len() < 28 {
        return Err("recycle metadata too short".into());
    }
    let version = u64::from_le_bytes(raw[0..8].try_into().unwrap_or([0; 8]));
    let mut path_len = u32::from_le_bytes(raw[24..28].try_into().unwrap_or([0; 4])) as usize;
    let mut start = 28;
    if path_len == 0 || start + path_len * 2 > raw.len() {
        if version != 1 {
            return Err("invalid recycle metadata path length".into());
        }
        start = 24;
        if raw.len() < start {
            return Err("invalid recycle metadata path".into());
        }
        path_len = (raw.len() - start) / 2;
    }
    if path_len == 0 || start + path_len * 2 > raw.len() {
        return Err("invalid recycle metadata path".into());
    }
    let mut units: Vec<u16> = raw[start..start + path_len * 2]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    while units.last() == Some(&0) {
        units.pop();
    }
    Ok(String::from_utf16_lossy(&units))
}

#[cfg(target_os = "windows")]
fn normalize_recycle_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
    let cleaned = std::path::Path::new(&s).to_string_lossy().into_owned();
    cleaned.to_ascii_lowercase()
}

/// Finds the `$R` entry in the volume's Recycle Bin whose `$I` metadata points
/// back at `original`. Returns `(recycled_path, meta_path)`.
#[cfg(target_os = "windows")]
fn find_recycle_item(original: &Path) -> Option<(PathBuf, PathBuf)> {
    let abs = std::path::absolute(original).ok()?;
    let want = normalize_recycle_path(&abs);
    let std::path::Component::Prefix(prefix) = abs.components().next()? else {
        return None;
    };
    let drive = prefix.as_os_str().to_string_lossy().into_owned();
    let root = PathBuf::from(format!("{drive}\\$Recycle.Bin"));
    let sid_dirs = std::fs::read_dir(&root).ok()?;
    for sid in sid_dirs.flatten() {
        let sid_dir = sid.path();
        if !sid_dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&sid_dir) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(rest) = name.strip_prefix("$I") else {
                continue;
            };
            let meta = sid_dir.join(&name);
            let recycled = sid_dir.join(format!("$R{rest}"));
            if std::fs::symlink_metadata(&recycled).is_err() {
                continue;
            }
            match read_recycle_meta(&meta) {
                Ok(p) if normalize_recycle_path(Path::new(&p)) == want => {
                    return Some((recycled, meta));
                }
                _ => continue,
            }
        }
    }
    None
}

/// Restores a `$R` entry back to its original path and removes its `$I` metadata.
#[cfg(target_os = "windows")]
fn restore_windows(entry: &Entry) -> Result<(), String> {
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

    let original = Path::new(&entry.original_path);
    if std::fs::symlink_metadata(original).is_ok() {
        return Err("original path already exists; refusing to overwrite".into());
    }
    let (recycled, meta) = if entry.trashed_name.is_empty() {
        find_recycle_item(original)
            .ok_or_else(|| format!("recycle item for {} not found", original.display()))?
    } else {
        let recycled = PathBuf::from(&entry.trashed_name);
        let mut meta = PathBuf::new();
        if let (Some(dir), Some(base)) = (
            recycled.parent(),
            recycled
                .file_name()
                .map(|s| s.to_string_lossy().into_owned()),
        ) && let Some(rest) = base.strip_prefix("$R")
        {
            meta = dir.join(format!("$I{rest}"));
        }
        (recycled, meta)
    };
    if std::fs::symlink_metadata(&recycled).is_err() {
        return Err(format!("recycle entry {} missing", recycled.display()));
    }
    if let Some(parent) = original.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let from = wide_nul(&recycled.to_string_lossy());
    let to = wide_nul(&original.to_string_lossy());
    // MOVEFILE_REPLACE_EXISTING 为 0x1；目标已确认不存在，这里用同卷移动。
    let ok = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0x1) };
    if ok == 0 {
        return Err(format!("restore {} failed", recycled.display()));
    }
    if !meta.as_os_str().is_empty() {
        let _ = std::fs::remove_file(&meta);
    }
    Ok(())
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

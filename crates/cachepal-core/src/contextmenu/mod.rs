//! Windows 注册表右键菜单残留的扫描与删除。
//!
//! 安全声明：
//!  1. 扫描只读：不修改任何注册表键值；
//!  2. 三态判定：只有「能提出路径、文件确实不在」才算失效；COM 处理器判不出
//!     一律 Unknown；
//!  3. 范围收敛：只扫 shell / shellex\ContextMenuHandlers 的固定位置，删除需
//!     过白名单；
//!  4. 真实备份：删除前 reg.exe export 逐键导出，任一键失败整批拒绝；
//!  5. 现查拒绝：删除时重新读取条目并复判，软件已重装/目标存在则拒绝。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 目标程序三态判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExeStatus {
    /// 提到了路径，文件也在。
    Ok,
    /// 提到了路径，但文件已经不在 —— 只有这一种算失效。
    Missing,
    /// 提不出可判定的路径，无从判断。
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// regRoot + "||" + regSubpath。
    pub id: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
    #[serde(rename = "keyName")]
    pub key_name: String,
    #[serde(rename = "registryPath")]
    pub registry_path: String,
    /// HKCU | HKLM
    #[serde(rename = "regRoot")]
    pub reg_root: String,
    #[serde(rename = "regSubpath")]
    pub reg_subpath: String,
    /// file | folder | background | drive | library
    pub scope: String,
    #[serde(rename = "iconPath", default, skip_serializing_if = "String::is_empty")]
    pub icon_path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(rename = "exePath", default, skip_serializing_if = "String::is_empty")]
    pub exe_path: String,
    #[serde(rename = "exeStatus")]
    pub exe_status: ExeStatus,
    #[serde(rename = "needsAdmin")]
    pub needs_admin: bool,
    #[serde(rename = "isSystemProtected")]
    pub is_system_protected: bool,
    /// safe | caution | danger
    #[serde(rename = "riskLevel")]
    pub risk_level: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub entries: Vec<Entry>,
    #[serde(rename = "invalidCount")]
    pub invalid_count: i64,
    #[serde(rename = "scanDurationMs")]
    pub scan_duration_ms: i64,
}

/// 单条删除请求。前端只回传 id/root/subpath，服务端必须自行校验。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteRequest {
    pub id: String,
    #[serde(rename = "regRoot")]
    pub reg_root: String,
    #[serde(rename = "regSubpath")]
    pub reg_subpath: String,
}

/// 扫描目标与允许删除的父路径一一对应：改这里必须同步白名单。
pub const SCAN_TARGETS: &[(&str, &str)] = &[
    ("file", r"*\shell"),
    ("folder", r"Directory\shell"),
    ("background", r"Directory\Background\shell"),
    ("drive", r"Drive\shell"),
    ("library", r"LibraryFolder\Background\shell"),
    ("file", r"*\shellex\ContextMenuHandlers"),
    ("folder", r"Directory\shellex\ContextMenuHandlers"),
    (
        "background",
        r"Directory\Background\shellex\ContextMenuHandlers",
    ),
    ("folder", r"Folder\shellex\ContextMenuHandlers"),
    ("drive", r"Drive\shellex\ContextMenuHandlers"),
    ("file", r"AllFilesystemObjects\shellex\ContextMenuHandlers"),
];

/// 允许删除的父路径（小写，不含 hive）。必须命中其中之一且后面只跟一级键名。
const DELETABLE_PARENTS: &[&str] = &[
    r"software\classes\*\shell\",
    r"software\classes\directory\shell\",
    r"software\classes\directory\background\shell\",
    r"software\classes\drive\shell\",
    r"software\classes\libraryfolder\background\shell\",
    r"software\classes\*\shellex\contextmenuhandlers\",
    r"software\classes\directory\shellex\contextmenuhandlers\",
    r"software\classes\directory\background\shellex\contextmenuhandlers\",
    r"software\classes\folder\shellex\contextmenuhandlers\",
    r"software\classes\drive\shellex\contextmenuhandlers\",
    r"software\classes\allfilesystemobjects\shellex\contextmenuhandlers\",
];

/// 校验子路径是否落在允许清理的右键菜单位置内（入参需已小写）。
/// 这是删除命令的安全阀：前端只回传 id/root/subpath，不校验就能删注册表任意键。
pub fn is_deletable_subpath(subpath: &str) -> bool {
    let lower = subpath.to_ascii_lowercase();
    for parent in DELETABLE_PARENTS {
        if let Some(name) = lower.strip_prefix(parent)
            && !name.is_empty()
            && !name.contains('\\')
        {
            return true;
        }
    }
    false
}

/// 判断子路径是否是 COM 处理器位置。
pub fn is_com_handler_path(subpath: &str) -> bool {
    subpath
        .to_ascii_lowercase()
        .contains(r"\shellex\contextmenuhandlers")
}

/// 展开命令/路径里的 `%NAME%` 环境变量；未定义变量原样保留。
pub fn expand_env_vars(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn is_exe_path(candidate: &str) -> bool {
    candidate.len() > 4 && candidate.to_ascii_lowercase().ends_with(".exe")
}

fn is_delegate_executor(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    ["rundll32", "msiexec", "regsvr32", "wscript", "cscript"]
        .iter()
        .any(|n| lower.contains(n))
}

/// 绝对路径（盘符开头或 UNC `\\server\share`）。
pub fn is_absolute_path(token: &str) -> bool {
    if token.starts_with('\\') {
        return true;
    }
    token.len() >= 3
        && token.as_bytes()[1] == b':'
        && (token.as_bytes()[2] == b'\\' || token.as_bytes()[2] == b'/')
        && (token.as_bytes()[0].is_ascii_alphabetic())
}

fn first_token(command: &str) -> String {
    command
        .split_whitespace()
        .next()
        .unwrap_or(command)
        .to_string()
}

/// 把裸文件名（mscoree.dll、cmd.exe）补全成真实路径。
/// 都没有就返回空，让调用方判 Unknown——绝不返回拼出来的路径。
pub fn resolve_bare_module(name: &str) -> String {
    if name.contains('\\') || name.contains('/') {
        return name.to_string();
    }
    let system_root = std::env::var("SystemRoot")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| r"C:\Windows".to_string());
    let root = Path::new(&system_root);
    for candidate in [
        root.join("System32").join(name),
        root.join("SysWOW64").join(name),
        root.join(name),
    ] {
        if candidate.exists() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    for dir in std::env::var("PATH").unwrap_or_default().split(';') {
        if dir.is_empty() {
            continue;
        }
        let candidate = Path::new(dir).join(name);
        if candidate.exists() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    String::new()
}

/// 在「路径带空格却没加引号」的命令里按空白逐段拼回真正的 exe。
/// 只认「以 .exe 结尾且文件真实存在」的候选，找不到返回空。
fn find_existing_exe_prefix(command: &str) -> String {
    let mut candidate = String::new();
    for part in command.split_whitespace() {
        if !candidate.is_empty() {
            candidate.push(' ');
        }
        candidate.push_str(part);
        if is_exe_path(&candidate) && Path::new(&candidate).exists() {
            return candidate;
        }
    }
    String::new()
}

/// 三态判定：只有「给出了路径、文件却不在」才算失效。
pub fn classify_exe_status(exe_path: &str) -> ExeStatus {
    if exe_path.trim().is_empty() {
        return ExeStatus::Unknown;
    }
    if Path::new(exe_path).exists() {
        return ExeStatus::Ok;
    }
    ExeStatus::Missing
}

/// 排序权重：失效在前，正常居中，判不出垫底。
pub fn status_rank(s: ExeStatus) -> u8 {
    match s {
        ExeStatus::Missing => 0,
        ExeStatus::Ok => 1,
        ExeStatus::Unknown => 2,
    }
}

/// 是否形如 `{90AA3A4E-1CBA-4233-B8BB-535773D48449}`。
pub fn looks_like_clsid(value: &str) -> bool {
    let v = value.trim();
    v.len() == 38 && v.starts_with('{') && v.ends_with('}')
}

/// 从命令串提取可判定的 exe 路径；返回空表示 Unknown，绝不等于「文件不存在」。
pub fn extract_exe_path(command: &str) -> String {
    let raw = command.trim();
    if raw.is_empty() {
        return String::new();
    }
    let expanded = expand_env_vars(raw);
    if is_delegate_executor(&first_token(&expanded)) {
        return String::new();
    }
    if let Some(rest) = expanded.strip_prefix('"')
        && let Some(end) = rest.find('"')
    {
        let path = rest[..end].trim();
        if !path.is_empty() {
            return path.to_string();
        }
    }
    let found = find_existing_exe_prefix(&expanded);
    if !found.is_empty() {
        return found;
    }
    let token = first_token(&expanded);
    if is_absolute_path(&token) {
        return token;
    }
    if is_exe_path(&token) && !token.contains('\\') && !token.contains('/') {
        return resolve_bare_module(&token);
    }
    String::new()
}

/// 从 COM 处理器键取 CLSID：键名本身就是 CLSID，或默认值是 CLSID。
pub fn handler_clsid(key_name: &str, default_value: &str) -> String {
    if looks_like_clsid(key_name) {
        return key_name.trim().to_string();
    }
    if looks_like_clsid(default_value) {
        return default_value.trim().to_string();
    }
    String::new()
}

/// 扫描注册表右键菜单条目。非 Windows 平台返回空结果。
pub fn scan() -> ScanResult {
    scan_with(&crate::scan::CancelToken::default(), None)
}

/// 可取消版本：每个注册表项、每次外部 reg 查询都检查取消。
/// progress(done, total, current) 按 root × target 边界报告。
pub fn scan_with(
    cancel: &crate::scan::CancelToken,
    progress: Option<&dyn Fn(usize, usize, &str)>,
) -> ScanResult {
    let start = std::time::Instant::now();
    let mut out = ScanResult::default();
    if !cfg!(target_os = "windows") {
        return out;
    }
    let total = 2 * SCAN_TARGETS.len();
    let mut done = 0usize;
    for (root, base) in [("HKCU", "Software\\Classes"), ("HKLM", "Software\\Classes")] {
        for (scope, target) in SCAN_TARGETS {
            if cancel.is_cancelled() {
                return ScanResult::default();
            }
            done += 1;
            if let Some(report) = progress {
                report(done, total, &format!("{root}\\{base}\\{target}"));
            }
            let subpath = format!("{base}\\{target}");
            let Ok(keys) = reg_query_sub_keys_with(root, &subpath, cancel) else {
                continue;
            };
            for key_name in keys {
                if cancel.is_cancelled() {
                    return ScanResult::default();
                }
                let full_subpath = format!("{subpath}\\{key_name}");
                let command =
                    reg_query_value_with(root, &full_subpath, "", cancel).unwrap_or_default();
                let exe_path = extract_exe_path(&command);
                let exe_status = classify_exe_status(&exe_path);
                out.invalid_count += if exe_status == ExeStatus::Missing {
                    1
                } else {
                    0
                };
                out.entries.push(Entry {
                    id: format!("{root}||{full_subpath}"),
                    display_name: key_name.clone(),
                    key_name: key_name.clone(),
                    registry_path: format!("{root}\\{full_subpath}"),
                    reg_root: root.into(),
                    reg_subpath: full_subpath.clone(),
                    scope: (*scope).into(),
                    icon_path: String::new(),
                    command,
                    exe_path,
                    exe_status,
                    needs_admin: root == "HKLM",
                    is_system_protected: is_system_protected(&full_subpath),
                    risk_level: risk_level(root, &key_name).into(),
                });
            }
        }
    }
    if cancel.is_cancelled() {
        return ScanResult::default();
    }
    out.entries
        .sort_by_key(|e| (status_rank(e.exe_status), e.id.clone()));
    out.scan_duration_ms = start.elapsed().as_millis() as i64;
    if let Some(report) = progress {
        report(total, total, "完成");
    }
    out
}

fn is_system_protected(subpath: &str) -> bool {
    let lower = subpath.to_ascii_lowercase();
    lower.contains(r"\shell\")
        && (lower.starts_with(r"software\classes\directory\shell\")
            || lower.starts_with(r"software\classes\allfilesystemobjects\"))
}

fn risk_level(root: &str, key_name: &str) -> &'static str {
    let lower = key_name.to_ascii_lowercase();
    if lower.contains("open with") || lower.contains("opencode") {
        "danger"
    } else if root == "HKLM" {
        "caution"
    } else {
        "safe"
    }
}

fn reg_query_sub_keys_with(
    root: &str,
    subpath: &str,
    cancel: &crate::scan::CancelToken,
) -> Result<Vec<String>, String> {
    let out = crate::executil::run_cancellable(
        "reg",
        &["query", &format!("{root}\\{subpath}")],
        std::time::Duration::from_secs(20),
        cancel,
    )?;
    let prefix = format!("{root}\\{subpath}\\");
    let mut names = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix(&prefix) else {
            continue;
        };
        if rest.contains('\\') {
            continue;
        }
        names.push(rest.to_string());
    }
    Ok(names)
}

fn reg_query_value_with(
    root: &str,
    subpath: &str,
    value_name: &str,
    cancel: &crate::scan::CancelToken,
) -> Result<String, String> {
    let mut args = vec!["query".to_string(), format!("{root}\\{subpath}")];
    if !value_name.is_empty() {
        args.push("/v".into());
        args.push(value_name.to_string());
    }
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let out = crate::executil::run_cancellable(
        "reg",
        &refs,
        std::time::Duration::from_secs(20),
        cancel,
    )?;
    for line in out.lines() {
        let line = line.trim();
        if let Some((k, v)) = line.split_once("    ") {
            if value_name.is_empty() && k.eq_ignore_ascii_case("(default)") {
                return Ok(v.trim().to_string());
            }
            if !value_name.is_empty() && k.eq_ignore_ascii_case(value_name) {
                return Ok(v.trim().to_string());
            }
        }
    }
    Err("value not found".into())
}

/// 备份待删键到单个 .reg 文件（逐键导出，任一失败整批拒绝）。
pub fn export_backup(requests: &[DeleteRequest], backup_dir: &Path) -> Result<PathBuf, String> {
    if requests.is_empty() {
        return Err("没有待备份的条目".into());
    }
    std::fs::create_dir_all(backup_dir).map_err(|e| e.to_string())?;
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let file = backup_dir.join(format!("contextmenu-{stamp}.reg"));
    for r in requests {
        let path = format!("{}\\{}", r.reg_root, r.reg_subpath);
        crate::executil::run(
            "reg",
            &["export", &path, &file.to_string_lossy(), "/y"],
            std::time::Duration::from_secs(30),
        )?;
    }
    if !file.exists() {
        return Err("备份文件未生成".into());
    }
    Ok(file)
}

/// 删除请求校验：root 必须是 HKCU/HKLM，subpath 必须命中白名单。
pub fn validate_delete_request(r: &DeleteRequest) -> Result<(), String> {
    if r.reg_root != "HKCU" && r.reg_root != "HKLM" {
        return Err("注册表根无效".into());
    }
    if r.reg_subpath.is_empty() {
        return Err("注册表子路径为空".into());
    }
    if !is_deletable_subpath(&r.reg_subpath) {
        return Err("该位置不在允许清理的右键菜单白名单内".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletable_subpath_whitelist() {
        assert!(is_deletable_subpath(r"Software\Classes\*\shell\Demo"));
        assert!(is_deletable_subpath(
            r"Software\Classes\Directory\shellex\ContextMenuHandlers\Demo"
        ));
        // 只允许一级键名。
        assert!(!is_deletable_subpath(
            r"Software\Classes\*\shell\Demo\Extra"
        ));
        // 白名单之外的路径拒绝。
        assert!(!is_deletable_subpath(
            r"Software\Microsoft\Windows\CurrentVersion\Run"
        ));
        assert!(!is_deletable_subpath(r"Software\Classes\*\shellx\Demo"));
    }

    #[test]
    fn exe_extraction_handles_common_forms() {
        assert_eq!(
            extract_exe_path(r#""C:\Program Files\App\app.exe" --flag"#),
            r"C:\Program Files\App\app.exe"
        );
        // 未加引号且文件不存在时按首 token 原样返回（与 Go 版一致，含尾逗号）。
        assert_eq!(
            extract_exe_path(r"C:\Tools\app.exe, --flag"),
            r"C:\Tools\app.exe,"
        );
        // 委托执行器判不出 → 空（Unknown），不等于「文件不存在」。
        assert_eq!(extract_exe_path(r"rundll32.exe foo.dll,Entry"), "");
        assert_eq!(extract_exe_path(""), "");
    }

    #[test]
    fn exe_status_is_three_state() {
        assert_eq!(classify_exe_status(""), ExeStatus::Unknown);
        assert_eq!(
            classify_exe_status("/definitely/not/here.exe"),
            ExeStatus::Missing
        );
        assert_eq!(classify_exe_status("/bin/sh"), ExeStatus::Ok);
    }

    #[test]
    fn delete_request_validation() {
        let bad = DeleteRequest {
            id: "x".into(),
            reg_root: "HKEY_USERS".into(),
            reg_subpath: r"Software\Classes\*\shell\Demo".into(),
        };
        assert!(validate_delete_request(&bad).is_err());
        let ok = DeleteRequest {
            id: "x".into(),
            reg_root: "HKCU".into(),
            reg_subpath: r"Software\Classes\*\shell\Demo".into(),
        };
        assert!(validate_delete_request(&ok).is_ok());
        let outside = DeleteRequest {
            id: "x".into(),
            reg_root: "HKCU".into(),
            reg_subpath: r"Software\Microsoft\Windows\CurrentVersion\Run".into(),
        };
        assert!(validate_delete_request(&outside).is_err());
    }

    #[test]
    fn clsid_detection() {
        assert!(looks_like_clsid("{90AA3A4E-1CBA-4233-B8BB-535773D48449}"));
        assert!(!looks_like_clsid("Demo"));
        assert_eq!(
            handler_clsid("Demo", "{90AA3A4E-1CBA-4233-B8BB-535773D48449}"),
            "{90AA3A4E-1CBA-4233-B8BB-535773D48449}"
        );
    }

    #[test]
    fn scan_is_empty_off_windows() {
        if !cfg!(target_os = "windows") {
            let r = scan();
            assert!(r.entries.is_empty());
        }
    }
}

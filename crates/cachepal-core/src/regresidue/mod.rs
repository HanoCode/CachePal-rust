//! 注册表文件关联残留的扫描与删除（仅 Windows；平台实现在 Windows 上执行）。
//!
//! 安全声明：
//!  1. 只读扫描：扫描阶段绝不修改任何注册表键值；
//!  2. 铁证条件：关联 exe 不存在 + 非系统路径 + 非系统进程，三项全部满足才输出；
//!  3. 范围收敛：只扫 HKCR\Applications，不碰系统关键区域；
//!  4. 真实备份：删除前 reg.exe export 生成可恢复的 .reg 文件；
//!  5. 用户确认：所有删除需明确勾选。
//!
//! 注册表键无法进回收站——等价实现是「备份先行 + 备份失败整批拒绝」。

use serde::{Deserialize, Serialize};
use std::path::Path;

/// 扫描范围（只碰这一个键）。
const HKCR_APPLICATIONS: &str = "Applications";

/// 拒绝清理的系统目录（小写包含匹配，任意盘符成立）。
const SYSTEM_DIRS: &[&str] = &[
    r"\windows\system32",
    r"\windows\syswow64",
    r"\windows\system\",
    r"\windows\winsxs",
    r"\windows\servicing",
    r"\windows\assembly",
];

/// 拒绝清理的系统关键进程名。
const SYSTEM_EXES: &[&str] = &[
    "rundll32.exe",
    "svchost.exe",
    "cmd.exe",
    "powershell.exe",
    "regsvr32.exe",
    "winlogon.exe",
    "taskmgr.exe",
    "conhost.exe",
    "smss.exe",
    "lsass.exe",
    "services.exe",
    "spoolsv.exe",
    "explorer.exe",
    "csrss.exe",
    "wininit.exe",
];

/// 注册表命令中允许展开的环境变量白名单（未知变量保留原样）。
pub const KNOWN_ENV_VARS: &[&str] = &[
    "SystemRoot",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMDATA",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "TEMP",
    "TMP",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// 主键路径（HKCR\Applications\<name>）。
    pub path: String,
    /// 应用键名。
    pub name: String,
    /// 提取并展开后的 exe 路径。
    #[serde(rename = "associatedPath")]
    pub associated_path: String,
    /// 用户可见的原因说明。
    pub issue: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_paths: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeleteOutcome {
    Ok,
    Failed,
    NotFound,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResult {
    pub ok: bool,
    /// 备份 .reg 文件路径（恢复：双击导入）。
    #[serde(
        rename = "backupReg",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub backup_reg: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
}

/// 展开白名单环境变量；未知变量原样保留。
/// SystemRoot 特殊处理为 `%SystemRoot%\System32` 兜底（默认 C:\Windows）。
pub fn expand_env_vars(s: &str) -> String {
    let mut out = s.to_string();
    for v in KNOWN_ENV_VARS {
        let token = format!("%{v}%");
        if !out.contains(&token) {
            continue;
        }
        let mut val = std::env::var(v).unwrap_or_default();
        if val.is_empty() && v.eq_ignore_ascii_case("SystemRoot") {
            val = r"C:\Windows".into();
        }
        if val.is_empty() && v.eq_ignore_ascii_case("USERPROFILE") {
            val = r"C:\Users\Default".into();
        }
        if val.is_empty() && (v.eq_ignore_ascii_case("TEMP") || v.eq_ignore_ascii_case("TMP")) {
            val = r"C:\Windows\Temp".into();
        }
        out = out.replace(&token, &val);
    }
    out
}

/// 从 `shell\open\command` 命令串提取 exe 路径：
/// 带引号取引号内；否则取首 token（去尾逗号）。非 exe 形态返回空串。
pub fn extract_exe_path(command: &str) -> String {
    let command = command.trim();
    if command.is_empty() {
        return String::new();
    }
    let candidate = if let Some(rest) = command.strip_prefix('"') {
        match rest.find('"') {
            Some(end) => rest[..end].to_string(),
            None => String::new(),
        }
    } else {
        command
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches(',')
            .to_string()
    };
    if looks_like_exe_path(&candidate) {
        candidate
    } else {
        String::new()
    }
}

/// 粗判是否像 exe 路径（含 .exe 后缀或至少有路径分隔符）。
fn looks_like_exe_path(p: &str) -> bool {
    if p.is_empty() {
        return false;
    }
    let lower = p.to_ascii_lowercase();
    lower.ends_with(".exe") || p.contains('\\') || p.contains('/')
}

fn base_name(p: &str) -> String {
    match p.rfind(['\\', '/']) {
        Some(i) => p[i + 1..].to_string(),
        None => p.to_string(),
    }
}

/// 铁证四条件（全部通过才列为候选；任何不确定返回 false）：
///  1. 路径非空；
///  2. 关联 exe 在磁盘上不存在（存在 = 程序可能仍在使用）；
///  3. 路径不在系统目录（任意盘符）；
///  4. 文件名不是系统关键进程。
pub fn definitely_safe_to_delete(extracted_path: &str) -> bool {
    if extracted_path.trim().is_empty() {
        return false;
    }
    // 条件2：文件必须不存在。任何 stat 错误（权限、网络盘断开、I/O）都视为不确定。
    match std::fs::metadata(Path::new(extracted_path)) {
        Ok(_) => return false,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return false,
    }
    // 条件3：不在系统目录。
    let lower = extracted_path.to_ascii_lowercase();
    if SYSTEM_DIRS.iter().any(|d| lower.contains(d)) {
        return false;
    }
    // 条件4：不是系统关键进程。
    let base = base_name(extracted_path).to_ascii_lowercase();
    if SYSTEM_EXES.contains(&base.as_str()) {
        return false;
    }
    true
}

/// 只读枚举 HKCR\Applications，输出铁证四条件全过的残留。
/// 非 Windows 平台返回空列表（平台实现在 Windows 上执行）。
pub fn scan() -> Vec<Entry> {
    scan_with(&crate::scan::CancelToken::default(), None)
}

/// 可取消版本：每次外部 reg 查询和每个应用之间都检查取消。
/// progress(done, total, current) 在应用边界报告，调用方按 100ms 节流。
pub fn scan_with(
    cancel: &crate::scan::CancelToken,
    progress: Option<&dyn Fn(usize, usize, &str)>,
) -> Vec<Entry> {
    if !cfg!(target_os = "windows") {
        return Vec::new();
    }
    let Ok(names) = reg_query_sub_keys_with(HKCR_APPLICATIONS, cancel) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = Vec::new();
    let mut seen_exe: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let total = names.len();
    for (index, app_name) in names.into_iter().enumerate() {
        if cancel.is_cancelled() {
            return Vec::new();
        }
        if let Some(report) = progress {
            report(index, total, &app_name);
        }
        let Ok(cmd) =
            reg_query_value_with(HKCR_APPLICATIONS, &app_name, r"shell\open\command", cancel)
        else {
            continue;
        };
        let exe = expand_env_vars(&extract_exe_path(&cmd));
        if !definitely_safe_to_delete(&exe) {
            continue;
        }
        let key_path = format!(r"HKEY_CLASSES_ROOT\{HKCR_APPLICATIONS}\{app_name}");
        let exe_lower = exe.to_ascii_lowercase();
        if let Some(&idx) = seen_exe.get(&exe_lower) {
            entries[idx].related_paths.push(key_path);
            continue;
        }
        seen_exe.insert(exe_lower, entries.len());
        entries.push(Entry {
            path: key_path,
            name: app_name,
            associated_path: exe.clone(),
            issue: format!("关联的可执行文件不存在: {exe}"),
            related_paths: Vec::new(),
        });
    }
    if let Some(report) = progress {
        report(total, total, "完成");
    }
    entries
}

fn reg_query_sub_keys_with(
    path: &str,
    cancel: &crate::scan::CancelToken,
) -> Result<Vec<String>, String> {
    let out = crate::executil::run_cancellable(
        "reg",
        &["query", &format!(r"HKEY_CLASSES_ROOT\{path}"), "/s"],
        std::time::Duration::from_secs(20),
        cancel,
    )?;
    let mut names = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix(r"HKEY_CLASSES_ROOT\") else {
            continue;
        };
        let Some(sub) = rest.strip_prefix(&format!("{path}\\")) else {
            continue;
        };
        if sub.contains('\\') {
            continue;
        }
        names.push(sub.to_string());
    }
    Ok(names)
}

fn reg_query_value_with(
    path: &str,
    name: &str,
    value_name: &str,
    cancel: &crate::scan::CancelToken,
) -> Result<String, String> {
    let out = crate::executil::run_cancellable(
        "reg",
        &[
            "query",
            &format!(r"HKEY_CLASSES_ROOT\{path}\{name}"),
            "/v",
            value_name,
        ],
        std::time::Duration::from_secs(20),
        cancel,
    )?;
    for line in out.lines() {
        let line = line.trim();
        if let Some((k, v)) = line.split_once("    ")
            && k.eq_ignore_ascii_case(value_name)
        {
            return Ok(v.trim().to_string());
        }
    }
    Err("value not found".into())
}

/// 把全部待删键经 reg.exe export 备份为单个 .reg 文件。
/// 任一键导出失败即整体失败（备份先行是删除的前置条件）。
pub fn export_backup(entries: &[Entry], backup_dir: &Path) -> Result<String, String> {
    if entries.is_empty() {
        return Err("没有待备份的条目".into());
    }
    std::fs::create_dir_all(backup_dir).map_err(|e| e.to_string())?;
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let file = backup_dir.join(format!("registry-residue-{stamp}.reg"));
    let mut keys: Vec<&str> = Vec::new();
    for e in entries {
        keys.push(&e.path);
        for r in &e.related_paths {
            keys.push(r);
        }
    }
    let mut args: Vec<String> = vec!["export".into()];
    args.extend(keys.iter().map(|s| s.to_string()));
    args.push(file.to_string_lossy().into_owned());
    args.push("/y".into());
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    crate::executil::run("reg", &refs, std::time::Duration::from_secs(60))?;
    if !file.exists() {
        return Err("备份文件未生成".into());
    }
    Ok(file.to_string_lossy().into_owned())
}

/// 删除已备份的键。备份缺失即拒绝（没有备份就没有恢复路径）。
pub fn delete(entries: &[Entry], backup_reg: &str) -> DeleteResult {
    if entries.is_empty() {
        return DeleteResult {
            ok: false,
            message: "没有待删除的条目".into(),
            ..DeleteResult::default()
        };
    }
    if backup_reg.is_empty() || !Path::new(backup_reg).exists() {
        return DeleteResult {
            ok: false,
            message: "缺少备份文件，拒绝删除（注册表键无法进回收站）".into(),
            ..DeleteResult::default()
        };
    }
    let mut deleted = 0usize;
    let mut failed = 0usize;
    let mut missing = 0usize;
    for e in entries {
        let mut keys: Vec<&str> = vec![&e.path];
        for r in &e.related_paths {
            keys.push(r);
        }
        for k in keys {
            match crate::executil::run(
                "reg",
                &["delete", k, "/f"],
                std::time::Duration::from_secs(20),
            ) {
                Ok(_) => deleted += 1,
                Err(msg) => {
                    if msg.to_ascii_lowercase().contains("cannot find") {
                        missing += 1;
                    } else {
                        failed += 1;
                    }
                }
            }
        }
    }
    if failed > 0 {
        return DeleteResult {
            ok: false,
            backup_reg: backup_reg.to_string(),
            message: format!("删除失败 {failed} 项；备份保留在 {backup_reg}"),
        };
    }
    DeleteResult {
        ok: true,
        backup_reg: backup_reg.to_string(),
        message: format!("已删除 {deleted} 个键（备份：{backup_reg}），缺失 {missing} 个"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_exe_from_quoted_and_bare_commands() {
        assert_eq!(
            extract_exe_path(r#""C:\Program Files\App\app.exe" --flag"#),
            r"C:\Program Files\App\app.exe"
        );
        assert_eq!(
            extract_exe_path(r"C:\Tools\app.exe, --flag"),
            r"C:\Tools\app.exe"
        );
        assert_eq!(extract_exe_path("notapath"), "");
        assert_eq!(extract_exe_path(""), "");
    }

    #[test]
    fn env_expansion_only_touches_whitelist() {
        let s = r"%SystemRoot%\System32\cmd.exe";
        let out = expand_env_vars(s);
        assert!(!out.contains("%SystemRoot%"));
        // 未知变量原样保留。
        assert!(expand_env_vars("%UNKNOWN%/x").contains("%UNKNOWN%"));
    }

    #[test]
    fn definitely_safe_rejects_system_paths_and_processes() {
        assert!(!definitely_safe_to_delete(""));
        assert!(!definitely_safe_to_delete(r"C:\Windows\System32\foo.exe"));
        assert!(!definitely_safe_to_delete(r"C:\Windows\System32\cmd.exe"));
        // 非系统路径且文件不存在时才算「铁证」通过（Go 版语义一致）。
        assert!(definitely_safe_to_delete(
            r"C:\Users\x\AppData\Roaming\app.exe"
        ));
    }

    #[test]
    fn delete_requires_backup_file() {
        let entries = vec![Entry {
            path: r"HKEY_CLASSES_ROOT\Applications\Demo".into(),
            name: "Demo".into(),
            associated_path: r"C:\Missing\demo.exe".into(),
            issue: "x".into(),
            related_paths: Vec::new(),
        }];
        let r = delete(&entries, "");
        assert!(!r.ok);
        assert!(r.message.contains("缺少备份"));
        let r2 = delete(&[], "/tmp/nonexistent.reg");
        assert!(!r2.ok);
    }

    #[test]
    fn scan_is_empty_off_windows() {
        if !cfg!(target_os = "windows") {
            assert!(scan().is_empty());
        }
    }
}

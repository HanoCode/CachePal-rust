//! Windows / Linux 平台卸载清单（只读复刻，静态编译检查）。
//!
//! - Windows：注册表 Uninstall 三处根（HKCU / HKLM 64/32），卸载命令只接受
//!   可信目录下非 cmd/powershell 宿主；残留按名称/bundle ID 匹配 AppData。
//! - Linux：Flatpak / Snap / 用户 AppImage 目录只读清单，全部 guide_only。

use super::{App, ScanReport, leftovers::Leftover};
use std::collections::HashSet;
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

pub const WINDOWS_UNINSTALL_ROOTS: &[&str] =
    &[r"Software\Microsoft\Windows\CurrentVersion\Uninstall"];

/// 卸载器白名单目录（系统目录、Program Files、ProgramData、用户 AppData）。
pub fn trusted_windows_uninstaller(exe: &str, base: &str) -> bool {
    let lower = exe.to_ascii_lowercase();
    // Windows 自带的 msiexec 始终可信（System32 固定路径）。
    if base.eq_ignore_ascii_case("msiexec.exe") {
        return true;
    }
    let system_dirs = [
        r"c:\windows\system32\",
        r"c:\windows\syswow64\",
        r"c:\program files\",
        r"c:\program files (x86)\",
        r"c:\programdata\",
        r"\appdata\local\",
        r"\appdata\roaming\",
    ];
    if !system_dirs
        .iter()
        .any(|d| lower.starts_with(d) || lower.contains(d))
    {
        return false;
    }
    // cmd/powershell 等宿主即使位于系统目录也拒绝，防止任意命令执行。
    let blocked_hosts = [
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "wscript.exe",
        "cscript.exe",
        "mshta.exe",
    ];
    !blocked_hosts.contains(&base.to_ascii_lowercase().as_str())
}

/// 解析注册表 UninstallString 的 argv；`"C:\a b\x.exe" --flag` 支持。
pub fn parse_windows_command(raw: &str) -> Option<Vec<String>> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let mut argv = Vec::new();
    let mut chars = raw.chars().peekable();
    loop {
        while matches!(chars.peek(), Some(c) if c.is_whitespace()) {
            chars.next();
        }
        if chars.peek().is_none() {
            break;
        }
        let mut token = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            for c in chars.by_ref() {
                if c == '"' {
                    break;
                }
                token.push(c);
            }
        } else {
            for c in chars.by_ref() {
                if c.is_whitespace() {
                    break;
                }
                token.push(c);
            }
        }
        if !token.is_empty() {
            argv.push(token);
        }
    }
    if argv.is_empty() { None } else { Some(argv) }
}

/// 从注册表命令构造受控卸载 argv；msiexec 转 /x {GUID} /qn。
pub fn official_uninstall_argv_windows(uninstall_command: &str) -> Result<Vec<String>, String> {
    let raw = uninstall_command.trim();
    if raw.is_empty() {
        return Err("该应用未提供卸载命令，请在系统设置中卸载".into());
    }
    let mut argv = parse_windows_command(raw).ok_or("卸载命令格式无法安全解析")?;
    let exe = argv[0].clone();
    let base = PathBuf::from(&exe)
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if base == "msiexec.exe" {
        let guid = argv
            .iter()
            .find_map(|a| {
                let start = a.find('{')?;
                let end = a[start..].find('}')? + start;
                if end - start == 37 {
                    Some(a[start..=end].to_string())
                } else {
                    None
                }
            })
            .ok_or("MSI 卸载标识缺失或不合法")?;
        argv = vec!["msiexec.exe".into(), "/x".into(), guid, "/qn".into()];
    }
    if !trusted_windows_uninstaller(&exe, &base) {
        return Err("卸载器不在可信目录或属于受限宿主，拒绝执行".into());
    }
    Ok(argv)
}

/// Windows 残留：按应用名 / bundle ID 匹配 AppData 两处根。
pub fn find_windows_leftovers(app: &App) -> Vec<Leftover> {
    if app.bundle_id.is_empty() {
        return Vec::new();
    }
    let base = std::env::var("APPDATA").unwrap_or_default();
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    if base.is_empty() && local.is_empty() {
        return Vec::new();
    }
    let parts = [app.name.clone(), app.bundle_id.clone()];
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for (root, label) in [(base, "Roaming 应用数据"), (local, "Local 应用数据")] {
        if root.is_empty() {
            continue;
        }
        for part in &parts {
            let candidate = PathBuf::from(&root).join(part);
            let key = candidate.to_string_lossy().into_owned();
            if !seen.insert(key) {
                continue;
            }
            if candidate.symlink_metadata().is_ok() {
                found.push(Leftover {
                    path: candidate.to_string_lossy().into_owned(),
                    location: label.into(),
                    kind: "name".into(),
                    confidence: "medium".into(),
                    reason: "根据应用名称或注册表标识匹配用户数据目录".into(),
                    selectable: false,
                });
            }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

// ---------------------------------------------------------------------------
// Linux
// ---------------------------------------------------------------------------

/// 只覆盖用户明确用于应用的常见目录，不遍历整个 home。
pub const LINUX_APPIMAGE_ROOTS: &[&str] = &["Applications", "AppImages"];

/// Linux 官方引导命令：Flatpak/Snap 可给 argv，AppImage 一律拒绝代删。
pub fn official_uninstall_argv_linux(app: &App) -> Result<Vec<String>, String> {
    if app.uninstall_mode != "guide_only" {
        return Err("应用不属于官方引导卸载模式".into());
    }
    if app.install_source.starts_with("Flatpak") && app.bundle_id.contains('.') {
        return Ok(vec![
            "flatpak".into(),
            "uninstall".into(),
            app.bundle_id.clone(),
        ]);
    }
    if app.install_source == "Snap" && app.bundle_id.starts_with("snap:") {
        return Ok(vec![
            "snap".into(),
            "remove".into(),
            app.bundle_id.trim_start_matches("snap:").to_string(),
        ]);
    }
    Err("AppImage 需要用户在文件管理器或软件中心中确认处理，CachePal 不代删文件".into())
}

fn split_command_fields(line: &str) -> Vec<String> {
    line.split('\t')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn lookup_tool(name: &str) -> Option<PathBuf> {
    for base in ["/usr/bin", "/bin", "/usr/local/bin"] {
        let p = PathBuf::from(base).join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn run_tool(tool: &PathBuf, args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new(tool)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn guide_app(name: &str, bundle_id: &str, version: &str, source: &str, guide: Vec<String>) -> App {
    App {
        name: name.into(),
        bundle_id: bundle_id.into(),
        version: version.into(),
        uninstall_mode: "guide_only".into(),
        install_source: source.into(),
        uninstall_guide: guide,
        can_uninstall: false,
        ..App::default()
    }
}

/// Linux 只读清单：Flatpak / Snap / AppImage 目录；全部 guide_only。
pub fn installed_apps_with_report_linux() -> (Vec<App>, ScanReport) {
    let mut report = ScanReport {
        roots: vec![
            "flatpak --user".into(),
            "flatpak --system".into(),
            "snap".into(),
        ],
        ..ScanReport::default()
    };
    let mut apps = Vec::new();
    apps.extend(scan_flatpak(&mut report));
    apps.extend(scan_snap(&mut report));
    if let Some(home) = std::env::var_os("HOME") {
        for relative in LINUX_APPIMAGE_ROOTS {
            let root = PathBuf::from(&home).join(relative);
            report.roots.push(root.to_string_lossy().into_owned());
            if let Ok(entries) = std::fs::read_dir(&root) {
                report.visited_roots += 1;
                for e in entries.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.to_ascii_lowercase().ends_with(".appimage") {
                        apps.push(guide_app(
                            name.trim_end_matches(".AppImage")
                                .trim_end_matches(".appimage"),
                            &format!("appimage:{name}"),
                            "",
                            "AppImage",
                            vec!["在文件管理器或软件中心中确认处理".into()],
                        ));
                        report.discovered += 1;
                    }
                }
            }
        }
    }
    apps.sort_by_key(|a| a.name.to_ascii_lowercase());
    (apps, report)
}

fn scan_flatpak(report: &mut ScanReport) -> Vec<App> {
    let Some(tool) = lookup_tool("flatpak") else {
        report.errors.push("flatpak: command not found".into());
        return Vec::new();
    };
    let Ok(out) = run_tool(
        &tool,
        &[
            "list",
            "--app",
            "--columns=application,name,version,installation",
        ],
    ) else {
        report.errors.push("flatpak: list failed".into());
        return Vec::new();
    };
    report.visited_roots += 1;
    let mut apps = Vec::new();
    let mut seen = HashSet::new();
    for line in out.lines() {
        let fields = split_command_fields(line);
        if fields.len() < 2 || fields[0] == "Application" {
            continue;
        }
        let name = fields[1].clone();
        let version = fields.get(2).cloned().unwrap_or_default();
        let installation = fields
            .get(3)
            .filter(|s| !s.is_empty())
            .map(|s| format!("Flatpak ({s})"))
            .unwrap_or_else(|| "Flatpak".into());
        if !seen.insert(fields[0].clone()) {
            continue;
        }
        apps.push(guide_app(
            &name,
            &fields[0],
            &version,
            &installation,
            vec![
                "打开软件中心或运行 Flatpak 管理器".into(),
                "使用系统提供的卸载按钮".into(),
            ],
        ));
        report.discovered += 1;
    }
    apps
}

fn scan_snap(report: &mut ScanReport) -> Vec<App> {
    let Some(tool) = lookup_tool("snap") else {
        report.errors.push("snap: command not found".into());
        return Vec::new();
    };
    let Ok(out) = run_tool(&tool, &["list"]) else {
        report.errors.push("snap: list failed".into());
        return Vec::new();
    };
    report.visited_roots += 1;
    let mut apps = Vec::new();
    let mut seen = HashSet::new();
    for line in out.lines() {
        let fields = split_command_fields(line);
        if fields.len() < 2 || fields[0] == "Name" {
            continue;
        }
        if !seen.insert(fields[0].clone()) {
            continue;
        }
        apps.push(guide_app(
            &fields[1],
            &format!("snap:{}", fields[0]),
            fields.get(2).map(String::as_str).unwrap_or(""),
            "Snap",
            vec!["打开软件中心或运行 snap remove".into()],
        ));
        report.discovered += 1;
    }
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_command_parsing_and_trust() {
        let argv = parse_windows_command(r#""C:\Program Files\App\un.exe" /S"#).unwrap();
        assert_eq!(argv[0], r"C:\Program Files\App\un.exe");
        assert_eq!(argv[1], "/S");
        assert!(trusted_windows_uninstaller(
            r"C:\Program Files\App\un.exe",
            "un.exe"
        ));
        assert!(!trusted_windows_uninstaller(
            r"C:\Windows\System32\cmd.exe",
            "cmd.exe"
        ));
        assert!(!trusted_windows_uninstaller(r"D:\Apps\un.exe", "un.exe"));
    }

    #[test]
    fn msi_command_is_normalized() {
        let argv = official_uninstall_argv_windows(
            r#"MsiExec.exe /I{12345678-1234-1234-1234-123456789012}"#,
        )
        .unwrap();
        assert_eq!(
            argv,
            vec![
                "msiexec.exe",
                "/x",
                "{12345678-1234-1234-1234-123456789012}",
                "/qn"
            ]
        );
        assert!(official_uninstall_argv_windows("").is_err());
        assert!(official_uninstall_argv_windows("cmd.exe /c evil").is_err());
    }

    #[test]
    fn linux_guide_argv_rules() {
        let flatpak = App {
            uninstall_mode: "guide_only".into(),
            install_source: "Flatpak (user)".into(),
            bundle_id: "org.example.App".into(),
            ..App::default()
        };
        assert_eq!(
            official_uninstall_argv_linux(&flatpak).unwrap(),
            vec!["flatpak", "uninstall", "org.example.App"]
        );
        let snap = App {
            uninstall_mode: "guide_only".into(),
            install_source: "Snap".into(),
            bundle_id: "snap:hello".into(),
            ..App::default()
        };
        assert_eq!(
            official_uninstall_argv_linux(&snap).unwrap(),
            vec!["snap", "remove", "hello"]
        );
        let appimage = App {
            uninstall_mode: "guide_only".into(),
            install_source: "AppImage".into(),
            bundle_id: "appimage:x.AppImage".into(),
            ..App::default()
        };
        assert!(official_uninstall_argv_linux(&appimage).is_err());
    }

    #[test]
    fn command_fields_split_on_tab() {
        let f = split_command_fields("org.a.b\tApp Name\t1.0\tuser");
        assert_eq!(f, vec!["org.a.b", "App Name", "1.0", "user"]);
    }
}

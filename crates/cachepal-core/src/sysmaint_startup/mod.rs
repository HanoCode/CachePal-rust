//! 开机启动项清单与禁用/启用（系统维护模块）。
//!
//! macOS：用户级 `~/Library/LaunchAgents` 可操作；系统级 `/Library/LaunchAgents`
//! 只读展示。禁用经 `launchctl disable` 持久化到 disabled db，重启后保持；
//! 不删除 plist、不 unload 用户数据。com.apple.* 前缀与系统路径程序只读。
//! launchctl 状态查询失败时全部锁定操作（fail-closed）。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
/// 视为系统程序的路径前缀：这些启动项只读。
const SYSTEM_PROGRAM_PREFIXES: &[&str] =
    &["/System/", "/usr/sbin/", "/usr/libexec/", "/bin/", "/sbin/"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// 用户级，可切换。
    #[default]
    User,
    /// 系统级，只读。
    System,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// launchd label / Run 值名。
    pub label: String,
    /// plist 路径 / 注册表值位置。
    pub path: String,
    /// Program / ProgramArguments[0] / Run 命令。
    pub program: String,
    #[serde(rename = "runAtLoad")]
    pub run_at_load: bool,
    /// 当前已加载（launchctl list 命中）。
    pub loaded: bool,
    /// 在 disabled db 中。
    pub disabled: bool,
    pub source: Source,
    /// 是否允许禁用/启用（user 且非系统程序）。
    #[serde(rename = "canToggle")]
    pub can_toggle: bool,
    /// launchctl 状态不可得（fail-closed，锁定操作）。
    pub unknown: bool,
    #[serde(
        rename = "appleSystem",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub apple_system: bool,
    #[serde(
        rename = "iconDataUrl",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub icon_data_url: String,
    /// 启动参数（不含程序本身）。
    #[serde(default)]
    pub arguments: String,
    /// 后台服务 / 登录项 / 启动文件夹。
    pub kind: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToggleOutcome {
    Ok,
    /// 系统级 / Unknown 锁定 / com.apple.*
    Denied,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleResult {
    pub outcome: ToggleOutcome,
    pub message: String,
}

fn run_launchctl(args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new("launchctl")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// launchctl list 里已加载的 label 集合；失败返回 None。
fn loaded_labels() -> Option<HashMap<String, bool>> {
    let out = run_launchctl(&["list"]).ok()?;
    let mut set = HashMap::new();
    for line in out.lines() {
        // 行格式：PID Status Label
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() >= 3 {
            set.insert(fields[2].to_string(), true);
        }
    }
    Some(set)
}

/// launchd disabled db 中被禁用的 label 集合；失败返回 None。
fn disabled_labels() -> Option<HashMap<String, bool>> {
    let uid = current_uid();
    let out = run_launchctl(&["print-disabled", &format!("gui/{uid}")]).ok()?;
    let mut set = HashMap::new();
    for line in out.lines() {
        // 行格式："com.example.agent" => disabled
        if line.contains("=> disabled")
            && let Some(rest) = line.trim().strip_prefix('"')
            && let Some((label, _)) = rest.split_once('"')
        {
            set.insert(label.to_string(), true);
        }
    }
    Some(set)
}

fn current_uid() -> u32 {
    unsafe { libc_uid() }
}

#[cfg(unix)]
unsafe fn libc_uid() -> u32 {
    // getuid 无失败路径。
    unsafe extern "C" {
        fn getuid() -> u32;
    }
    unsafe { getuid() }
}

#[cfg(not(unix))]
unsafe fn libc_uid() -> u32 {
    1000
}

/// 提取 `<key>K</key>` 后第一个 `<string>` 值。
fn xml_value(xml: &str, key: &str) -> String {
    let marker = format!("<key>{key}</key>");
    let Some(i) = xml.find(&marker) else {
        return String::new();
    };
    let rest = &xml[i + marker.len()..];
    let Some(s) = rest.find("<string>") else {
        return String::new();
    };
    let rest = &rest[s + "<string>".len()..];
    let Some(e) = rest.find("</string>") else {
        return String::new();
    };
    rest[..e].trim().to_string()
}

/// 提取 `<key>K</key>` 后 `<array>` 内的全部 `<string>`。
fn array_strings(xml: &str, key: &str) -> Vec<String> {
    let marker = format!("<key>{key}</key>");
    let Some(i) = xml.find(&marker) else {
        return Vec::new();
    };
    let rest = &xml[i + marker.len()..];
    let (Some(a), Some(b)) = (rest.find("<array>"), rest.find("</array>")) else {
        return Vec::new();
    };
    if b < a {
        return Vec::new();
    }
    let body = &rest[a + "<array>".len()..b];
    let mut out = Vec::new();
    let mut cursor = body;
    while let Some(s) = cursor.find("<string>") {
        let rest = &cursor[s + "<string>".len()..];
        let Some(e) = rest.find("</string>") else {
            break;
        };
        out.push(rest[..e].trim().to_string());
        cursor = &rest[e + "</string>".len()..];
    }
    out
}

/// 解析 LaunchAgents plist 的 Label / RunAtLoad / Program。
/// plist 是 XML，用简单文本提取（Label/RunAtLoad/Program/ProgramArguments）。
fn parse_plist(path: &Path, source: Source) -> Item {
    let mut item = Item {
        path: path.to_string_lossy().into_owned(),
        source,
        label: path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        run_at_load: false,
        kind: "后台服务".into(),
        ..Item::default()
    };
    let Ok(xml) = std::fs::read_to_string(path) else {
        return item;
    };
    let label = xml_value(&xml, "Label");
    if !label.is_empty() {
        item.label = label;
    }
    // RunAtLoad 在 plist 里是 <true/> 布尔标签（不是 <string>）。
    if let Some(i) = xml.find("<key>RunAtLoad</key>") {
        let rest = xml[i + "<key>RunAtLoad</key>".len()..].trim_start();
        item.run_at_load = rest.starts_with("<true/>");
    }
    let program = xml_value(&xml, "Program");
    item.program = if program.is_empty() {
        array_strings(&xml, "ProgramArguments")
            .first()
            .cloned()
            .unwrap_or_default()
    } else {
        program
    };
    let args = array_strings(&xml, "ProgramArguments");
    if args.len() > 1 {
        item.arguments = args[1..].join(" ");
    }
    if item.program.ends_with(".app/Contents/MacOS")
        || item.program.contains(".app/Contents/MacOS/")
    {
        item.kind = "登录项".into();
    }
    item
}

/// 按 com.apple.* 前缀与系统路径程序锁定条目（只读展示）。
fn lock_if_system(item: &mut Item) {
    if item.source != Source::User {
        item.can_toggle = false;
        return;
    }
    if item.label.starts_with("com.apple.") {
        item.apple_system = true;
    }
    if !item.program.is_empty()
        && SYSTEM_PROGRAM_PREFIXES
            .iter()
            .any(|p| item.program.starts_with(p))
    {
        item.apple_system = true;
    }
    item.can_toggle = !item.apple_system && !item.unknown;
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// 返回用户级 + 系统级 LaunchAgents 清单；状态查询失败时对应项 unknown=true。
pub fn scan() -> Result<Vec<Item>, String> {
    let Some(home) = home_dir() else {
        return Err("unsupported".into());
    };
    let dirs = [
        (home.join("Library/LaunchAgents"), Source::User),
        (PathBuf::from("/Library/LaunchAgents"), Source::System),
    ];
    let loaded = loaded_labels();
    let disabled = disabled_labels();
    // 任一查询失败 → 全部标 Unknown（状态不可得，操作全部锁定）。
    let state_ok = loaded.is_some() && disabled.is_some();
    let mut items = Vec::new();
    for (dir, source) in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue; // 目录不存在（多数用户没有系统级目录）不算错误
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with(".plist") && !e.file_type().map(|t| t.is_dir()).unwrap_or(true) {
                let mut item = parse_plist(&dir.join(&name), source);
                if state_ok {
                    item.loaded = loaded
                        .as_ref()
                        .map(|m| m.get(&item.label).copied().unwrap_or(false))
                        .unwrap_or(false);
                    item.disabled = disabled
                        .as_ref()
                        .map(|m| m.get(&item.label).copied().unwrap_or(false))
                        .unwrap_or(false);
                } else {
                    item.unknown = true;
                }
                lock_if_system(&mut item);
                items.push(item);
            }
        }
    }
    Ok(items)
}

/// 持久化禁用一个用户级启动项：bootout + disable。bootout 失败不阻断。
pub fn disable(item: &Item) -> ToggleResult {
    if !item.can_toggle {
        return ToggleResult {
            outcome: ToggleOutcome::Denied,
            message: "系统级启动项需要管理员权限，仅支持查看".into(),
        };
    }
    let target = format!("gui/{}/{}", current_uid(), item.label);
    let _ = run_launchctl(&["bootout", &target]);
    match run_launchctl(&["disable", &target]) {
        Ok(_) => ToggleResult {
            outcome: ToggleOutcome::Ok,
            message: format!("已禁用 {}", item.label),
        },
        Err(e) => ToggleResult {
            outcome: ToggleOutcome::Failed,
            message: e,
        },
    }
}

/// 清除 disabled 标记并立即加载（bootstrap；已加载视为成功）。
pub fn enable(item: &Item) -> ToggleResult {
    if !item.can_toggle {
        return ToggleResult {
            outcome: ToggleOutcome::Denied,
            message: "系统级启动项需要管理员权限，仅支持查看".into(),
        };
    }
    let uid = current_uid();
    let target = format!("gui/{uid}/{}", item.label);
    if let Err(e) = run_launchctl(&["enable", &target]) {
        return ToggleResult {
            outcome: ToggleOutcome::Failed,
            message: e,
        };
    }
    match run_launchctl(&["bootstrap", &format!("gui/{uid}"), &item.path]) {
        Ok(_) => {}
        Err(e) => {
            // already bootstrapped 视为成功。
            if !e.contains("already bootstrapped") {
                return ToggleResult {
                    outcome: ToggleOutcome::Failed,
                    message: e,
                };
            }
        }
    }
    ToggleResult {
        outcome: ToggleOutcome::Ok,
        message: format!("已启用 {}", item.label),
    }
}

/// Linux 等其它平台暂不做启动项管理。
pub fn scan_unsupported() -> Result<Vec<Item>, String> {
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_value_extracts_strings_and_arrays() {
        let xml = r#"<plist><dict>
        <key>Label</key><string>com.example.demo</string>
        <key>RunAtLoad</key><true/>
        <key>ProgramArguments</key>
        <array>
            <string>/usr/local/bin/demo</string>
            <string>--flag</string>
            <string>arg</string>
        </array>
        </dict></plist>"#;
        assert_eq!(xml_value(xml, "Label"), "com.example.demo");
        let args = array_strings(xml, "ProgramArguments");
        assert_eq!(args.len(), 3);
        assert_eq!(args[0], "/usr/local/bin/demo");
        let mut item = Item {
            path: "/tmp/x.plist".into(),
            source: Source::User,
            ..Item::default()
        };
        item.label = xml_value(xml, "Label");
        item.program = args[0].clone();
        item.arguments = args[1..].join(" ");
        assert_eq!(item.arguments, "--flag arg");
        let _ = &mut item;
    }

    #[test]
    fn lock_if_system_rules() {
        let mut user = Item {
            source: Source::User,
            label: "com.example.demo".into(),
            program: "/usr/local/bin/demo".into(),
            unknown: false,
            ..Item::default()
        };
        lock_if_system(&mut user);
        assert!(user.can_toggle);

        let mut apple = Item {
            source: Source::User,
            label: "com.apple.fsyncd".into(),
            program: "/usr/sbin/fskitd".into(),
            ..Item::default()
        };
        lock_if_system(&mut apple);
        assert!(apple.apple_system);
        assert!(!apple.can_toggle);

        let mut sys = Item {
            source: Source::System,
            label: "whatever".into(),
            ..Item::default()
        };
        lock_if_system(&mut sys);
        assert!(!sys.can_toggle);

        let mut unknown_state = Item {
            source: Source::User,
            label: "com.example.x".into(),
            unknown: true,
            ..Item::default()
        };
        lock_if_system(&mut unknown_state);
        assert!(!unknown_state.can_toggle);
    }

    #[test]
    fn parse_plist_falls_back_to_filename_label() {
        let p = Path::new("/tmp/not-a-plist");
        let item = parse_plist(p, Source::User);
        assert_eq!(item.label, "not-a-plist");
        assert_eq!(item.kind, "后台服务");
    }

    #[test]
    fn deny_toggle_messages() {
        let locked = Item {
            source: Source::System,
            can_toggle: false,
            ..Item::default()
        };
        let r = disable(&locked);
        assert_eq!(r.outcome, ToggleOutcome::Denied);
        let r2 = enable(&locked);
        assert_eq!(r2.outcome, ToggleOutcome::Denied);
    }
}

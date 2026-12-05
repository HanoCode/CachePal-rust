//! 应用卸载（macOS 部分）：应用清单、运行检测、官方卸载引导、残留发现、
//! 忽略孤儿与回收站卸载。Windows/Linux 清单按平台差异另行实现。

pub mod leftovers;
pub mod platforms;
pub use leftovers::*;

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// 应用清单扫描根（第二项相对 home）。
pub const SCAN_ROOTS: &[&str] = &["/Applications", "Applications"];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct App {
    pub name: String,
    /// .app 绝对路径。
    pub path: String,
    #[serde(rename = "bundleId")]
    pub bundle_id: String,
    pub version: String,
    #[serde(default, rename = "installedAt")]
    pub installed_at: String,
    #[serde(default, rename = "lastUsedAt")]
    pub last_used_at: String,
    /// 惰性统计，清单阶段可空。
    #[serde(default, rename = "sizeBytes")]
    pub size_bytes: i64,
    #[serde(default, rename = "iconDataUrl")]
    pub icon_data_url: String,
    /// 正在运行（卸载被拒绝）。
    pub running: bool,
    /// false 表示运行状态查询失败。
    #[serde(rename = "runningKnown")]
    pub running_known: bool,
    #[serde(default, rename = "metadataError")]
    pub metadata_error: String,
    /// trash_bundle | guide_only | unsupported
    #[serde(rename = "uninstallMode")]
    pub uninstall_mode: String,
    #[serde(default, rename = "installSource")]
    pub install_source: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default, rename = "installLocation")]
    pub install_location: String,
    /// Windows 注册表 Uninstall 子键名；其他平台为空。
    #[serde(default, rename = "registryKey")]
    pub registry_key: String,
    /// 应用简介（plist / 人工库 / 上游）。仅供展示，不参与卸载判定。
    #[serde(default)]
    pub description: String,
    #[serde(default, rename = "plistDescription")]
    pub plist_description: String,
    /// plist | curated | upstream | empty
    #[serde(default, rename = "descriptionSource")]
    pub description_source: String,
    #[serde(default, rename = "catalogMatch")]
    pub catalog_match: String,
    #[serde(default, rename = "uninstallGuide")]
    pub uninstall_guide: Vec<String>,
    #[serde(rename = "canUninstall")]
    pub can_uninstall: bool,
}

/// 描述应用发现过程，避免把失败误报成空结果。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub roots: Vec<String>,
    #[serde(rename = "visitedRoots")]
    pub visited_roots: i64,
    pub discovered: i64,
    #[serde(rename = "skippedMetadata")]
    pub skipped_metadata: i64,
    #[serde(default)]
    pub errors: Vec<String>,
}

/// 完全保护的 bundle ID 前缀/全名：显式列出，不做 com.apple.* 一刀切。
pub const PROTECTED_PREFIXES: &[&str] = &[
    // Apple 系统核心
    "com.apple.finder",
    "com.apple.dock",
    "com.apple.systemuiserver",
    "com.apple.loginwindow",
    "com.apple.Safari",
    "com.apple.keychainaccess",
    "com.apple.Terminal",
    "com.apple.systempreferences",
    "com.apple.mail",
    "com.apple.MobileSMS",
    "com.apple.Notes",
    "com.apple.Photos",
    "com.apple.reminders",
    "com.apple.iCal",
    "com.apple.AddressBook",
    // 密码管理器 / 凭据
    "com.1password.1password",
    "com.bitwarden.desktop",
    "com.lastpass.LastPass",
    "org.keepassxc.keepassxc",
    // 聊天 / 云盘（数据在共享容器里，卸载应用本体也不该自动带走数据）
    "com.tencent.xinWeChat",
    "com.tencent.QQ",
    "com.alibaba.DingTalk",
    "com.ss.lark",
    "com.apple.sharing",
    "com.google.drive",
];

/// 名称变体匹配的黑名单：通用词不生成变体，防误伤。
const GENERIC_NAME_WORDS: &[&str] = &[
    "app",
    "application",
    "tool",
    "tools",
    "client",
    "server",
    "setup",
    "update",
    "updater",
    "installer",
    "uninstaller",
    "helper",
    "launch",
    "browser",
    "editor",
    "player",
    "manager",
];

/// bundle ID 是否处于完全保护列表。
pub fn protected(bundle_id: &str) -> bool {
    let lower = bundle_id.to_ascii_lowercase();
    PROTECTED_PREFIXES
        .iter()
        .any(|p| lower.starts_with(p) || lower == *p)
}

/// 生成保守名称变体：原名 + 去空格，仅当名称 ≥5 字符且非通用词。
pub fn name_variants(name: &str) -> Vec<String> {
    let trimmed = name.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.chars().count() < 5 || GENERIC_NAME_WORDS.contains(&lower.as_str()) {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut out = vec![trimmed.to_string()];
    seen.insert(trimmed.to_string());
    let no_space = trimmed.replace(' ', "");
    if seen.insert(no_space.clone()) {
        out.push(no_space);
    }
    out
}

/// 孤儿忽略持久化：~/.cachepal/uninstall-journals/ignored-orphans.json。
fn orphan_store_path() -> PathBuf {
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".cachepal/uninstall-journals/ignored-orphans.json"))
        .unwrap_or_else(|| PathBuf::from(".cachepal/ignored-orphans.json"))
}

fn load_ignored_orphans() -> HashSet<String> {
    std::fs::read_to_string(orphan_store_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

fn save_ignored_orphans(set: &HashSet<String>) -> Result<(), String> {
    let p = orphan_store_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut v: Vec<String> = set.iter().cloned().collect();
    v.sort();
    std::fs::write(
        &p,
        serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

pub fn is_ignored_orphan(bundle_id: &str) -> bool {
    load_ignored_orphans().contains(bundle_id)
}

/// 把 bundle ID 加入忽略列表；空 ID 返回 false。
pub fn mark_ignored_orphan(bundle_id: &str) -> bool {
    if bundle_id.trim().is_empty() {
        return false;
    }
    let mut set = load_ignored_orphans();
    if !set.insert(bundle_id.to_string()) {
        return true;
    }
    save_ignored_orphans(&set).is_ok()
}

/// `plutil -convert xml1` 读取 Info.plist；失败返回 None。
fn plutil_xml(plist: &Path) -> Option<String> {
    let out = std::process::Command::new("plutil")
        .args(["-convert", "xml1", "-o", "-"])
        .arg(plist)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// 提取 plist XML 中 `<key>K</key>` 后的第一个 `<string>`。
pub fn extract_plist_string(xml: &str, key: &str) -> String {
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

/// 读取一个 .app bundle 的元数据。缺失 CFBundleIdentifier 时不可卸载。
pub fn read_app_bundle(path: &Path) -> App {
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut app = App {
        name: name.clone(),
        path: path.to_string_lossy().into_owned(),
        uninstall_mode: "trash_bundle".into(),
        install_source: "macOS application bundle".into(),
        can_uninstall: true,
        description: name.clone(),
        description_source: "empty".into(),
        ..App::default()
    };
    if let Ok(info) = std::fs::metadata(path) {
        let date = info
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .and_then(|d| {
                chrono::DateTime::<chrono::Utc>::from_timestamp(d.as_secs() as i64, 0)
                    .map(|t| t.format("%Y-%m-%d").to_string())
            })
            .unwrap_or_default();
        app.installed_at = date.clone();
        app.last_used_at = date;
    }
    let Some(xml) = plutil_xml(&path.join("Contents/Info.plist")) else {
        app.metadata_error = "无法读取 Contents/Info.plist".into();
        app.can_uninstall = false;
        app.uninstall_mode = "unsupported".into();
        return app;
    };
    app.bundle_id = extract_plist_string(&xml, "CFBundleIdentifier");
    app.version = extract_plist_string(&xml, "CFBundleShortVersionString");
    app.plist_description = extract_plist_string(&xml, "NSHumanReadableDescription");
    if app.bundle_id.is_empty() {
        app.metadata_error = "Info.plist 缺少 CFBundleIdentifier".into();
        app.can_uninstall = false;
        app.uninstall_mode = "unsupported".into();
        return app;
    }
    if protected(&app.bundle_id) {
        app.can_uninstall = false;
        app.uninstall_mode = "guide_only".into();
        app.uninstall_guide = vec!["该应用属于系统核心或敏感数据类，CachePal 不提供卸载".into()];
    }
    if !app.plist_description.is_empty() {
        app.description = app.plist_description.clone();
        app.description_source = "plist".into();
    }
    app
}

/// 发现两个扫描根下的一级 .app bundle；保留诊断以区分空机器与不可读根。
pub fn installed_apps_with_report() -> (Vec<App>, ScanReport) {
    let mut report = ScanReport::default();
    let mut apps: Vec<App> = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut seen = HashSet::new();
    for root in SCAN_ROOTS {
        let dir = if Path::new(root).is_absolute() {
            PathBuf::from(root)
        } else {
            home.as_ref()
                .map(|h| h.join(root))
                .unwrap_or_else(|| PathBuf::from(root))
        };
        report.roots.push(dir.to_string_lossy().into_owned());
        let Ok(entries) = std::fs::read_dir(&dir) else {
            report
                .errors
                .push(format!("{}: 无法读取目录", dir.display()));
            continue;
        };
        report.visited_roots += 1;
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) || !name.ends_with(".app") {
                continue;
            }
            let path = dir.join(&name);
            if !seen.insert(path.clone()) {
                report.skipped_metadata += 1;
                continue;
            }
            apps.push(read_app_bundle(&path));
            report.discovered += 1;
        }
    }
    apps.sort_by(|a, b| a.name.cmp(&b.name));
    (apps, report)
}

pub fn installed_apps() -> Vec<App> {
    installed_apps_with_report().0
}

/// macOS 应用使用 CachePal 回收站卸载流程，无外部官方卸载命令。
pub fn official_uninstall_argv(_app: &App) -> Option<Vec<String>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 供 leftovers 测试共享的孤儿存储互斥锁。
    pub(crate) static ORPHAN_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    #[test]
    fn name_variants_are_conservative() {
        let v = name_variants("Google Chrome");
        assert_eq!(v.len(), 2);
        assert!(v.contains(&"GoogleChrome".to_string()));
        assert!(name_variants("App").is_empty()); // 通用词
        assert!(name_variants("Ab").is_empty()); // 太短
    }

    #[test]
    fn protected_list_matches() {
        assert!(protected("com.apple.finder"));
        assert!(protected("com.apple.Finder")); // 大小写不敏感
        assert!(protected("com.1password.1password"));
        assert!(!protected("com.apple.weather"));
        assert!(!protected("com.example.demo"));
    }

    #[test]
    fn ignored_orphans_round_trip() {
        let _g = ORPHAN_TEST_LOCK.lock().unwrap();
        let id = format!("com.test.ignored-{}", std::process::id());
        assert!(!is_ignored_orphan(&id));
        assert!(mark_ignored_orphan(&id));
        assert!(is_ignored_orphan(&id));
        assert!(!mark_ignored_orphan(""));
        std::fs::remove_file(orphan_store_path()).ok();
    }

    #[test]
    fn extract_plist_string_works() {
        let xml = "<plist><key>CFBundleIdentifier</key><string>com.example.demo</string></plist>";
        assert_eq!(
            extract_plist_string(xml, "CFBundleIdentifier"),
            "com.example.demo"
        );
        assert_eq!(extract_plist_string(xml, "Missing"), "");
    }
}

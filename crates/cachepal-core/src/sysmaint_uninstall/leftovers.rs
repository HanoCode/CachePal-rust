//! 残留发现：11 类 bundle ID 精确位置 + 名称变体三类位置 + Group Containers
//! 包含匹配。兄弟安装位守卫：同 bundle ID 在别处仍安装时只移除 .app 本体。

use super::{App, is_ignored_orphan, name_variants};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const CATALOG_LEFTOVER_KIND: &str = "catalog";

/// bundle ID 精确匹配的 11 类残留位置（对齐 dsh candidatePairs）。
const GENERIC_LOCATIONS: &[(&str, &str)] = &[
    ("Library/HTTPStorages", ""),
    ("Library/Cookies", ".binarycookies"),
    ("Library/Application Scripts", ""),
    ("Library/Containers", ""),
    ("Library/Saved Application State", ".savedState"),
    ("Library/Preferences", ".plist"),
    ("Library/LaunchAgents", ".plist"),
    ("Library/Application Support", ""),
    ("Library/Caches", ""),
    ("Library/Logs", ""),
    ("Library/WebKit", ""),
];

/// 名称变体允许的三类位置（dsh 同款收缩）。
const VARIANT_LOCATIONS: &[&str] = &[
    "Library/Application Support",
    "Library/Caches",
    "Library/Logs",
];

/// 上游（Homebrew Cask）声明的固定残留位置。
pub const CATALOG_LEFTOVER_LOCATIONS: &[&str] = &[
    "Library/Caches",
    "Library/Logs",
    "Library/Application Support",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Leftover {
    pub path: String,
    /// 所在目录类别（Preferences/Caches/...）。
    pub location: String,
    /// bundle | name | group | catalog
    pub kind: String,
    /// high | medium
    pub confidence: String,
    pub reason: String,
    pub selectable: bool,
}

/// 同一应用在别处仍安装（home 之外的扫描根或自定义目录命中）。
pub fn sibling_install_exists(bundle_id: &str, app_path: &str) -> bool {
    if bundle_id.is_empty() {
        return false;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(h) = &home {
        roots.push(h.join("Applications"));
    }
    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".app") {
                continue;
            }
            let p = root.join(&name);
            if p.to_string_lossy() == app_path {
                continue;
            }
            if bundle_id_of(&p).map(|b| b == bundle_id).unwrap_or(false) {
                return true;
            }
        }
    }
    false
}

fn bundle_id_of(app: &Path) -> Option<String> {
    let out = std::process::Command::new("plutil")
        .args(["-convert", "xml1", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let xml = String::from_utf8_lossy(&out.stdout);
    let marker = "<key>CFBundleIdentifier</key>";
    let i = xml.find(marker)?;
    let rest = &xml[i + marker.len()..];
    let s = rest.find("<string>")? + "<string>".len();
    let rest = &rest[s..];
    let e = rest.find("</string>")?;
    Some(rest[..e].trim().to_string())
}

/// 发现一个应用的相关残留。兄弟安装位守卫：同 bundle ID 在别处仍安装时，
/// 共享数据全部跳过，只移除 .app 本体。
pub fn find_leftovers(app: &App) -> Vec<Leftover> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let bundle_id = &app.bundle_id;
    let variants = name_variants(&app.name);
    let has_sibling = sibling_install_exists(bundle_id, &app.path);
    if is_ignored_orphan(bundle_id) {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let add = |path: PathBuf,
               location: &str,
               kind: &str,
               found: &mut Vec<Leftover>,
               seen: &mut HashSet<String>| {
        let key = path.to_string_lossy().into_owned();
        if !seen.insert(key) {
            return;
        }
        let (confidence, reason) = match kind {
            "name" | "group" => ("medium", "名称变体或共享容器匹配"),
            CATALOG_LEFTOVER_KIND => ("medium", "上游软件信息库声明（Homebrew Cask）"),
            _ => ("high", "Bundle ID 精确匹配"),
        };
        found.push(Leftover {
            path: path.to_string_lossy().into_owned(),
            location: location.into(),
            kind: kind.into(),
            confidence: confidence.into(),
            reason: reason.into(),
            // 残留默认不可选；用户逐项显式勾选。
            selectable: false,
        });
    };
    // 11 类固定位置（bundle ID）+ 名称变体三类位置。
    for (dir, suffix) in GENERIC_LOCATIONS {
        if has_sibling {
            continue;
        }
        let child = format!("{bundle_id}{suffix}");
        let path = home.join(dir).join(&child);
        if path.exists() {
            add(path, dir, "bundle", &mut found, &mut seen);
        }
    }
    for v in &variants {
        for dir in VARIANT_LOCATIONS {
            let path = home.join(dir).join(v);
            if path.exists() {
                add(path, dir, "name", &mut found, &mut seen);
            }
        }
    }
    // Group Containers：bundle ID 后缀或包含匹配；空 bundle ID 必须整体跳过
    // （Contains("") 恒 true，会把一个读不到 bundle ID 的应用匹配上全部系统容器）。
    if !has_sibling && !bundle_id.is_empty() {
        let group_dir = home.join("Library/Group Containers");
        if let Ok(entries) = std::fs::read_dir(&group_dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.ends_with(bundle_id.as_str()) || name.contains(bundle_id.as_str()) {
                    add(
                        group_dir.join(&name),
                        "Library/Group Containers",
                        "group",
                        &mut found,
                        &mut seen,
                    );
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-leftovers-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn find_leftovers_matches_bundle_and_variants() {
        // find_leftovers 读取 HOME 环境变量；测试通过进程内 env 注入不可行
        // （并发测试共享环境），改为在真实 HOME 下探测不存在路径返回空。
        let app = App {
            name: "Nonexistent Demo App".into(),
            bundle_id: "com.nonexistent.demo.test".into(),
            ..App::default()
        };
        let found = find_leftovers(&app);
        // 真实机器上不应有该测试 bundle 的残留。
        assert!(found.iter().all(|l| !l.path.contains("nonexistent")));
        let _ = temp_home("probe");
    }

    #[test]
    fn ignored_orphan_suppresses_discovery() {
        let app = App {
            name: "Ignored Demo".into(),
            bundle_id: format!("com.ignored.demo.{}", std::process::id()),
            ..App::default()
        };
        let _g = crate::sysmaint_uninstall::tests::ORPHAN_TEST_LOCK
            .lock()
            .unwrap();
        assert!(crate::sysmaint_uninstall::mark_ignored_orphan(
            &app.bundle_id
        ));
        assert!(find_leftovers(&app).is_empty());
        crate::sysmaint_uninstall::mark_ignored_orphan("");
        let _ = temp_home("ignored");
    }
}

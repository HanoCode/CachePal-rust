//! AI Agent 注册表、安装检测与本地数据扫描。
//!
//! 对齐 Go `internal/core/aiagent`：检测信号（env/path/bin/app）任一命中即
//! 视为已安装；空壳目录（只剩 logs/skills 等卸载残留）不算已安装；扫描只读
//! 测量，目录不存在是常态，逐项容错不中断。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub mod mcp;
mod registry_data;
use registry_data::{catalog_entries, handmade_slug, handwritten_agents, local_logos};

/// Agent 运行期留下的目录名：目录只剩这些时不算还装着。
const LEFTOVER_DIRS: &[&str] = &["logs", "log", "debug", "diagnostics", "cache", "skills"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Target {
    pub id: String,
    pub name: String,
    pub desc: String,
    /// rule.Risk 的 7 级之一（字符串形式）。
    pub risk: String,
    pub path: String,
    #[serde(default)]
    pub glob: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Agent {
    pub key: String,
    pub name: String,
    pub desc: String,
    pub icon: String,
    #[serde(rename = "homePath")]
    pub home_path: String,
    #[serde(rename = "detectEnv", default)]
    pub detect_env: Vec<String>,
    #[serde(rename = "detectPaths", default)]
    pub detect_paths: Vec<String>,
    #[serde(rename = "detectBins", default)]
    pub detect_bins: Vec<String>,
    #[serde(rename = "detectApps", default)]
    pub detect_apps: Vec<String>,
    #[serde(default)]
    pub targets: Vec<Target>,
    #[serde(default)]
    pub logo: String,
    #[serde(rename = "catalogOnly", default)]
    pub catalog_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    #[serde(rename = "agentKey")]
    pub agent_key: String,
    #[serde(rename = "targetID")]
    pub target_id: String,
    pub name: String,
    pub desc: String,
    pub risk: String,
    pub path: String,
    pub paths: Vec<String>,
    #[serde(rename = "sizeBytes")]
    pub size_bytes: i64,
    #[serde(rename = "fileCount")]
    pub file_count: i64,
    /// 关联路径中最新文件 mtime 距今天数；-1 表示没有可读取的 mtime。
    #[serde(rename = "lastFileActivityDaysAgo")]
    pub last_file_activity_days_ago: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentScan {
    pub key: String,
    pub name: String,
    pub desc: String,
    pub icon: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub logo: String,
    pub installed: bool,
    #[serde(rename = "homePath")]
    pub home_path: String,
    pub items: Vec<Item>,
    #[serde(rename = "totalBytes")]
    pub total_bytes: i64,
    #[serde(rename = "scannedAt")]
    pub scanned_at: String,
    /// 所有条目中最近一次文件活动距今天数；-1 表示未知。
    #[serde(rename = "lastFileActivityDaysAgo")]
    pub last_file_activity_days_ago: i64,
}

/// Electron（VSCode 系）应用数据目录的可清理目标。
pub fn electron_targets(base: &str) -> Vec<Target> {
    let t = |id: &str, name: &str, desc: &str, risk: &str, sub: &str| Target {
        id: id.into(),
        name: name.into(),
        desc: desc.into(),
        risk: risk.into(),
        path: format!("{base}/{sub}"),
        glob: String::new(),
    };
    vec![
        t(
            "cached-data",
            "IDE 编译缓存",
            "各版本留下的代码缓存，旧版本的已经用不上，会重新生成",
            "safe",
            "CachedData",
        ),
        t(
            "cache",
            "内置网页缓存",
            "内置页面的网页缓存，需要时会重新下载",
            "safe",
            "Cache",
        ),
        t(
            "code-cache",
            "内置网页代码缓存",
            "内置页面的脚本编译缓存，需要时会重新生成",
            "safe",
            "Code Cache",
        ),
        t(
            "gpu-cache",
            "GPU 缓存",
            "渲染缓存，需要时会重新生成",
            "safe",
            "GPUCache",
        ),
        t(
            "dawn-cache",
            "图形缓存",
            "WebGPU 图形缓存，需要时会重新生成",
            "safe",
            "DawnGraphiteCache",
        ),
        t(
            "dawn-webgpu-cache",
            "WebGPU 缓存",
            "WebGPU 着色缓存，需要时会重新生成",
            "safe",
            "DawnWebGPUCache",
        ),
        t(
            "vsix-cache",
            "扩展下载缓存",
            "已安装扩展的安装包缓存，删后按需重新下载",
            "safe",
            "CachedExtensionVSIXs",
        ),
        t(
            "logs",
            "IDE 日志",
            "每次启动写下的诊断记录，正在用的那份会保留",
            "confirm",
            "logs",
        ),
        t(
            "crashpad",
            "崩溃转储",
            "崩溃报告，仅用于排查问题",
            "safe",
            "Crashpad",
        ),
        t(
            "service-worker",
            "离线数据",
            "内置页面为离线打开存下的数据，会重新缓存",
            "safe",
            "Service Worker",
        ),
        t(
            "backups",
            "代码改动快照",
            "Agent 改代码前存下的备份，用来撤回它的修改",
            "regret",
            "Backups",
        ),
        t(
            "local-storage",
            "界面与会话数据",
            "内置页面的本地存储（含对话数据），清后需重新登录",
            "sensitive",
            "Local Storage",
        ),
        t(
            "web-storage",
            "网页存储",
            "内置页面的网页数据（含对话数据），清后需重新登录",
            "sensitive",
            "WebStorage",
        ),
    ]
}

#[derive(Debug, Clone)]
struct CatalogEntry {
    key: String,
    slug: String,
    name: String,
    desc: String,
    #[allow(dead_code)]
    kind: String,
    home_path: String,
    paths: Vec<String>,
    bins: Vec<String>,
    apps: Vec<String>,
    catalog_only: bool,
}

/// 返回内置 agent 注册表；手写条目 + 网站目录（名称/描述权威）合并。
pub fn registry() -> Vec<Agent> {
    let mut agents = handwritten_agents();
    let entries = catalog_entries();
    let by_slug: HashMap<&str, &CatalogEntry> =
        entries.iter().map(|c| (c.slug.as_str(), c)).collect();
    let logos = local_logos();
    for a in &mut agents {
        if logos.contains(a.key.as_str()) {
            a.logo = a.key.clone();
        }
    }
    let mut covered = std::collections::HashSet::new();
    for a in &mut agents {
        if let Some(slug) = handmade_slug().get(a.key.as_str())
            && let Some(c) = by_slug.get(slug)
        {
            a.name = c.name.clone();
            a.desc = c.desc.clone();
            a.logo = slug.to_string();
            covered.insert(slug.to_string());
        }
    }
    let mut used: std::collections::HashSet<String> =
        agents.iter().map(|a| a.key.clone()).collect();
    for c in entries {
        if covered.contains(&c.slug) || used.contains(&c.key) {
            continue;
        }
        used.insert(c.key.clone());
        agents.push(Agent {
            key: c.key.clone(),
            name: c.name.clone(),
            desc: c.desc.clone(),
            icon: String::new(),
            logo: c.slug.clone(),
            home_path: c.home_path.clone(),
            detect_env: Vec::new(),
            detect_paths: c.paths.clone(),
            detect_bins: c.bins.clone(),
            detect_apps: c.apps.clone(),
            targets: Vec::new(),
            catalog_only: c.catalog_only,
        });
    }
    agents
}

/// 报告 p 是否是一个 agent 真实在用的配置目录：非空壳（空目录也算，刚装好）。
pub fn real_agent_dir(p: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else {
        return false;
    };
    if !meta.is_dir() {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(p) else {
        return true; // 可读性交给后续测量，不因权限误判
    };
    let mut any = false;
    for e in entries.flatten() {
        any = true;
        let name = e.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if name == ".DS_Store" || name == "skills" {
            continue;
        }
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false)
            && LEFTOVER_DIRS.contains(&lower.as_str())
        {
            continue;
        }
        return true;
    }
    // 空目录也算（刚装好）；全部为已知残留时不算。
    !any || false
}

fn find_app(name: &str) -> String {
    if !cfg!(target_os = "macos") {
        return String::new();
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    for base in [
        PathBuf::from("/Applications"),
        home.map(|h| h.join("Applications")).unwrap_or_default(),
    ] {
        let p = base.join(format!("{name}.app"));
        if let Ok(st) = std::fs::metadata(&p)
            && st.is_dir()
        {
            return p.to_string_lossy().into_owned();
        }
    }
    String::new()
}

/// 多信号检测：任一命中即视为已安装。
pub fn detect_installed(home: &str, a: &Agent) -> bool {
    for v in &a.detect_env {
        if let Ok(p) = std::env::var(v)
            && !p.is_empty()
            && std::fs::metadata(&p).map(|m| m.is_dir()).unwrap_or(false)
        {
            return true;
        }
    }
    for p in &a.detect_paths {
        if real_agent_dir(&expand_home(p, home)) {
            return true;
        }
    }
    for b in &a.detect_bins {
        if which(b) {
            return true;
        }
    }
    for app in &a.detect_apps {
        if !find_app(app).is_empty() {
            return true;
        }
    }
    false
}

fn which(bin: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        if dir.join(bin).is_file() {
            return true;
        }
    }
    false
}

pub fn expand_home(p: &str, home: &str) -> PathBuf {
    if p == "~" {
        return PathBuf::from(home);
    }
    if let Some(rest) = p.strip_prefix("~/") {
        return Path::new(home).join(rest);
    }
    PathBuf::from(p)
}

/// 解析一个目标的命中路径：无 glob 时返回存在的 Path；有 glob 时按名排序。
pub fn resolve_target(home: &str, t: &Target) -> Vec<PathBuf> {
    let root = expand_home(&t.path, home);
    if t.glob.is_empty() {
        return if root.exists() {
            vec![root]
        } else {
            Vec::new()
        };
    }
    let pattern = match glob::Pattern::new(&root.join(&t.glob).to_string_lossy()) {
        Ok(p) => p,
        Err(_) => return Vec::new(),
    };
    let mut matches: Vec<PathBuf> = glob::glob(&root.join(&t.glob).to_string_lossy())
        .map(|paths| paths.flatten().collect())
        .unwrap_or_default();
    matches.sort();
    let _ = pattern;
    matches
}

/// 统计一个路径的大小与文件数；目录递归，内部软链不跟随不统计。
pub fn measure(root: &Path) -> (i64, i64) {
    let Ok(st) = std::fs::symlink_metadata(root) else {
        return (0, 0);
    };
    if !st.is_dir() {
        if st.file_type().is_symlink() {
            return (0, 0);
        }
        return (st.len() as i64, 1);
    }
    let mut size = 0i64;
    let mut files = 0i64;
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_symlink() {
            continue;
        }
        if entry.file_type().is_file()
            && let Ok(meta) = entry.metadata()
        {
            files += 1;
            size += meta.len() as i64;
        }
    }
    (size, files)
}

fn newest_mtime(root: &Path) -> Option<std::time::SystemTime> {
    let mut newest = std::fs::symlink_metadata(root)
        .ok()
        .and_then(|m| m.modified().ok());
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_symlink() {
            continue;
        }
        if let Ok(metadata) = entry.metadata()
            && let Ok(mtime) = metadata.modified()
            && newest.is_none_or(|current| mtime > current)
        {
            newest = Some(mtime);
        }
    }
    newest
}

fn days_ago(mtime: Option<std::time::SystemTime>) -> i64 {
    let Some(mtime) = mtime else { return -1 };
    let age = std::time::SystemTime::now()
        .duration_since(mtime)
        .unwrap_or_default();
    age.as_secs() as i64 / 86_400
}

/// 扫描一个 agent：检测安装状态，逐目标测量；空目标不上清单。
pub fn scan(home: &str, a: &Agent) -> AgentScan {
    let mut out = AgentScan {
        key: a.key.clone(),
        name: a.name.clone(),
        desc: a.desc.clone(),
        icon: a.icon.clone(),
        logo: a.logo.clone(),
        installed: detect_installed(home, a),
        home_path: a.home_path.clone(),
        items: Vec::new(),
        total_bytes: 0,
        scanned_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        last_file_activity_days_ago: -1,
    };
    if !out.installed {
        return out;
    }
    for t in &a.targets {
        let paths = resolve_target(home, t);
        if paths.is_empty() {
            continue;
        }
        let mut size = 0i64;
        let mut files = 0i64;
        for p in &paths {
            let (s, c) = measure(p);
            size += s;
            files += c;
        }
        if size == 0 && files == 0 {
            continue;
        }
        out.total_bytes += size;
        let activity = days_ago(newest_mtime(&paths[0]));
        out.last_file_activity_days_ago = match (out.last_file_activity_days_ago, activity) {
            (-1, value) => value,
            (current, value) => current.min(value),
        };
        out.items.push(Item {
            agent_key: a.key.clone(),
            target_id: t.id.clone(),
            name: t.name.clone(),
            desc: t.desc.clone(),
            risk: t.risk.clone(),
            path: paths[0].to_string_lossy().into_owned(),
            paths: paths
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            size_bytes: size,
            file_count: files,
            last_file_activity_days_ago: activity,
        });
    }
    out.items.sort_by_key(|i| std::cmp::Reverse(i.size_bytes));
    out
}

/// 只检测注册表里的 agent 安装状态，不测量缓存/会话体积。
/// 供 UI 第一阶段快速渲染 agent 卡片；明细由 `scan_all` 异步补齐。
pub fn detect_all(home: &str, agents: &[Agent]) -> Vec<AgentScan> {
    let scanned_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    agents
        .iter()
        .map(|a| AgentScan {
            key: a.key.clone(),
            name: a.name.clone(),
            desc: a.desc.clone(),
            icon: a.icon.clone(),
            logo: a.logo.clone(),
            installed: detect_installed(home, a),
            home_path: a.home_path.clone(),
            items: Vec::new(),
            total_bytes: 0,
            scanned_at: scanned_at.clone(),
            last_file_activity_days_ago: -1,
        })
        .collect()
}

/// 扫描注册表里的全部 agent（最多 4 个 worker 并行，单次扫描内共享测量）。
pub fn scan_all(home: &str, agents: &[Agent]) -> Vec<AgentScan> {
    let measurements: std::sync::Mutex<HashMap<PathBuf, (i64, i64)>> =
        std::sync::Mutex::new(HashMap::new());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: std::sync::Mutex<Vec<Option<AgentScan>>> =
        std::sync::Mutex::new((0..agents.len()).map(|_| None).collect());
    let workers = 4.min(agents.len()).max(1);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if i >= agents.len() {
                        break;
                    }
                    let cached = |path: &Path| {
                        let key = path.to_path_buf();
                        let mut map = measurements.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(v) = map.get(&key) {
                            return *v;
                        }
                        let v = measure(path);
                        map.insert(key, v);
                        v
                    };
                    let a = &agents[i];
                    let mut result = AgentScan {
                        key: a.key.clone(),
                        name: a.name.clone(),
                        desc: a.desc.clone(),
                        icon: a.icon.clone(),
                        logo: a.logo.clone(),
                        installed: detect_installed(home, a),
                        home_path: a.home_path.clone(),
                        items: Vec::new(),
                        total_bytes: 0,
                        scanned_at: chrono::Utc::now()
                            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                        last_file_activity_days_ago: -1,
                    };
                    if result.installed {
                        for t in &a.targets {
                            let paths = resolve_target(home, t);
                            if paths.is_empty() {
                                continue;
                            }
                            let mut size = 0i64;
                            let mut files = 0i64;
                            for p in &paths {
                                let (s, c) = cached(p);
                                size += s;
                                files += c;
                            }
                            if size == 0 && files == 0 {
                                continue;
                            }
                            result.total_bytes += size;
                            let activity = days_ago(newest_mtime(&paths[0]));
                            result.last_file_activity_days_ago =
                                match (result.last_file_activity_days_ago, activity) {
                                    (-1, value) => value,
                                    (current, value) => current.min(value),
                                };
                            result.items.push(Item {
                                agent_key: a.key.clone(),
                                target_id: t.id.clone(),
                                name: t.name.clone(),
                                desc: t.desc.clone(),
                                risk: t.risk.clone(),
                                path: paths[0].to_string_lossy().into_owned(),
                                paths: paths
                                    .iter()
                                    .map(|p| p.to_string_lossy().into_owned())
                                    .collect(),
                                size_bytes: size,
                                file_count: files,
                                last_file_activity_days_ago: activity,
                            });
                        }
                        result
                            .items
                            .sort_by_key(|i| std::cmp::Reverse(i.size_bytes));
                    }
                    out.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(result);
                }
            });
        }
    });
    out.into_inner()
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-agents-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn registry_contains_core_agents_and_catalog() {
        let agents = registry();
        for key in [
            "claude",
            "codex",
            "gemini",
            "cursor",
            "vscode",
            "trae-trae",
            "trae-trae-cn",
        ] {
            assert!(agents.iter().any(|a| a.key == key), "{key}");
        }
        // 网站目录条目已并入。
        assert!(agents.len() > 200);
        let claude = agents.iter().find(|a| a.key == "claude").unwrap();
        assert_eq!(claude.name, "Claude Code");
        assert!(!claude.targets.is_empty());
    }

    #[test]
    fn real_agent_dir_rejects_empty_shell() {
        let home = temp_home("shell");
        let dir = home.join(".fake-agent");
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        std::fs::create_dir_all(dir.join("skills")).unwrap();
        std::fs::write(dir.join(".DS_Store"), b"").unwrap();
        assert!(!real_agent_dir(&dir));
        std::fs::write(dir.join("config.json"), b"{}").unwrap();
        assert!(real_agent_dir(&dir));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn scan_reports_installed_with_measured_items() {
        let home = temp_home("scan");
        let dir = home.join(".fake-agent/projects");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("session.json"), vec![0u8; 512]).unwrap();
        let agent = Agent {
            key: "fake-agent".into(),
            name: "Fake Agent".into(),
            desc: String::new(),
            icon: String::new(),
            home_path: "~/.fake-agent".into(),
            detect_paths: vec!["~/.fake-agent".into()],
            detect_env: Vec::new(),
            detect_bins: Vec::new(),
            detect_apps: Vec::new(),
            targets: vec![Target {
                id: "projects".into(),
                name: "会话记录".into(),
                desc: String::new(),
                risk: "sensitive".into(),
                path: "~/.fake-agent/projects".into(),
                glob: String::new(),
            }],
            logo: String::new(),
            catalog_only: false,
        };
        let result = scan(&home.to_string_lossy(), &agent);
        assert!(result.installed);
        assert_eq!(result.items.len(), 1);
        assert!(result.total_bytes >= 512);
        // 未安装时 items 为空。
        let absent = scan(&temp_home("absent").to_string_lossy(), &agent);
        assert!(!absent.installed);
        assert!(absent.items.is_empty());
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn glob_targets_expand_sorted() {
        let home = temp_home("glob");
        let dir = home.join(".fake-agent");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("logs_b.sqlite"), b"x").unwrap();
        std::fs::write(dir.join("logs_a.sqlite"), b"x").unwrap();
        let t = Target {
            id: "logs".into(),
            name: String::new(),
            desc: String::new(),
            risk: "confirm".into(),
            path: "~/.fake-agent".into(),
            glob: "logs_*.sqlite*".into(),
        };
        let paths = resolve_target(&home.to_string_lossy(), &t);
        assert_eq!(paths.len(), 2);
        assert!(paths[0].file_name().unwrap() == "logs_a.sqlite");
        std::fs::remove_dir_all(home).unwrap();
    }
}

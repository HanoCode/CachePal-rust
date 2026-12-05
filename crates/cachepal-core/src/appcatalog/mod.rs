//! 软件信息库：把上游公开软件元数据（Homebrew Cask、winget-pkgs）归一化成
//! 本地可匹配的索引，供卸载页补齐应用简介、发现上游声明的残留路径。
//!
//! 设计边界：本模块只做「数据 + 匹配」，不产生任何风险语义。上游声明的残留
//! 路径只是候选来源，最终是否可删仍由 safety 在清理管线里逐层拦截；匹配失败
//! 必须回退到「没有数据」的旧行为，绝不因为「匹配上了」放宽边界。
//!
//! 数据来源与许可证：Homebrew/homebrew-cask（BSD-2-Clause）、
//! microsoft/winget-pkgs（MIT）。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read as _;
use std::sync::{Mutex, OnceLock, RwLock};

mod curated;
mod matching;

pub use curated::curated_description;
pub use matching::{Match, MatchConfidence, Query};

/// 内置库文件的格式版本；不匹配时拒绝加载并回退到内置库。
pub const SCHEMA_VERSION: u32 = 1;

/// 内置库以 gzip 压缩的 JSON 嵌入二进制（换源只需覆盖该文件）。
const BUILTIN_CATALOG_GZ: &[u8] = include_bytes!("../../assets/appcatalog/catalog.json.gz");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Cask,
    Winget,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Cask {
    /// cask 的稳定标识（如 "aldente"），不是 bundle ID。
    #[serde(rename = "t")]
    pub token: String,
    /// cask 展示名（如 "AlDente"）。
    #[serde(rename = "n")]
    pub name: String,
    /// 该 cask 安装的 .app 名称，不含 .app 后缀。
    #[serde(rename = "a", default, skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<String>,
    /// 上游英文简介。
    #[serde(rename = "d", default, skip_serializing_if = "String::is_empty")]
    pub desc: String,
    /// 上游声明的残留路径（含 ~ 前缀），已清洗。
    #[serde(rename = "z", default, skip_serializing_if = "Vec::is_empty")]
    pub zap: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Winget {
    /// PackageIdentifier，也是 Windows 注册表 Uninstall 子键名。
    #[serde(rename = "i")]
    pub id: String,
    /// PackageName，通常与注册表 DisplayName 一致。
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "p", default, skip_serializing_if = "String::is_empty")]
    pub publisher: String,
    /// 上游英文简短描述。
    #[serde(rename = "d", default, skip_serializing_if = "String::is_empty")]
    pub short_desc: String,
    #[serde(rename = "h", default, skip_serializing_if = "String::is_empty")]
    pub homepage: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Catalog {
    pub version: u32,
    #[serde(rename = "builtAt", default)]
    pub built_at: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub casks: Vec<Cask>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub winget: Vec<Winget>,
}

/// 数据来源及其许可，用于「关于」页与设置页署名。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Source {
    pub id: Kind,
    pub name: String,
    pub url: String,
    pub license: String,
}

pub fn sources() -> Vec<Source> {
    vec![
        Source {
            id: Kind::Cask,
            name: "Homebrew Cask".into(),
            url: "https://github.com/Homebrew/homebrew-cask".into(),
            license: "BSD-2-Clause".into(),
        },
        Source {
            id: Kind::Winget,
            name: "Microsoft winget-pkgs".into(),
            url: "https://github.com/microsoft/winget-pkgs".into(),
            license: "MIT".into(),
        },
    ]
}

/// 一次加载的元信息，供设置页展示。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackMeta {
    /// builtin 或 remote。
    pub source: String,
    pub version: u32,
    #[serde(rename = "builtAt", default)]
    pub built_at: String,
    pub casks: usize,
    pub winget: usize,
    #[serde(rename = "zapPaths", default)]
    pub zap_paths: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fetched_at: String,
}

/// 当前生效的数据状态。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackStatus {
    pub active: PackMeta,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<PackMeta>,
}

/// 解码目录 JSON（gzip 已解压）。
pub fn decode_catalog(raw: &[u8]) -> Result<Catalog, String> {
    let c: Catalog = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
    if c.version != SCHEMA_VERSION {
        return Err(format!("unsupported catalog version {}", c.version));
    }
    Ok(c)
}

/// 加载内置库（解压 → 解码 → 清洗 → 建索引）。
pub fn builtin_catalog() -> Result<(Catalog, PackMeta), String> {
    let mut decoder = flate2::read::GzDecoder::new(BUILTIN_CATALOG_GZ);
    let mut raw = Vec::new();
    decoder.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let mut c = decode_catalog(&raw)?;
    clean_for_build(&mut c);
    let meta = meta_of(&c, "builtin", "");
    set_active(&meta);
    set_catalog(Some(c.clone()), "builtin");
    Ok((c, meta))
}

fn meta_of(c: &Catalog, source: &str, sum: &str) -> PackMeta {
    PackMeta {
        source: source.to_string(),
        version: c.version,
        built_at: c.built_at.clone(),
        casks: c.casks.len(),
        winget: c.winget.len(),
        zap_paths: c.casks.iter().map(|x| x.zap.len()).sum(),
        sha256: sum.to_string(),
        fetched_at: String::new(),
    }
}

fn set_active(meta: &PackMeta) {
    let mut st = status().write().unwrap_or_else(|e| e.into_inner());
    st.active = meta.clone();
}

fn status() -> &'static RwLock<PackStatus> {
    static STATUS: OnceLock<RwLock<PackStatus>> = OnceLock::new();
    STATUS.get_or_init(|| RwLock::new(PackStatus::default()))
}

/// 当前数据状态。
pub fn current_status() -> PackStatus {
    status().read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// 安装远程包（校验 SHA-256 后生效）。
pub fn set_remote_pack(raw: &[u8], expected_sha256: &str) -> Result<PackMeta, String> {
    let sum = sha256_hex(raw);
    if !expected_sha256.trim().is_empty() && !expected_sha256.trim().eq_ignore_ascii_case(&sum) {
        return Err("remote pack sha256 mismatch".into());
    }
    let mut c = decode_catalog(raw)?;
    clean_for_build(&mut c);
    let meta = meta_of(&c, "remote", &sum);
    set_catalog(Some(c), "remote");
    let mut st = status().write().unwrap_or_else(|e| e.into_inner());
    st.remote = Some(meta.clone());
    st.active = meta.clone();
    Ok(meta)
}

/// 清除远程包（回到内置库）。
pub fn clear_remote_pack() -> Result<(), String> {
    let mut st = status().write().unwrap_or_else(|e| e.into_inner());
    st.remote = None;
    drop(st);
    let _ = builtin_catalog();
    Ok(())
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(data))
}

// ---------------------------------------------------------------------------
// 索引与查询
// ---------------------------------------------------------------------------

static CATALOG: OnceLock<RwLock<Option<(Catalog, String)>>> = OnceLock::new();

fn catalog_slot() -> &'static RwLock<Option<(Catalog, String)>> {
    CATALOG.get_or_init(|| RwLock::new(None))
}

/// 用给定目录重建索引（传 None 清空索引）。
pub fn set_catalog(c: Option<Catalog>, source: &str) {
    let cleaned = c.map(|mut cat| {
        clean_for_build(&mut cat);
        cat
    });
    if let Ok(mut slot) = catalog_slot().write() {
        *slot = cleaned.map(|cat| (cat, source.to_string()));
    }
}

static INDEX: OnceLock<Mutex<Option<matching::Index>>> = OnceLock::new();

fn index_slot() -> &'static Mutex<Option<matching::Index>> {
    INDEX.get_or_init(|| Mutex::new(None))
}

/// 查询一次匹配。索引为空时返回 None（回退到旧行为）。
pub fn lookup(platform: &str, q: &Query) -> Option<Match> {
    let idx = index_slot().lock().ok()?.clone()?;
    idx.lookup(platform, q)
}

/// 刷新索引（在设置目录变更后调用）。
pub fn refresh_index() {
    let cat = catalog_slot().read().ok().and_then(|s| s.clone());
    let idx = cat.map(|(c, _)| matching::Index::build(&c));
    if let Ok(mut slot) = index_slot().lock() {
        *slot = idx;
    }
}

/// 列出 catalog 中所有记录（供设置页展示统计）。
pub fn catalog_summary() -> PackMeta {
    let cat = catalog_slot().read().ok().and_then(|s| s.clone());
    match cat {
        Some((c, source)) => meta_of(&c, &source, ""),
        None => PackMeta::default(),
    }
}

// ---------------------------------------------------------------------------
// zap 路径清洗
// ---------------------------------------------------------------------------

/// 跨应用共享的目录前缀：落在这里的条目属于多个应用，不能当作「某应用残留」。
const SHARED_ZAP_DIRS: &[&str] = &[
    "~/Library/Application Support/com.apple.sharedfilelist/",
    "~/Library/Application Support/com.apple.backgroundtaskmanagement/",
    "~/Library/Application Support/CrashReporter/",
    "~/Library/Caches/com.apple.helpd/",
    "~/Library/Caches/com.plausiblelabs.crashreporter.data/",
    "~/Library/Caches/SentryCrash/",
    "~/Library/Preferences/ByHost/",
    "/Library/LaunchAgents/",
    "/Library/Application Support/",
    "~/Library/Group Containers/",
];

/// 用户文档类目录：上游确实声明，但属于用户自己创建的内容。
const USER_DOC_DIRS: &[&str] = &[
    "~/Documents/",
    "~/Desktop/",
    "~/Downloads/",
    "~/Movies/",
    "~/Music/",
    "~/Pictures/",
    "/Users/Shared/",
];

/// 过于通用的路径末段：不可能唯一指向某个应用。
const GENERIC_ZAP_NAMES: &[&str] = &[
    "cache",
    "caches",
    "logs",
    "log",
    "temp",
    "tmp",
    "library",
    "preferences",
    "application support",
    "containers",
    "config",
    "data",
    "settings",
    "themes",
    "plugins",
    "extensions",
    "backup",
    "backups",
    "update",
    "updates",
    "crash",
    "crashes",
    "local storage",
    "indexeddb",
    "webdata",
    "saved application state",
];

/// 归一化并校验一条上游声明的残留路径；空串表示不可入库。
/// 只做纯字符串处理，不访问文件系统。
pub fn clean_zap_path(raw: &str) -> String {
    let mut p = raw.trim().replace('\r', "");
    if p.is_empty() {
        return String::new();
    }
    // 只接受以 ~ 开头的家目录路径或绝对路径；相对路径语义不明。
    if !p.starts_with('~') && !p.starts_with('/') {
        return String::new();
    }
    while p.contains("//") {
        p = p.replace("//", "/");
    }
    p = p.trim_end_matches('/').to_string();
    if p.is_empty() || p == "~" || p == "/" {
        return String::new();
    }
    // 禁止通配符与变量展开：定位到具体路径才能做身份复核。
    if p.contains(['*', '?', '[', ']', '{', '}']) || p.contains('$') {
        return String::new();
    }
    // 禁止 .. 穿越。
    if p.split('/').any(|s| s == "..") {
        return String::new();
    }
    // 禁止控制字符（远程包可能携带脏数据）。
    if p.chars().any(|c| (c as u32) < 0x20 || c as u32 == 0x7f) {
        return String::new();
    }
    // 必须至少有三级（如 ~/Library/Caches/xxx）；过浅的路径覆盖范围太大。
    let rel = p.strip_prefix("~/").unwrap_or(&p);
    if !p.starts_with('/') && rel.split('/').count() < 2 {
        return String::new();
    }
    let lower = p.to_ascii_lowercase();
    if SHARED_ZAP_DIRS
        .iter()
        .any(|prefix| lower.starts_with(&prefix.to_ascii_lowercase()))
    {
        return String::new();
    }
    if USER_DOC_DIRS
        .iter()
        .any(|prefix| lower.starts_with(&prefix.to_ascii_lowercase()))
    {
        return String::new();
    }
    let base = path_name(&p).to_ascii_lowercase();
    if base.is_empty() || base == ".app" || GENERIC_ZAP_NAMES.contains(&base.as_str()) {
        return String::new();
    }
    // 只保留「文件或应用专属目录」：末段至少 4 个字符。
    let stem = base.trim_end_matches(".plist").trim_end_matches(".app");
    if stem.chars().count() < 4 {
        return String::new();
    }
    p
}

fn path_name(p: &str) -> String {
    p.rsplit('/').next().unwrap_or("").to_string()
}

/// 对一组 zap 路径执行清洗并去重排序。
pub fn clean_zap_list(raw: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for p in raw {
        let cleaned = clean_zap_path(p);
        if cleaned.is_empty() {
            continue;
        }
        if seen.insert(cleaned.clone()) {
            out.push(cleaned);
        }
    }
    out.sort();
    out
}

/// 清洗整份目录（加载期与生成期各跑一遍）。
pub fn clean_for_build(c: &mut Catalog) {
    for cask in &mut c.casks {
        cask.zap = clean_zap_list(&cask.zap);
    }
    c.casks.retain(|x| !x.token.is_empty());
    c.winget.retain(|x| !x.id.is_empty());
}

/// 按 id / token 查找记录（设置页展示）。
pub fn find_by_id(id: &str) -> Option<(Kind, String)> {
    let cat = catalog_slot().read().ok()?.clone()?;
    let (c, _) = cat;
    let lower = id.trim().to_ascii_lowercase();
    if let Some(cask) = c
        .casks
        .iter()
        .find(|x| x.token.to_ascii_lowercase() == lower)
    {
        return Some((Kind::Cask, cask.name.clone()));
    }
    if let Some(w) = c.winget.iter().find(|x| x.id.to_ascii_lowercase() == lower) {
        return Some((Kind::Winget, w.name.clone()));
    }
    None
}

/// 已加载目录的记录数（测试与设置页展示）。
pub fn record_counts() -> (usize, usize) {
    let cat = catalog_slot().read().ok().and_then(|s| s.clone());
    match cat {
        Some((c, _)) => (c.casks.len(), c.winget.len()),
        None => (0, 0),
    }
}

/// 便于测试注入的目录快照。
pub fn catalog_snapshot() -> Option<HashMap<String, String>> {
    let cat = catalog_slot().read().ok()?.clone()?;
    let (c, _) = cat;
    let mut m = HashMap::new();
    for cask in &c.casks {
        m.insert(cask.token.clone(), cask.name.clone());
    }
    for w in &c.winget {
        m.insert(w.id.clone(), w.name.clone());
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zap_path_cleaning_rules() {
        assert_eq!(
            clean_zap_path("~/Library/Caches/com.example.app"),
            "~/Library/Caches/com.example.app"
        );
        // 相对路径丢弃。
        assert_eq!(clean_zap_path("relative/path"), "");
        // 通配符丢弃。
        assert_eq!(clean_zap_path("~/Library/Caches/*"), "");
        // 变量展开丢弃。
        assert_eq!(clean_zap_path("~/Library/$HOME/x"), "");
        // .. 穿越丢弃。
        assert_eq!(clean_zap_path("~/Library/../etc/passwd"), "");
        // 共享目录丢弃。
        assert_eq!(clean_zap_path("~/Library/Group Containers/com.foo"), "");
        // 用户文档目录丢弃。
        assert_eq!(clean_zap_path("~/Documents/com.foo"), "");
        // 通用名丢弃。
        assert_eq!(clean_zap_path("~/Library/Caches/cache"), "");
        // 层级过浅丢弃。
        assert_eq!(clean_zap_path("~/Library"), "");
        // 重复分隔符折叠、尾斜杠去掉。
        assert_eq!(
            clean_zap_path("~/Library//Caches//com.example.app/"),
            "~/Library/Caches/com.example.app"
        );
    }

    #[test]
    fn builtin_catalog_loads_and_indexes() {
        let (c, meta) = builtin_catalog().unwrap();
        assert_eq!(meta.source, "builtin");
        assert!(meta.casks > 100, "casks={}", meta.casks);
        assert!(meta.winget > 100, "winget={}", meta.winget);
        refresh_index();
        let m = lookup(
            "darwin",
            &Query {
                app_name: "Google Chrome".into(),
                ..Query::default()
            },
        );
        assert!(m.is_some(), "Google Chrome 应命中 cask");
        let counts = record_counts();
        assert_eq!(counts.0, c.casks.len());
    }

    #[test]
    fn curated_description_falls_back_through_keys() {
        assert!(curated_description("com.google.chrome", "").contains("Chrome"));
        assert!(curated_description("", "Safari.app").contains("Safari"));
        assert_eq!(curated_description("", "unknown-app"), "");
    }

    #[test]
    fn remote_pack_requires_matching_sha256() {
        let err = set_remote_pack(b"{}", "deadbeef").unwrap_err();
        assert!(err.contains("sha256"));
    }
}

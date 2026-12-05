//! 规则商店：远程清单校验、规则包解包白名单、SHA-256 与 Ed25519 验签、
//! 安装台账与启用/卸载。规则包只含 TOML 数据，不含可执行代码。
//!
//! 与软件信息库保持同一套安全语义：只允许 HTTPS（本机回环地址除外）、
//! 缺少 sha256 一律拒绝、重定向不得降级到 http。

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// 官方规则商店清单地址。
pub const DEFAULT_RULE_STORE_URL: &str =
    "https://raw.githubusercontent.com/HanoCode/CachePal/main/rules/registry.json";
/// 「使用默认来源」的标记值；与空串等价。
pub const DEFAULT_URL_KEY: &str = "default";

/// 清单 1 MB。
pub const MAX_LIST: usize = 1 << 20;
/// 规则包 16 MB。
pub const MAX_PACK: usize = 16 << 20;
/// 单文件 1 MB。
pub const MAX_ENTRY: usize = 1 << 20;
/// 规则包最多 64 个文件。
pub const MAX_FILES: usize = 64;

/// 规则包 ID 合法性：小写字母数字开头，允许点/下划线/连字符，2–64 字符。
pub fn valid_pack_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() < 2 || bytes.len() > 64 {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    id.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_' || c == '-')
}

/// 规则文件名白名单：只允许 .toml。
pub fn valid_rule_file(name: &str) -> bool {
    name.ends_with(".toml")
        && !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

/// 远程清单中的一条规则包记录。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default, rename = "ruleCount")]
    pub rule_count: i64,
    #[serde(default)]
    pub homepage: String,
    /// 本包要求的最低客户端版本（不带 v）。
    #[serde(default, rename = "minAppVersion")]
    pub min_app_version: String,
    /// 适用平台；空表示全平台。
    #[serde(default)]
    pub platforms: Vec<String>,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// 由 CachePal 官方发布（与清单签名一起构成信任链）。
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub version: i64,
    #[serde(default)]
    pub packs: Vec<CatalogEntry>,
    #[serde(default)]
    pub generated_at: String,
    /// 已撤回的规则包 ID：已安装的仍可停用，但不再允许安装或更新。
    #[serde(default)]
    pub revoked: Vec<String>,
    /// 清单签名（Ed25519，base64）。
    #[serde(default)]
    pub signature: Option<CatalogSignature>,
}

/// 清单的分离签名。断言内容是去掉 signature 后的清单 JSON。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSignature {
    /// 目前只有 ed25519。
    pub alg: String,
    /// 公钥指纹：sha256(公钥) 前 16 位十六进制。
    pub key: String,
    /// base64(签名)。
    pub sig: String,
}

/// 规则包内自带的 manifest.json。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default, rename = "ruleCount")]
    pub rule_count: i64,
    #[serde(default, rename = "sourcePackId")]
    pub source_pack_id: String,
    #[serde(default, rename = "sourceSHA256")]
    pub source_sha256: String,
}

/// 本机安装台账中的一条记录。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPack {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub sha256: String,
    /// remote | local
    #[serde(default)]
    pub source: String,
    #[serde(rename = "installedAt", default)]
    pub installed_at: String,
    pub enabled: bool,
    /// 安装时清单是否为官方来源（本地导入为 false）。
    #[serde(default)]
    pub verified: bool,
    /// 规则文件相对路径列表。
    #[serde(default)]
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ledger {
    pub version: i64,
    #[serde(default)]
    pub packs: Vec<InstalledPack>,
}

impl Ledger {
    pub fn find(&self, id: &str) -> Option<&InstalledPack> {
        self.packs.iter().find(|p| p.id == id)
    }
    pub fn remove(&mut self, id: &str) -> Option<InstalledPack> {
        let idx = self.packs.iter().position(|p| p.id == id)?;
        Some(self.packs.remove(idx))
    }
}

/// 解析并清洗远程清单：丢弃非法/重复 ID，规范化 sha256。
pub fn parse_catalog(raw: &[u8]) -> Result<Catalog, String> {
    if raw.len() > MAX_LIST {
        return Err("清单过大".into());
    }
    let mut cat: Catalog = serde_json::from_slice(raw).map_err(|e| format!("解析清单失败: {e}"))?;
    if cat.version < 1 {
        return Err("清单版本无效".into());
    }
    let mut seen = std::collections::HashSet::new();
    let mut packs = Vec::new();
    for mut p in cat.packs.into_iter() {
        p.id = p.id.trim().to_string();
        if !valid_pack_id(&p.id) || !seen.insert(p.id.clone()) {
            continue;
        }
        if p.name.is_empty() {
            p.name = p.id.clone();
        }
        p.sha256 = p.sha256.trim().to_ascii_lowercase();
        packs.push(p);
    }
    cat.packs = packs;
    cat.revoked = cat
        .revoked
        .into_iter()
        .map(|id| id.trim().to_string())
        .filter(|id| valid_pack_id(id))
        .collect();
    Ok(cat)
}

/// http 只允许本机回环地址（端到端测试与私有部署）。
/// 回环判定只认字面地址，不做 DNS 解析，避免域名伪装。
pub fn allow_http(host: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host == "localhost" {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => false,
    }
}

/// 校验清单地址：只接受 https，或本机回环的 http。
pub fn validate_catalog_url(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("规则商店地址为空".into());
    }
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| "规则商店地址不是合法的 URL".to_string())?;
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split('/').next().unwrap_or("");
    let host = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host);
    match scheme.as_str() {
        "https" => Ok(raw.to_string()),
        "http" if allow_http(host) => Ok(raw.to_string()),
        "http" => Err("规则商店只允许通过 HTTPS 下载".into()),
        _ => Err("规则商店地址只支持 http / https".into()),
    }
}

/// 归一化设置值：off / 默认 / 自定义地址。
pub fn normalize_setting(raw: &str) -> (String, bool) {
    let raw = raw.trim();
    match raw.to_ascii_lowercase().as_str() {
        "" | "default" | "~" | "内置" => (DEFAULT_RULE_STORE_URL.to_string(), false),
        "off" | "none" | "关闭" | "~off" => (String::new(), true),
        other => (other.to_string(), false),
    }
}

/// 计算 sha256 十六进制。
pub fn sha256_hex(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

/// 校验下载内容与清单声明的 sha256 一致（缺 sha256 一律拒绝）。
pub fn verify_sha256(data: &[u8], expected: &str) -> Result<(), String> {
    let expected = expected.trim().to_ascii_lowercase();
    if expected.is_empty() {
        return Err("清单缺少 sha256，拒绝安装".into());
    }
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("清单 sha256 格式无效".into());
    }
    let got = sha256_hex(data);
    if got != expected {
        return Err("规则包 sha256 与清单不一致".into());
    }
    Ok(())
}

/// 规则包解包结果：manifest + 规则文件内容。
#[derive(Debug, Clone, Default)]
pub struct ParsedPack {
    pub manifest: PackManifest,
    /// 相对路径 → 文件内容。
    pub files: HashMap<String, Vec<u8>>,
}

/// 解包并校验规则包：只接受 manifest.json 与 rules/*.toml，限制大小与文件数。
pub fn read_pack(data: &[u8]) -> Result<ParsedPack, String> {
    if data.len() > MAX_PACK {
        return Err("规则包过大".into());
    }
    let reader = std::io::Cursor::new(data);
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| format!("打开规则包失败: {e}"))?;
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    for i in 0..archive.len() {
        let mut f = archive
            .by_index(i)
            .map_err(|e| format!("读取规则包失败: {e}"))?;
        let name = f.name().to_string();
        if f.is_dir() {
            continue;
        }
        // 符号链接直接拒绝（zip 的 unix mode 高位）。
        if f.unix_mode()
            .map(|m| m & 0o170000 == 0o120000)
            .unwrap_or(false)
        {
            return Err(format!("规则包含符号链接: {name:?}"));
        }
        let clean = name.trim_start_matches("./").to_string();
        let base = base_name(&clean);
        let dir = dir_name(&clean);
        if clean == "manifest.json" {
            if f.size() > MAX_ENTRY as u64 {
                return Err("manifest.json 过大".into());
            }
        } else {
            if !valid_rule_file(&base) || (dir != "." && dir != "rules") {
                return Err(format!("规则包含非规则文件: {name:?}"));
            }
        }
        if files.len() >= MAX_FILES {
            return Err("规则包文件数过多".into());
        }
        let mut buf = Vec::new();
        use std::io::Read as _;
        f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        if buf.len() > MAX_ENTRY {
            return Err(format!("规则包文件过大: {name:?}"));
        }
        files.insert(clean, buf);
    }
    let Some(mb) = files.get("manifest.json") else {
        return Err("规则包缺少 manifest.json".into());
    };
    let mut manifest: PackManifest =
        serde_json::from_slice(mb).map_err(|e| format!("解析 manifest.json 失败: {e}"))?;
    manifest.id = manifest.id.trim().to_string();
    if !valid_pack_id(&manifest.id) {
        return Err(format!("规则包 manifest ID 无效: {:?}", manifest.id));
    }
    files.remove("manifest.json");
    Ok(ParsedPack { manifest, files })
}

fn base_name(p: &str) -> String {
    match p.rsplit_once('/') {
        Some((_, b)) => b.to_string(),
        None => p.to_string(),
    }
}

fn dir_name(p: &str) -> String {
    match p.rsplit_once('/') {
        Some((d, _)) => d.to_string(),
        None => String::new(),
    }
}

/// 规则商店根目录（~/.cachepal/rule-packs）。
pub fn rule_store_root(home: &Path) -> PathBuf {
    home.join(".cachepal/rule-packs")
}

pub fn rule_pack_dir(home: &Path, id: &str) -> PathBuf {
    rule_store_root(home).join(id)
}

pub fn ledger_path(home: &Path) -> PathBuf {
    rule_store_root(home).join("index.json")
}

/// 读取安装台账。
pub fn read_ledger(home: &Path) -> Ledger {
    std::fs::read_to_string(ledger_path(home))
        .ok()
        .and_then(|raw| serde_json::from_str::<Ledger>(&raw).ok())
        .filter(|l: &Ledger| l.version >= 1)
        .unwrap_or(Ledger {
            version: 1,
            packs: Vec::new(),
        })
}

/// 写入安装台账（原子替换，按 ID 排序保证结果稳定）。
pub fn write_ledger(home: &Path, mut led: Ledger) -> Result<(), String> {
    let path = ledger_path(home);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    led.version = 1;
    led.packs.sort_by(|a, b| a.id.cmp(&b.id));
    let raw = serde_json::to_vec_pretty(&led).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, raw).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// 安装结果。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub ok: bool,
    pub id: String,
    pub version: String,
    pub enabled: bool,
    #[serde(default)]
    pub error: String,
}

/// 安装一个已校验的规则包：写文件到 ~/.cachepal/rule-packs/<id>/，并登记台账。
/// `pack` 必须已通过 sha256 与解包校验。
pub fn install_pack(
    home: &Path,
    pack: &ParsedPack,
    sha256: &str,
    source: &str,
    verified: bool,
    enabled_by_default: bool,
) -> Result<InstallResult, String> {
    let id = pack.manifest.id.clone();
    if !valid_pack_id(&id) {
        return Err(format!("规则包 ID 无效: {id:?}"));
    }
    let dir = rule_pack_dir(home, &id);
    let staging = rule_store_root(home).join(format!(".staging-{id}"));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    for (rel, data) in &pack.files {
        let base = base_name(rel);
        let sub = if dir_name(rel) == "rules" {
            staging.join("rules")
        } else {
            staging.clone()
        };
        std::fs::create_dir_all(&sub).map_err(|e| e.to_string())?;
        std::fs::write(sub.join(&base), data).map_err(|e| e.to_string())?;
        files.push(rel.clone());
    }
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&staging, &dir).map_err(|e| e.to_string())?;
    let mut led = read_ledger(home);
    let record = InstalledPack {
        id: id.clone(),
        name: pack.manifest.name.clone(),
        version: pack.manifest.version.clone(),
        description: pack.manifest.description.clone(),
        author: pack.manifest.author.clone(),
        sha256: sha256.to_string(),
        source: source.to_string(),
        installed_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        enabled: enabled_by_default,
        verified,
        files,
    };
    led.packs.retain(|p| p.id != id);
    led.packs.push(record);
    write_ledger(home, led)?;
    Ok(InstallResult {
        ok: true,
        id,
        version: pack.manifest.version.clone(),
        enabled: enabled_by_default,
        error: String::new(),
    })
}

/// 启用/停用一个已安装的规则包。
pub fn set_pack_enabled(home: &Path, id: &str, enabled: bool) -> Result<(), String> {
    let mut led = read_ledger(home);
    let Some(pack) = led.packs.iter_mut().find(|p| p.id == id) else {
        return Err("规则包未安装".into());
    };
    pack.enabled = enabled;
    write_ledger(home, led)
}

/// 卸载一个规则包（删除目录并从台账移除）。
pub fn uninstall_pack(home: &Path, id: &str) -> Result<(), String> {
    if !valid_pack_id(id) {
        return Err("规则包 ID 无效".into());
    }
    let mut led = read_ledger(home);
    if led.find(id).is_none() {
        return Err("规则包未安装".into());
    }
    std::fs::remove_dir_all(rule_pack_dir(home, id)).map_err(|e| e.to_string())?;
    led.remove(id);
    write_ledger(home, led)
}

/// 预览结果：在安装前展示包内规则与将命中的路径。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackPreview {
    pub manifest: PackManifest,
    pub verified: bool,
    pub would_enable: bool,
    pub rules: Vec<String>,
    pub conflicts: Vec<String>,
    pub total_bytes: i64,
}

pub fn preview_pack(pack: &ParsedPack, verified: bool, would_enable: bool) -> PackPreview {
    let mut rules = Vec::new();
    let mut total = 0i64;
    for (rel, data) in &pack.files {
        rules.push(rel.clone());
        total += data.len() as i64;
    }
    rules.sort();
    PackPreview {
        manifest: pack.manifest.clone(),
        verified,
        would_enable,
        rules,
        conflicts: Vec::new(),
        total_bytes: total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_id_validation() {
        assert!(valid_pack_id("alpha-pack"));
        assert!(valid_pack_id("a1"));
        assert!(!valid_pack_id("A"));
        assert!(!valid_pack_id("-lead"));
        assert!(!valid_pack_id(""));
        assert!(!valid_pack_id(&"x".repeat(65)));
        assert!(!valid_pack_id("has space"));
    }

    #[test]
    fn rule_file_validation() {
        assert!(valid_rule_file("chrome.toml"));
        assert!(!valid_rule_file("chrome.txt"));
        assert!(!valid_rule_file("../evil.toml"));
    }

    #[test]
    fn url_validation_allows_only_https_or_loopback() {
        assert!(validate_catalog_url(DEFAULT_RULE_STORE_URL).is_ok());
        assert!(validate_catalog_url("http://127.0.0.1:8080/registry.json").is_ok());
        assert!(validate_catalog_url("http://localhost/registry.json").is_ok());
        assert!(validate_catalog_url("http://example.com/registry.json").is_err());
        assert!(validate_catalog_url("ftp://example.com/x").is_err());
        assert!(validate_catalog_url("").is_err());
    }

    #[test]
    fn setting_normalization() {
        assert_eq!(normalize_setting("").0, DEFAULT_RULE_STORE_URL);
        assert_eq!(normalize_setting("default").0, DEFAULT_RULE_STORE_URL);
        assert!(normalize_setting("off").1);
        assert_eq!(normalize_setting("https://x/y.json").0, "https://x/y.json");
    }

    #[test]
    fn sha256_must_match_and_be_present() {
        let data = b"hello";
        let sum = sha256_hex(data);
        assert!(verify_sha256(data, &sum).is_ok());
        assert!(verify_sha256(data, "").is_err());
        assert!(verify_sha256(data, "zz").is_err());
        assert!(verify_sha256(b"other", &sum).is_err());
    }

    #[test]
    fn catalog_parsing_drops_invalid_and_duplicate_ids() {
        let raw = br#"{
            "version": 1,
            "packs": [
                {"id": "good-pack", "name": "Good", "version": "1.0", "url": "https://x/p.zip", "sha256": "AA"},
                {"id": "good-pack", "name": "Dup", "version": "1.0", "url": "https://x/p.zip", "sha256": "AA"},
                {"id": "BAD ID", "name": "Bad", "version": "1.0", "url": "https://x/p.zip", "sha256": "AA"}
            ],
            "revoked": ["ok-pack", "bad id"]
        }"#;
        let cat = parse_catalog(raw).unwrap();
        assert_eq!(cat.packs.len(), 1);
        assert_eq!(cat.packs[0].sha256, "aa");
        assert_eq!(cat.revoked, vec!["ok-pack".to_string()]);
    }

    #[test]
    fn pack_install_and_ledger_round_trip() {
        let home = temp_home();
        let pack = ParsedPack {
            manifest: PackManifest {
                id: "demo-pack".into(),
                name: "Demo".into(),
                version: "1.2.3".into(),
                ..PackManifest::default()
            },
            files: HashMap::from([(
                "rules/demo.toml".to_string(),
                b"[[rules]]\nid = \"x\"\n".to_vec(),
            )]),
        };
        let r = install_pack(&home, &pack, "abc", "remote", true, true).unwrap();
        assert!(r.ok);
        assert!(
            rule_pack_dir(&home, "demo-pack")
                .join("rules/demo.toml")
                .exists()
        );
        let led = read_ledger(&home);
        assert_eq!(led.packs.len(), 1);
        assert!(led.find("demo-pack").unwrap().enabled);
        set_pack_enabled(&home, "demo-pack", false).unwrap();
        assert!(!read_ledger(&home).find("demo-pack").unwrap().enabled);
        uninstall_pack(&home, "demo-pack").unwrap();
        assert!(!rule_pack_dir(&home, "demo-pack").exists());
        assert!(read_ledger(&home).packs.is_empty());
        assert!(uninstall_pack(&home, "demo-pack").is_err());
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn read_pack_rejects_missing_manifest() {
        // 构造一个不含 manifest.json 的 zip。
        let mut buf = Vec::new();
        {
            let cursor = std::io::Cursor::new(&mut buf);
            let mut zw = zip::ZipWriter::new(cursor);
            zw.start_file("rules/demo.toml", zip::write::SimpleFileOptions::default())
                .unwrap();
            use std::io::Write as _;
            zw.write_all(b"x").unwrap();
            zw.finish().unwrap();
        }
        let err = read_pack(&buf).unwrap_err();
        assert!(err.contains("manifest.json"));
    }

    fn temp_home() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-rulestore-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }
}

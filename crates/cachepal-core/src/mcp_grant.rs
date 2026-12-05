//! MCP deletion authorization gate.
//!
//! MCP tool arguments are controlled by the model and do not constitute user consent.
//! Destructive access therefore requires a signed grant created by the GUI, bound to
//! the user's client-session nonce, with an expiry, rule allowlist and byte limit.

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

pub const GRANT_VERSION: i32 = 1;
pub const NONCE_ENV: &str = "CACHEPAL_MCP_GRANT";
const SIGNING_KEY: &[u8] = b"CachePal/mcp-delete-grant/v1";
const MAX_TTL_HOURS: i32 = 24;

/// The authorization file is kept beside app state, never in the repository.
pub fn grant_path(home: &Path) -> PathBuf {
    if let Some(dir) = std::env::var_os("CACHEPAL_STATE_DIR") {
        return PathBuf::from(dir).join("mcp-grant.json");
    }
    dirs::config_dir()
        .map(|dir| dir.join("CachePal/mcp-grant.json"))
        .unwrap_or_else(|| home.join(".cachepal/mcp-grant.json"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GrantAllowance {
    pub version: i32,
    pub enabled: bool,
    /// Empty means all rules except the risks which MCP cannot confirm.
    pub rule_allowlist: Vec<String>,
    /// Per-call byte ceiling; zero means no additional ceiling.
    pub max_bytes: i64,
    pub issued_at: String,
    pub expires_at: String,
    pub nonce: String,
    /// HMAC-SHA256 of the canonical fields below.
    pub sig: String,
}

impl Default for GrantAllowance {
    fn default() -> Self {
        Self {
            version: GRANT_VERSION,
            enabled: false,
            rule_allowlist: Vec::new(),
            max_bytes: 0,
            issued_at: String::new(),
            expires_at: String::new(),
            nonce: String::new(),
            sig: String::new(),
        }
    }
}

fn no_grant_reason() -> String {
    "MCP 删除权限未开启：请在 CachePal 的「AI 接入」面板中显式授权，授权前 cachepal_clean 一律拒绝执行（扫描与计划类工具不受影响）".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrantFile {
    pub allowance: GrantAllowance,
    pub sig: String,
}

/// Preserve Go's struct field ordering so serialized grant payloads match its format.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GrantPayload<'a> {
    version: i32,
    enabled: bool,
    rule_allowlist: &'a [String],
    max_bytes: i64,
    issued_at: &'a str,
    expires_at: &'a str,
    nonce: &'a str,
}

fn grant_payload(a: &GrantAllowance) -> Vec<u8> {
    serde_json::to_vec(&GrantPayload {
        version: a.version,
        enabled: a.enabled,
        rule_allowlist: &a.rule_allowlist,
        max_bytes: a.max_bytes,
        issued_at: &a.issued_at,
        expires_at: &a.expires_at,
        nonce: &a.nonce,
    })
    .unwrap_or_default()
}

fn sign_grant(a: &GrantAllowance) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(SIGNING_KEY).expect("fixed HMAC key is valid");
    mac.update(&grant_payload(a));
    hex::encode(mac.finalize().into_bytes())
}

fn verify_grant(a: &GrantAllowance) -> bool {
    let Ok(sig) = hex::decode(&a.sig) else {
        return false;
    };
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(SIGNING_KEY) else {
        return false;
    };
    mac.update(&grant_payload(a));
    mac.verify_slice(&sig).is_ok()
}

/// Load a grant for the current MCP process; missing nonce fails closed.
pub fn load_grant(home: &Path) -> (GrantAllowance, bool, String) {
    let nonce = std::env::var(NONCE_ENV).ok();
    load_grant_from_path(&grant_path(home), nonce.as_deref(), true)
}

/// Read the grant status for the GUI without requiring the MCP child-process nonce.
pub fn current_grant(home: &Path) -> (GrantAllowance, bool, String) {
    load_grant_from_path(&grant_path(home), None, false)
}

fn load_grant_from_path(
    path: &Path,
    session_nonce: Option<&str>,
    require_session_nonce: bool,
) -> (GrantAllowance, bool, String) {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (GrantAllowance::default(), false, no_grant_reason());
        }
        Err(error) => {
            return (
                GrantAllowance::default(),
                false,
                format!("读取 MCP 授权失败: {error}"),
            );
        }
    };
    let grant_file: GrantFile = match serde_json::from_str(&raw) {
        Ok(grant) => grant,
        Err(_) => {
            return (
                GrantAllowance::default(),
                false,
                "MCP 授权文件格式无效".into(),
            );
        }
    };
    let allowance = grant_file.allowance;
    if allowance.version != GRANT_VERSION || !allowance.enabled {
        return (GrantAllowance::default(), false, no_grant_reason());
    }
    if !verify_grant(&allowance) || grant_file.sig != allowance.sig {
        return (
            GrantAllowance::default(),
            false,
            "MCP 授权签名无效（文件被修改过），请重新在 CachePal 中开启".into(),
        );
    }
    let Ok(expires_at) = chrono::DateTime::parse_from_rfc3339(&allowance.expires_at) else {
        return (
            GrantAllowance::default(),
            false,
            "MCP 授权过期时间格式无效".into(),
        );
    };
    if chrono::Utc::now() >= expires_at.with_timezone(&chrono::Utc) {
        return (
            GrantAllowance::default(),
            false,
            "MCP 授权已过期，请重新在 CachePal 中开启".into(),
        );
    }
    if require_session_nonce && session_nonce.is_none_or(str::is_empty) {
        return (
            GrantAllowance::default(),
            false,
            "MCP 会话缺少授权 nonce，请从 CachePal 的「AI 接入」复制客户端配置并重启 agent".into(),
        );
    }
    if let Some(nonce) = session_nonce
        && nonce != allowance.nonce
    {
        return (
            GrantAllowance::default(),
            false,
            "MCP 会话 nonce 与授权不匹配，请从 CachePal 的「AI 接入」重新启动".into(),
        );
    }
    (allowance, true, String::new())
}

/// Create and atomically persist a grant from the GUI authorization flow.
pub fn write_grant(
    home: &Path,
    rule_allowlist: Vec<String>,
    max_bytes: i64,
    ttl_hours: i32,
) -> Result<String, String> {
    write_grant_to_path(
        &grant_path(home),
        rule_allowlist,
        max_bytes,
        ttl_hours,
    )
}

fn write_grant_to_path(
    path: &Path,
    rule_allowlist: Vec<String>,
    max_bytes: i64,
    ttl_hours: i32,
) -> Result<String, String> {
    if !(1..=MAX_TTL_HOURS).contains(&ttl_hours) {
        return Err(format!("MCP 授权时长必须在 1 到 {MAX_TTL_HOURS} 小时之间"));
    }
    if max_bytes < 0 {
        return Err("MCP 单次清理体积上限不能为负数".into());
    }
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|error| format!("生成 MCP 授权 nonce 失败: {error}"))?;
    let nonce = hex::encode(nonce);
    let now = chrono::Utc::now();
    let mut allowance = GrantAllowance {
        version: GRANT_VERSION,
        enabled: true,
        rule_allowlist,
        max_bytes,
        issued_at: now.to_rfc3339(),
        expires_at: (now + chrono::Duration::hours(i64::from(ttl_hours))).to_rfc3339(),
        nonce: nonce.clone(),
        sig: String::new(),
    };
    allowance.sig = sign_grant(&allowance);
    let grant_file = GrantFile {
        sig: allowance.sig.clone(),
        allowance,
    };
    let parent = path
        .parent()
        .ok_or_else(|| "授权路径没有父目录".to_string())?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    restrict_dir(parent);
    let raw = serde_json::to_vec_pretty(&grant_file).map_err(|error| error.to_string())?;
    let tmp = parent.join(".mcp-grant.json.tmp");
    let mut options = OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result: Result<(), String> = (|| {
        let mut file = options.open(&tmp).map_err(|error| error.to_string())?;
        file.write_all(&raw).map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())?;
        fs::rename(&tmp, path).map_err(|error| error.to_string())?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result?;
    restrict_file(path);
    Ok(nonce)
}

/// Revoke an existing grant. Missing files are already revoked.
pub fn revoke_grant(home: &Path) -> Result<(), String> {
    match fs::remove_file(grant_path(home)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

/// Return the valid session nonce for inclusion in the user's MCP client config.
pub fn session_nonce(home: &Path) -> Option<String> {
    let (allowance, ok, _) = current_grant(home);
    ok.then_some(allowance.nonce)
}

/// Check a selected rule against the grant's allowlist, risk and byte budget.
pub fn check_allowance(
    allowance: &GrantAllowance,
    rule_id: &str,
    risk: &str,
    bytes: i64,
) -> Result<(), String> {
    if !allowance.rule_allowlist.is_empty()
        && !allowance.rule_allowlist.iter().any(|id| id == rule_id)
    {
        return Err(format!("规则 {rule_id} 不在用户授权的规则白名单内"));
    }
    if matches!(risk, "sensitive" | "measure_only" | "protected" | "unknown") {
        return Err(format!(
            "规则 {rule_id} 的风险等级为 {risk:?}，MCP 不能代为确认，请在 CachePal 界面中处理"
        ));
    }
    if allowance.max_bytes > 0 && bytes > allowance.max_bytes {
        return Err(format!(
            "本次清理 {:.1} MB 超过用户授权的单次上限 {:.1} MB",
            bytes as f64 / 1_048_576.0,
            allowance.max_bytes as f64 / 1_048_576.0
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn restrict_dir(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn restrict_dir(_path: &Path) {}

#[cfg(unix)]
fn restrict_file(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_file(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_grant_is_not_authorized() {
        let temp = tempfile::tempdir().unwrap();
        let (grant, ok, reason) = load_grant_from_path(
            &temp.path().join("missing.json"),
            None,
            true,
        );
        assert!(!ok);
        assert!(!grant.enabled);
        assert!(reason.contains("未开启"));
    }

    #[test]
    fn valid_grant_requires_the_matching_session_nonce() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("mcp-grant.json");
        let nonce = write_grant_to_path(&path, vec!["rule-a".into()], 1024, 24).unwrap();
        let (_, allowed, _) = load_grant_from_path(&path, Some(&nonce), true);
        assert!(allowed);
        let (_, allowed, reason) = load_grant_from_path(&path, None, true);
        assert!(!allowed);
        assert!(reason.contains("缺少授权 nonce"));
        let (_, allowed, reason) = load_grant_from_path(&path, Some("wrong"), true);
        assert!(!allowed);
        assert!(reason.contains("nonce 与授权不匹配"));
    }

    #[test]
    fn edited_grant_is_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("mcp-grant.json");
        let nonce = write_grant_to_path(&path, vec!["rule-a".into()], 1024, 24).unwrap();
        let mut grant: GrantFile = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        grant.allowance.max_bytes = 9999;
        fs::write(&path, serde_json::to_vec(&grant).unwrap()).unwrap();
        let (_, allowed, reason) = load_grant_from_path(&path, Some(&nonce), true);
        assert!(!allowed);
        assert!(reason.contains("签名无效"));
    }

    #[test]
    fn expiry_and_limits_are_validated() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("mcp-grant.json");
        assert!(write_grant_to_path(&path, Vec::new(), 0, 25).is_err());
        assert!(write_grant_to_path(&path, Vec::new(), -1, 24).is_err());
        let allowance = GrantAllowance {
            rule_allowlist: vec!["rule-a".into()],
            max_bytes: 1024,
            ..GrantAllowance::default()
        };
        assert!(check_allowance(&allowance, "rule-b", "safe", 100).is_err());
        assert!(check_allowance(&allowance, "rule-a", "sensitive", 100).is_err());
        assert!(check_allowance(&allowance, "rule-a", "safe", 2048).is_err());
        assert!(check_allowance(&allowance, "rule-a", "safe", 1024).is_ok());
    }
}

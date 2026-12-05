//! 设置服务：109 字段默认值、版本迁移、原子写与权限收紧。
//!
//! 配置路径优先 `UserConfigDir/CachePal/settings.json`，失败回退
//! `~/.cachepal/settings.json`。设置含 AI API Key 等敏感值：临时文件与最终
//! 文件均为 0600，目录 0700，写入后 rename，避免半截文件或可读权限残留。

use cachepal_ai::{AiProvider, AiProviderConfig};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// 当前设置结构版本；低于此版本的文件在加载时迁移。
pub const SETTINGS_VERSION: i64 = 4;

/// 内置默认值（与 Go 版 DefaultSettings 逐字段一致）。
pub fn default_settings() -> Value {
    serde_json::from_str(DEFAULTS).unwrap_or_else(|_| json!({}))
}

const DEFAULTS: &str = r#"{
  "language": "zh-CN",
  "theme": "light",
  "closeAction": "tray",
  "defaultMethod": "trash",
  "autoClean": false,
  "autoCleanSchedule": "weekly",
  "keepRecentDays": 30,
  "notifyOnComplete": true,
  "lowDiskThresholdGb": 20,
  "customRulesDir": "~/.cachepal/rules",
  "allowBuiltinRuleEdit": false,
  "ruleStoreURL": "",
  "mouseHaloEnabled": false,
  "autoCheckUpdates": true,
  "confirmPolicy": "non-regenerable",
  "scanSystemCaches": false,
  "autoScanOnLaunch": false,
  "scanCategories": [
    "agent",
    "devtool"
  ],
  "autoStart": true,
  "scanRoots": [],
  "minItemMB": 0,
  "maxItemMB": 0,
  "budgetMaxItems": 0,
  "budgetMaxBytes": "",
  "budgetMaxSensitive": 0,
  "ignoredRuleIds": [],
  "historyRetentionDays": 90,
  "scanHistoryCount": 5,
  "scanTrendEnabled": true,
  "showUnknownItems": true,
  "timeBuckets": "[]int{0, 1, 3, 7, 14, 30, 90, 180, 365}",
  "targetFreeGB": 0,
  "agentDeepClean": false,
  "agentRetentionDays": 30,
  "agentKeepArchived": true,
  "sessionArchiveEnabled": true,
  "sessionArchiveMaxAgeDays": 30,
  "sessionArchiveMaxInactivityDays": 7,
  "sessionArchiveMaxSessionsPerAgent": 10,
  "fileArchiveEnabled": true,
  "fileArchiveMinAgeDays": 90,
  "sessionArchivePerAgent": "map[string]int{\"codex\": 14, \"claude\": 30}",
  "skillsManagement": true,
  "skillsAutoCheckUpdates": true,
  "skillDirs": [
    "~/.agents/skills",
    "~/.claude/skills",
    "~/.codex/skills",
    "~/.config/opencode/skills",
    "~/.workbuddy/skills"
  ],
  "skillIdleWindowDays": 14,
  "sizeAccounting": "reclaimable",
  "spaceReconcile": true,
  "largeFilesEnabled": true,
  "largeFileMinMB": 100,
  "largeFilesRoots": [],
  "duplicateFilesEnabled": true,
  "duplicateFileMinKB": 200,
  "duplicateFilesRoots": [],
  "duplicateKeeperRule": "shortestPath",
  "similarPhotosEnabled": true,
  "photoSimilarity": 0.92,
  "photoScanLimit": 5000,
  "appResidueEnabled": true,
  "sysmaintMetrics": true,
  "sysmaintProcess": true,
  "behaviorMonitorEnabled": false,
  "behaviorMonitorIntervalSeconds": 30,
  "behaviorMonitorMaxCpuPercent": 90.0,
  "behaviorMonitorMaxMemoryBytes": 0,
  "sysmaintStartup": true,
  "sysmaintUninstall": true,
  "sysmaintRegistry": true,
  "sysmaintContextMenu": true,
  "sysmaintSlim": true,
  "sysmaintDisk": true,
  "installerEnabled": true,
  "appCatalogURL": "",
  "aiExplain": false,
  "aiEnabled": false,
  "aiAllowToolCalling": false,
  "aiProvider": "ollama",
  "aiEndpoint": "http://127.0.0.1:11434",
  "aiModel": "",
  "aiApiKey": "",
  "aiReasoning": "default",
  "aiTemperature": "nil, // 服务商默认",
  "aiMaxTokens": "nil, // 服务商默认",
  "aiTimeoutMs": 600000,
  "aiBatchSize": 20,
  "aiCustomHeaders": "[]AiHeader{}",
  "modelPrices": "[]ModelPrice{}",
  "modelBudgetUSD": 0.0,
  "refCheckEnabled": true,
  "refCheckScope": "project",
  "refCheckBudgetMs": 2000,
  "productionGlobs": [],
  "backupLedgerPath": "~/.cachepal/backup-ledger.json",
  "cloudSyncProtected": true,
  "userDirsProtected": true,
  "allowUserDirsCleanup": false,
  "customProtectedNames": [],
  "customProtectedExts": [],
  "customProtectedPaths": [],
  "allowCleanupPaths": [],
  "linuxTrashBackend": "auto",
  "perfGate": false,
  "gateMinFreeGBScan": 5,
  "gateMinFreeGBClean": 2,
  "gateMaxLoad": 4.0,
  "gateMinMemGB": 1.0,
  "gateBatchSize": 50,
  "gateCheckIntervalMs": 1000,
  "autoCleanTime": "03:00",
  "autoCleanRiskMax": "safe",
  "autoCleanRequireIdle": true,
  "policyMaxItems": 0,
  "policyMaxBytesMB": 0,
  "policyMaxSensitive": 0,
  "settingsVersion": 4
}"#;

/// 旧版全选扫描分类；加载旧配置时迁移为新的默认集合。
const LEGACY_SCAN_CATEGORIES: &[&str] =
    &["agent", "devtool", "devenv", "browser", "system", "other"];

/// 设置服务：加载、保存、导入导出。
pub struct SettingsService {
    path: PathBuf,
    cached: Mutex<Option<Value>>,
}

impl Default for SettingsService {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsService {
    pub fn new() -> Self {
        let path = settings_path();
        Self {
            path,
            cached: Mutex::new(None),
        }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    /// 读取设置：默认值合并持久化内容，缺失或损坏时回退默认值。
    pub fn load(&self) -> Value {
        if let Ok(cache) = self.cached.lock()
            && let Some(v) = cache.as_ref()
        {
            return v.clone();
        }
        let mut merged = default_settings();
        if let Ok(raw) = std::fs::read_to_string(&self.path)
            && let Ok(stored) = serde_json::from_str::<Value>(&raw)
            && let Some(obj) = stored.as_object()
        {
            for (k, v) in obj {
                if let Some(target) = merged.as_object_mut() {
                    target.insert(k.clone(), v.clone());
                }
            }
        }
        let migrated = migrate(merged);
        if let Ok(mut cache) = self.cached.lock() {
            *cache = Some(migrated.clone());
        }
        migrated
    }

    /// 保存设置：原子写 + 0600/0700 权限。
    pub fn save(&self, mut value: Value) -> Result<(), String> {
        if let Some(obj) = value.as_object_mut() {
            obj.insert("settingsVersion".into(), json!(SETTINGS_VERSION));
        }
        let Some(parent) = self.path.parent() else {
            return Err("settings path unavailable".into());
        };
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        restrict_dir(parent);
        let raw = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        let tmp = parent.join(format!(".settings-{}.tmp", std::process::id()));
        {
            use std::io::Write as _;
            let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
            f.write_all(&raw).map_err(|e| e.to_string())?;
            f.sync_all().map_err(|e| e.to_string())?;
        }
        restrict_file(&tmp);
        std::fs::rename(&tmp, &self.path).map_err(|e| e.to_string())?;
        restrict_file(&self.path);
        if let Ok(mut cache) = self.cached.lock() {
            *cache = Some(value);
        }
        Ok(())
    }

    /// Load only the AI connection settings used by the Rig integration.
    pub fn load_ai_config(&self) -> AiProviderConfig {
        let settings = self.load();
        let provider = match settings.get("aiProvider").and_then(Value::as_str) {
            Some("openai-compatible") | Some("openai") => AiProvider::OpenAiCompatible,
            _ => AiProvider::Ollama,
        };
        AiProviderConfig {
            provider,
            endpoint: settings
                .get("aiEndpoint")
                .and_then(Value::as_str)
                .unwrap_or("http://127.0.0.1:11434")
                .to_string(),
            model: settings
                .get("aiModel")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            api_key: settings
                .get("aiApiKey")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            timeout_ms: settings
                .get("aiTimeoutMs")
                .and_then(Value::as_u64)
                .unwrap_or(cachepal_ai::AI_TIMEOUT_FLOOR_MS)
                .max(cachepal_ai::AI_TIMEOUT_FLOOR_MS),
        }
    }

    /// Load the AI transport settings used by the core explanation client.
    ///
    /// The Rig config and the core client share the same provider, endpoint, model
    /// and key, but the core client additionally honours reasoning, temperature,
    /// max tokens and custom headers, which the settings page already exposes.
    pub fn load_explain_client(&self) -> cachepal_core::explain::AiClient {
        let settings = self.load();
        let provider = match settings.get("aiProvider").and_then(Value::as_str) {
            Some("openai-compatible") | Some("openai") => "openai-compatible",
            _ => "ollama",
        };
        let mut headers = Vec::new();
        if let Some(list) = settings.get("aiCustomHeaders").and_then(Value::as_array) {
            for item in list {
                let Some(name) = item.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let Some(value) = item.get("value").and_then(Value::as_str) else {
                    continue;
                };
                let name = name.trim();
                if name.is_empty() {
                    continue;
                }
                headers.push((name.to_string(), value.to_string()));
            }
        }
        cachepal_core::explain::AiClient {
            provider: provider.to_string(),
            endpoint: settings
                .get("aiEndpoint")
                .and_then(Value::as_str)
                .unwrap_or("http://127.0.0.1:11434")
                .to_string(),
            model: settings
                .get("aiModel")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            api_key: settings
                .get("aiApiKey")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            reasoning: settings
                .get("aiReasoning")
                .and_then(Value::as_str)
                .unwrap_or("default")
                .to_string(),
            temperature: settings.get("aiTemperature").and_then(Value::as_f64),
            max_tokens: settings.get("aiMaxTokens").and_then(Value::as_i64),
            timeout: Some(std::time::Duration::from_millis(
                settings
                    .get("aiTimeoutMs")
                    .and_then(Value::as_u64)
                    .unwrap_or(cachepal_ai::AI_TIMEOUT_FLOOR_MS)
                    .max(cachepal_ai::AI_TIMEOUT_FLOOR_MS),
            )),
            headers,
        }
    }

    /// Update AI settings while preserving unrelated settings and the atomic
    /// write/permission guarantees of `save`.
    pub fn save_ai_config(&self, config: &AiProviderConfig) -> Result<(), String> {
        let mut settings = self.load();
        let obj = settings.as_object_mut().ok_or("设置格式无效")?;
        obj.insert("aiProvider".into(), json!(config.provider));
        obj.insert("aiEndpoint".into(), json!(config.endpoint));
        obj.insert("aiModel".into(), json!(config.model));
        obj.insert("aiApiKey".into(), json!(config.api_key));
        obj.insert("aiTimeoutMs".into(), json!(config.timeout_ms));
        self.save(settings)
    }

    /// 导出可迁移的清理相关设置（不含凭据）。
    pub fn export_cleanup_settings(&self) -> Value {
        let current = self.load();
        let mut out = json!({});
        for key in CLEANUP_EXPORT_KEYS {
            if let Some(v) = current.get(*key) {
                out[*key] = v.clone();
            }
        }
        out
    }

    /// 预览导入：只报告差异，不落盘。
    pub fn import_cleanup_settings_preview(&self, incoming: &Value) -> Value {
        let current = self.export_cleanup_settings();
        let mut changed = Vec::new();
        let mut added = Vec::new();
        if let Some(obj) = incoming.as_object() {
            for (k, v) in obj {
                if !CLEANUP_EXPORT_KEYS.contains(&k.as_str()) {
                    continue;
                }
                match current.get(k) {
                    Some(cur) if cur == v => {}
                    Some(_) => changed.push(k.clone()),
                    None => added.push(k.clone()),
                }
            }
        }
        json!({
            "keys": CLEANUP_EXPORT_KEYS,
            "changed": changed,
            "added": added,
            "current": current,
            "incoming": incoming,
        })
    }

    /// 应用导入：只接受白名单内的键。
    pub fn apply_cleanup_settings_import(&self, incoming: &Value) -> Result<(), String> {
        let mut merged = self.load();
        if let Some(obj) = incoming.as_object() {
            let target = merged.as_object_mut().ok_or("设置格式无效")?;
            for (k, v) in obj {
                if !CLEANUP_EXPORT_KEYS.contains(&k.as_str()) {
                    continue;
                }
                target.insert(k.clone(), v.clone());
            }
        }
        self.save(merged)
    }
}

/// 可迁移的清理相关设置键（不含 API Key 等凭据）。
const CLEANUP_EXPORT_KEYS: &[&str] = &[
    "keepRecentDays",
    "defaultMethod",
    "confirmPolicy",
    "scanCategories",
    "scanRoots",
    "minItemMB",
    "maxItemMB",
    "ignoredRuleIDs",
    "autoClean",
    "autoCleanSchedule",
    "autoCleanTime",
    "autoCleanRiskMax",
    "autoCleanRequireIdle",
    "agentDeepClean",
    "agentRetentionDays",
    "agentKeepArchived",
    "historyRetentionDays",
    "scanHistoryCount",
    "scanTrendEnabled",
    "showUnknownItems",
    "perfGate",
    "gateMinFreeGBScan",
    "gateMinFreeGBClean",
    "gateMaxLoad",
    "gateMinMemGB",
    "gateBatchSize",
    "gateCheckIntervalMs",
    "policyMaxItems",
    "policyMaxBytesMB",
    "policyMaxSensitive",
    "budgetMaxItems",
    "budgetMaxBytes",
    "budgetMaxSensitive",
    "modelBudgetUSD",
    "largeFilesEnabled",
    "largeFileMinMB",
    "largeFilesRoots",
    "duplicateFilesEnabled",
    "duplicateFileMinKB",
    "duplicateFilesRoots",
    "duplicateKeeperRule",
    "similarPhotosEnabled",
    "photoSimilarity",
    "photoScanLimit",
    "appResidueEnabled",
    "sessionArchiveEnabled",
    "sessionArchiveMaxAgeDays",
    "sessionArchiveMaxInactivityDays",
    "sessionArchiveMaxSessionsPerAgent",
    "sessionArchivePerAgent",
    "fileArchiveEnabled",
    "fileArchiveMinAgeDays",
    "skillsManagement",
    "skillDirs",
];

/// 版本迁移：旧的全选扫描分类收敛为新默认集合；未知字段原样保留。
fn migrate(mut value: Value) -> Value {
    let version = value
        .get("settingsVersion")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if version >= SETTINGS_VERSION {
        return value;
    }
    if let Some(obj) = value.as_object_mut() {
        if let Some(cats) = obj.get("scanCategories").and_then(Value::as_array) {
            let is_legacy = cats.len() == LEGACY_SCAN_CATEGORIES.len()
                && LEGACY_SCAN_CATEGORIES
                    .iter()
                    .all(|c| cats.contains(&Value::String((*c).into())));
            if is_legacy {
                obj.insert("scanCategories".into(), json!(["agent", "devtool"]));
            }
        }
        obj.insert("settingsVersion".into(), json!(SETTINGS_VERSION));
    }
    value
}

/// 配置路径：优先 UserConfigDir/CachePal，失败回退 ~/.cachepal。
pub fn settings_path() -> PathBuf {
    dirs::config_dir()
        .map(|d| d.join("CachePal/settings.json"))
        .unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".cachepal/settings.json")
        })
}

#[cfg(unix)]
fn restrict_dir(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn restrict_dir(_dir: &Path) {}

#[cfg(unix)]
fn restrict_file(file: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_file(_file: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_cover_109_fields() {
        let d = default_settings();
        let obj = d.as_object().unwrap();
        assert!(
            obj.len() >= 109,
            "settings 字段数必须覆盖 Go 版的 109 个字段，实际 {}",
            obj.len()
        );
        assert_eq!(obj["language"], "zh-CN");
        assert_eq!(obj["keepRecentDays"], 30);
        assert_eq!(obj["settingsVersion"], SETTINGS_VERSION);
    }

    #[test]
    fn missing_file_falls_back_to_defaults() {
        let svc = SettingsService {
            path: std::env::temp_dir().join("cachepal-settings-missing/settings.json"),
            cached: Mutex::new(None),
        };
        let v = svc.load();
        assert_eq!(v["theme"], "light");
    }

    #[test]
    fn legacy_scan_categories_migrate() {
        let mut v = default_settings();
        v["scanCategories"] = json!(["agent", "devtool", "devenv", "browser", "system", "other"]);
        v["settingsVersion"] = json!(1);
        let migrated = migrate(v);
        assert_eq!(migrated["scanCategories"], json!(["agent", "devtool"]));
        assert_eq!(migrated["settingsVersion"], SETTINGS_VERSION);
    }

    #[test]
    fn export_excludes_credentials() {
        let svc = SettingsService {
            path: std::env::temp_dir().join("cachepal-settings-export/settings.json"),
            cached: Mutex::new(None),
        };
        let out = svc.export_cleanup_settings();
        let obj = out.as_object().unwrap();
        assert!(!obj.contains_key("aiApiKey"));
        assert!(obj.contains_key("keepRecentDays"));
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = std::env::temp_dir().join(format!(
            "cachepal-settings-rt-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let svc = SettingsService {
            path: dir.join("settings.json"),
            cached: Mutex::new(None),
        };
        let mut v = svc.load();
        v["keepRecentDays"] = json!(7);
        svc.save(v.clone()).unwrap();
        let back = svc.load();
        assert_eq!(back["keepRecentDays"], 7);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn ai_config_round_trips_without_losing_other_settings() {
        let dir = std::env::temp_dir().join(format!(
            "cachepal-settings-ai-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let svc = SettingsService {
            path: dir.join("settings.json"),
            cached: Mutex::new(None),
        };
        let config = AiProviderConfig {
            provider: AiProvider::OpenAiCompatible,
            endpoint: "https://example.test/v1".into(),
            model: "test-model".into(),
            api_key: "secret".into(),
            timeout_ms: 12_000,
        };
        svc.save_ai_config(&config).unwrap();
        assert_eq!(svc.load_ai_config().endpoint, config.endpoint);
        assert_eq!(svc.load()["theme"], "light");
        std::fs::remove_dir_all(dir).ok();
    }
}

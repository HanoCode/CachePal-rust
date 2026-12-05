//! 隔离区、隐私、规则商店、应用更新与 AI 解释的服务层。
//!
//! 与 Go 版一致：所有破坏性动作都要经过「清单 → 确认 → 执行」链路，
//! 确认缺失、过期或 digest 不符时整体拒绝。

use cachepal_core::clean::Ledger;
use cachepal_core::quarantine::{self, PurgeMode, State};
use cachepal_core::rulestore;
use cachepal_core::sessions;
use cachepal_core::sysmaint_privacy as privacy;
use cachepal_core::trash::SystemTrash;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Mutex;

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"))
}

/// 隔离区根目录。
pub fn quarantine_root() -> PathBuf {
    home().join(".cachepal/quarantine")
}

// ---------------------------------------------------------------------------
// QuarantineService
// ---------------------------------------------------------------------------

/// 隔离区服务状态：清单与确认都在进程内（与 Go 版一致，进程退出即失效）。
pub struct QuarantineService {
    plans: Mutex<std::collections::HashMap<String, quarantine::Plan>>,
    store: Mutex<Option<quarantine::Store>>,
}

impl Default for QuarantineService {
    fn default() -> Self {
        Self::new()
    }
}

impl QuarantineService {
    pub fn new() -> Self {
        let store = quarantine::Store::open(quarantine_root()).ok();
        Self {
            plans: Mutex::new(std::collections::HashMap::new()),
            store: Mutex::new(store),
        }
    }

    /// 只读发现会话并按 agent + 项目 + 会话 ID 前缀聚合。
    pub fn preview(&self, prefix_len: usize) -> Value {
        let home = home();
        let infos = sessions::discover(&home.to_string_lossy());
        let view = sessions::aggregate(&infos, prefix_len, chrono::Utc::now());
        let sessions_dto: Vec<Value> = infos
            .iter()
            .map(|i| {
                json!({
                    "id": i.session.id,
                    "agent": i.session.agent,
                    "project": i.session.project,
                    "title": i.session.title,
                    "messageCount": i.session.message_count,
                    "attachmentRefs": i.session.attachment_refs,
                    "lastActive": i.last_used,
                    "totalBytes": i.total_bytes,
                    "fileCount": i.file_count,
                    "paths": i.session.artifacts.iter().map(|a| a.path.clone()).collect::<Vec<_>>(),
                    "indexRefs": i.session.index_refs,
                })
            })
            .collect();
        let groups: Vec<Value> = view
            .groups
            .iter()
            .map(|g| {
                json!({
                    "groupId": g.key,
                    "agent": g.agent,
                    "projectPath": g.project,
                    "sessionIdPrefix": g.id_prefix,
                    "sessionCount": g.session_count,
                    "fileCount": g.file_count,
                    "totalBytes": g.total_bytes,
                    "lastAccessAt": g.newest,
                    "within7d": g.ages.within7d,
                    "d7to30": g.ages.d7to30,
                    "over30d": g.ages.over30d,
                    "sessionIds": g.session_ids,
                })
            })
            .collect();
        json!({
            "schemaVersion": sessions::VIEW_SCHEMA_VERSION,
            "generatedAt": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            "platform": std::env::consts::OS,
            "boundary": quarantine::BOUNDARY_NOTICE,
            "disclaimer": sessions::VIEW_DISCLAIMER,
            "groups": groups,
            "sessions": sessions_dto,
        })
    }

    /// 生成结构化清单；只有确认过的会话才会被移动。
    pub fn prepare(&self, retention_days: i64) -> Value {
        let retention_days = retention_days.clamp(1, 365);
        let home = home();
        let infos = sessions::discover(&home.to_string_lossy());
        let list: Vec<quarantine::Session> = infos.into_iter().map(|i| i.session).collect();
        let plan = quarantine::build_plan(list, None, retention_days, chrono::Utc::now());
        if let Ok(mut plans) = self.plans.lock() {
            plans.insert(plan.id.clone(), plan.clone());
        }
        let items: Vec<Value> = plan
            .items
            .iter()
            .map(|it| {
                json!({
                    "sessionId": it.session.id,
                    "agent": it.session.agent,
                    "project": it.session.project,
                    "title": it.session.title,
                    "totalBytes": it.total_bytes,
                    "fileCount": it.file_count,
                    "messageCount": it.session.message_count,
                    "artifacts": it.session.artifacts.iter().map(|a| a.path.clone()).collect::<Vec<_>>(),
                    "indexRefs": it.session.index_refs,
                    "blocked": it.blocked,
                })
            })
            .collect();
        json!({
            "planId": plan.id,
            "createdAt": plan.created_at.to_rfc3339(),
            "digest": plan.digest,
            "retentionDays": plan.retention_days,
            "items": items,
        })
    }

    /// 把用户勾选的会话变成确认 token；空勾选被拒绝。
    pub fn confirm(&self, plan_id: &str, session_ids: Vec<String>) -> Result<Value, String> {
        let plans = self.plans.lock().map_err(|_| "状态锁失效".to_string())?;
        let plan = plans
            .get(plan_id)
            .ok_or_else(|| format!("清单 {plan_id} 不存在，请重新生成"))?;
        if session_ids.is_empty() {
            return Err("未选择任何会话".into());
        }
        let c = quarantine::confirm(plan, session_ids, chrono::Utc::now())?;
        Ok(json!({
            "planId": c.plan_id,
            "digest": c.digest,
            "sessionIds": c.session_ids,
            "confirmedAt": c.confirmed_at.to_rfc3339(),
        }))
    }

    /// 只在有效确认下移动会话。
    pub fn execute(&self, confirm: &Value) -> Value {
        let plan_id = confirm.get("planId").and_then(Value::as_str).unwrap_or("");
        let digest = confirm.get("digest").and_then(Value::as_str).unwrap_or("");
        let session_ids: Vec<String> = confirm
            .get("sessionIds")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.to_string())
                    .collect()
            })
            .unwrap_or_default();
        let confirmed_at = confirm
            .get("confirmedAt")
            .and_then(Value::as_str)
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(chrono::Utc::now);
        let Ok(plans) = self.plans.lock() else {
            return json!({
                "boundary": quarantine::BOUNDARY_NOTICE,
                "results": [],
                "err": "状态锁失效",
            });
        };
        let Some(plan) = plans.get(plan_id) else {
            return json!({
                "boundary": quarantine::BOUNDARY_NOTICE,
                "results": [],
                "err": "清单不存在，请重新生成",
            });
        };
        let c = quarantine::Confirmation {
            plan_id: plan_id.to_string(),
            digest: digest.to_string(),
            session_ids,
            confirmed_at,
        };
        let Ok(store) = self.store.lock() else {
            return json!({
                "boundary": quarantine::BOUNDARY_NOTICE,
                "results": [],
                "err": "状态锁失效",
            });
        };
        let Some(store) = store.as_ref() else {
            return json!({
                "boundary": quarantine::BOUNDARY_NOTICE,
                "results": [],
                "err": "隔离区尚未初始化",
            });
        };
        match store.execute(plan, &c, None) {
            Ok(results) => json!({
                "boundary": quarantine::BOUNDARY_NOTICE,
                "results": results.iter().map(|r| json!({
                    "sessionId": r.session_id,
                    "entryId": r.entry_id,
                    "err": r.err,
                })).collect::<Vec<_>>(),
            }),
            Err(e) => json!({
                "boundary": quarantine::BOUNDARY_NOTICE,
                "results": [],
                "err": e,
            }),
        }
    }

    /// 隔离区台账列表。
    pub fn list(&self) -> Value {
        let Ok(store) = self.store.lock() else {
            return json!({
                "boundary": quarantine::BOUNDARY_NOTICE,
                "root": quarantine_root().to_string_lossy(),
                "entries": [],
                "err": "状态锁失效",
            });
        };
        let Some(store) = store.as_ref() else {
            return json!({
                "boundary": quarantine::BOUNDARY_NOTICE,
                "root": quarantine_root().to_string_lossy(),
                "entries": [],
                "err": "隔离区尚未初始化",
            });
        };
        let now = chrono::Utc::now();
        let entries: Vec<Value> = store
            .list()
            .unwrap_or_default()
            .iter()
            .map(|m| {
                json!({
                    "entryId": m.entry_id,
                    "sessionId": m.session_id,
                    "agent": m.agent,
                    "project": m.project,
                    "state": format!("{:?}", m.state).to_lowercase(),
                    "movedAt": m.moved_at.to_rfc3339(),
                    "expiresAt": m.expires_at.to_rfc3339(),
                    "messageCount": m.message_count,
                    "attachmentRefs": m.attachment_refs,
                    "totalBytes": m.total_bytes,
                    "fileCount": m.file_count,
                    "originalPaths": m.artifacts.iter().map(|a| a.original_path.clone()).collect::<Vec<_>>(),
                    "note": m.note,
                    "expired": m.state == State::Quarantined && m.expires_at <= now,
                })
            })
            .collect();
        json!({
            "boundary": quarantine::BOUNDARY_NOTICE,
            "root": quarantine_root().to_string_lossy(),
            "entries": entries,
        })
    }

    /// 把条目移回原路径。
    pub fn restore(&self, entry_id: &str) -> Value {
        let Ok(store) = self.store.lock() else {
            return json!({"ok": false, "err": "状态锁失效"});
        };
        let Some(store) = store.as_ref() else {
            return json!({"ok": false, "err": "隔离区尚未初始化"});
        };
        match store.restore(entry_id) {
            Ok(()) => json!({"ok": true}),
            Err(e) => json!({"ok": false, "err": e}),
        }
    }

    /// 清除一个条目。永久清除需要显式二次确认；回收站不可用时整体拒绝。
    pub fn purge(&self, entry_id: &str, mode: &str, permanent_confirm: bool, force: bool) -> Value {
        let mode = match mode {
            "" | "trash" => PurgeMode::Trash,
            "permanent" => {
                if !permanent_confirm {
                    return json!({"ok": false, "err": "永久清除需要显式确认"});
                }
                PurgeMode::Permanent
            }
            other => return json!({"ok": false, "err": format!("未知的清除方式: {other}")}),
        };
        let Ok(store) = self.store.lock() else {
            return json!({"ok": false, "err": "状态锁失效"});
        };
        let Some(store) = store.as_ref() else {
            return json!({"ok": false, "err": "隔离区尚未初始化"});
        };
        let bin = SystemTrash;
        match store.purge(entry_id, mode, &bin, force) {
            Ok(()) => json!({"ok": true}),
            Err(e) => json!({"ok": false, "err": e}),
        }
    }
}

// ---------------------------------------------------------------------------
// PrivacyService
// ---------------------------------------------------------------------------

/// 隐私服务：扫描 → 清单 → 确认 → 执行。
pub struct PrivacyService {
    engine: privacy::Engine,
    ledger: Mutex<Ledger>,
    ledger_path: PathBuf,
}

impl Default for PrivacyService {
    fn default() -> Self {
        Self::new()
    }
}

impl PrivacyService {
    pub fn new() -> Self {
        let path = home().join(".cachepal/privacy-undo.json");
        let ledger = Ledger::load(&path);
        Self {
            engine: privacy::Engine::new(),
            ledger: Mutex::new(ledger),
            ledger_path: path,
        }
    }

    pub fn scan(&self) -> Value {
        let token = crate::sysmaint::scan_token("privacy");
        let reporter = crate::sysmaint::progress_reporter("privacy");
        match self.engine.scan_with(
            &home().to_string_lossy(),
            &token,
            Some(&reporter as &dyn Fn(usize, usize, &str)),
        ) {
            Ok(result) if !token.is_cancelled() => {
                serde_json::to_value(result).unwrap_or(Value::Null)
            }
            _ => crate::sysmaint::cancelled_payload("privacy"),
        }
    }

    pub fn prepare(&self, scan_id: &str, only: Vec<String>) -> Value {
        match self.engine.prepare(scan_id, &only) {
            Ok(plan) => serde_json::to_value(plan).unwrap_or(Value::Null),
            Err(e) => json!({"error": e}),
        }
    }

    pub fn confirm(
        &self,
        plan_id: &str,
        item_ids: Vec<String>,
        second_confirm: bool,
    ) -> Result<Value, String> {
        let c = self.engine.confirm(plan_id, item_ids, second_confirm)?;
        Ok(json!({
            "planId": c.plan_id,
            "digest": c.digest,
            "itemIds": c.item_ids,
            "secondConfirm": c.second_confirm,
            "confirmedAt": c.confirmed_at.to_rfc3339(),
        }))
    }

    pub fn execute(&self, confirm: &Value) -> Value {
        let c = privacy::Confirmation {
            plan_id: confirm
                .get("planId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            digest: confirm
                .get("digest")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            item_ids: confirm
                .get("itemIds")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.to_string())
                        .collect()
                })
                .unwrap_or_default(),
            second_confirm: confirm
                .get("secondConfirm")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            confirmed_at: confirm
                .get("confirmedAt")
                .and_then(Value::as_str)
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.with_timezone(&chrono::Utc))
                .unwrap_or_else(chrono::Utc::now),
        };
        match self.engine.execute(&c) {
            Ok(result) => serde_json::to_value(result).unwrap_or(Value::Null),
            Err(e) => json!({"error": e}),
        }
    }

    pub fn undo(&self, task_id: &str) -> Value {
        let mut ledger = match self.ledger.lock() {
            Ok(l) => l,
            Err(_) => return json!({"ok": false}),
        };
        let Some(entry) = ledger.remove(task_id) else {
            return json!({"ok": false});
        };
        let bin = SystemTrash;
        let skipped = cachepal_core::clean::undo(&entry.results, &bin);
        let _ = ledger.save(&self.ledger_path);
        json!({"ok": skipped.is_empty(), "skipped": skipped})
    }
}

// ---------------------------------------------------------------------------
// RuleStoreService
// ---------------------------------------------------------------------------

/// 规则商店服务：清单、预览、安装、启用与卸载。
pub struct RuleStoreService {
    home: PathBuf,
}

impl Default for RuleStoreService {
    fn default() -> Self {
        Self::new()
    }
}

impl RuleStoreService {
    pub fn new() -> Self {
        Self { home: home() }
    }

    pub fn store_status(&self) -> Value {
        let ledger = rulestore::read_ledger(&self.home);
        json!({
            "url": rulestore::DEFAULT_RULE_STORE_URL,
            "defaultUrl": rulestore::DEFAULT_RULE_STORE_URL,
            "installed": ledger.packs.len(),
            "packs": ledger.packs.iter().map(|p| json!({
                "id": p.id,
                "name": p.name,
                "version": p.version,
                "enabled": p.enabled,
                "installedAt": p.installed_at,
                "verified": p.verified,
            })).collect::<Vec<_>>(),
        })
    }

    pub fn list_installed(&self) -> Value {
        let ledger = rulestore::read_ledger(&self.home);
        json!({"packs": ledger.packs, "count": ledger.packs.len()})
    }

    /// 预览一个已下载的规则包（不安装）。
    pub fn preview(&self, pack_data: &[u8]) -> Value {
        match rulestore::read_pack(pack_data) {
            Ok(pack) => {
                let preview = rulestore::preview_pack(&pack, false, false);
                serde_json::to_value(preview).unwrap_or(Value::Null)
            }
            Err(e) => json!({"error": e}),
        }
    }

    /// 安装一个本地规则包文件。
    pub fn install_local(&self, path: &str) -> Value {
        let Ok(data) = std::fs::read(path) else {
            return json!({"ok": false, "error": "无法读取规则包文件"});
        };
        let sum = rulestore::sha256_hex(&data);
        match rulestore::read_pack(&data) {
            Ok(pack) => {
                // 第三方包安装后先停用；官方清单验签通过的包才默认启用。
                let enabled = false;
                match rulestore::install_pack(&self.home, &pack, &sum, "local", false, enabled) {
                    Ok(r) => serde_json::to_value(r).unwrap_or(Value::Null),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    }

    /// 启用或停用一个已安装的规则包。
    pub fn set_enabled(&self, id: &str, enabled: bool) -> Value {
        match rulestore::set_pack_enabled(&self.home, id, enabled) {
            Ok(()) => json!({"ok": true}),
            Err(e) => json!({"ok": false, "error": e}),
        }
    }

    /// 卸载一个规则包。
    pub fn uninstall(&self, id: &str) -> Value {
        match rulestore::uninstall_pack(&self.home, id) {
            Ok(()) => json!({"ok": true}),
            Err(e) => json!({"ok": false, "error": e}),
        }
    }
}

// ---------------------------------------------------------------------------
// UpdateService
// ---------------------------------------------------------------------------

/// 应用更新服务：状态、检查、下载与安装。
pub struct UpdateService {
    current: String,
    state: Mutex<UpdateState>,
}

#[derive(Debug, Clone, Default)]
struct UpdateStateSnapshot {
    state: String,
    latest: String,
    notes: String,
    release_url: String,
    error: String,
    done: i64,
    total: i64,
    checked_at: String,
}

impl From<&UpdateState> for UpdateStateSnapshot {
    fn from(s: &UpdateState) -> Self {
        Self {
            state: s.state.clone(),
            latest: s.latest.clone(),
            notes: s.notes.clone(),
            release_url: s.release_url.clone(),
            error: s.error.clone(),
            done: s.done,
            total: s.total,
            checked_at: s.checked_at.clone(),
        }
    }
}

#[derive(Default)]
struct UpdateState {
    state: String,
    latest: String,
    notes: String,
    release_url: String,
    error: String,
    done: i64,
    total: i64,
    checked_at: String,
    staged: String,
}

impl Default for UpdateService {
    fn default() -> Self {
        Self::new()
    }
}

/// 更新服务的单例入口。
pub fn update_service() -> &'static UpdateService {
    static SVC: std::sync::OnceLock<UpdateService> = std::sync::OnceLock::new();
    SVC.get_or_init(UpdateService::new)
}

impl UpdateService {
    pub fn new() -> Self {
        Self {
            current: env!("CARGO_PKG_VERSION").to_string(),
            state: Mutex::new(UpdateState {
                state: "idle".into(),
                ..UpdateState::default()
            }),
        }
    }

    pub fn status(&self) -> Value {
        let st = self
            .state
            .lock()
            .map(|s| UpdateStateSnapshot::from(&*s))
            .unwrap_or_default();
        json!({
            "state": st.state,
            "current": self.current,
            "latest": st.latest,
            "notes": st.notes,
            "releaseUrl": st.release_url,
            "done": st.done,
            "total": st.total,
            "error": st.error,
            "checkedAt": st.checked_at,
            "canSelfUpdate": cachepal_core::update::can_replace(),
        })
    }

    /// 检查更新源；失败只更新状态，不抛错。
    pub fn check(&self) -> Value {
        let mut st = match self.state.lock() {
            Ok(s) => s,
            Err(_) => return json!({"ok": false}),
        };
        st.state = "checking".into();
        st.error = String::new();
        match cachepal_core::update::latest(&cachepal_core::update::feed()) {
            Ok(rel) => {
                st.state = if cachepal_core::update::newer(&rel.version, &self.current) {
                    "found".into()
                } else {
                    "latest".into()
                };
                st.latest = rel.version.clone();
                st.notes = rel.notes.clone();
                st.release_url = rel.url.clone();
                st.checked_at = chrono::Utc::now().to_rfc3339();
                json!({"ok": true, "version": rel.version, "notes": rel.notes})
            }
            Err(e) => {
                st.state = "error".into();
                st.error = e.clone();
                json!({"ok": false, "error": e})
            }
        }
    }

    /// 下载并暂存新版本。
    pub fn download(&self) -> Value {
        let mut st = match self.state.lock() {
            Ok(s) => s,
            Err(_) => return json!({"ok": false}),
        };
        let feed = cachepal_core::update::feed();
        let Ok(rel) = cachepal_core::update::latest(&feed) else {
            st.state = "error".into();
            return json!({"ok": false, "error": "无法获取更新信息"});
        };
        st.state = "downloading".into();
        let progress = |done: i64, total: i64| {
            if let Ok(mut s) = self.state.lock() {
                s.done = done;
                s.total = total;
            }
        };
        match cachepal_core::update::stage(&rel, progress) {
            Ok(path) => {
                st.state = "ready".into();
                st.staged = path.to_string_lossy().into_owned();
                json!({"ok": true, "staged": st.staged})
            }
            Err(e) => {
                st.state = "error".into();
                st.error = e.clone();
                json!({"ok": false, "error": e})
            }
        }
    }

    /// 安装已暂存的新版本并重启。
    pub fn install(&self) -> Value {
        let staged = {
            self.state
                .lock()
                .map(|s| s.staged.clone())
                .unwrap_or_default()
        };
        if staged.is_empty() {
            return json!({"ok": false, "error": "没有待安装的版本"});
        }
        match cachepal_core::update::install(std::path::Path::new(&staged)) {
            Ok(()) => {
                let _ = cachepal_core::update::relaunch(&staged);
                json!({"ok": true})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarantine_preview_has_boundary_and_disclaimer() {
        let svc = QuarantineService::new();
        let v = svc.preview(0);
        assert!(v["boundary"].as_str().unwrap().contains("本机"));
        assert!(v["disclaimer"].as_str().unwrap().contains("认知辅助"));
        assert!(v["groups"].is_array());
    }

    #[test]
    fn quarantine_confirm_rejects_unknown_plan() {
        let svc = QuarantineService::new();
        assert!(svc.confirm("nope", vec!["x".into()]).is_err());
    }

    #[test]
    fn quarantine_restore_rejects_bad_id() {
        let svc = QuarantineService::new();
        let r = svc.restore("../etc");
        assert_eq!(r["ok"], false);
    }

    #[test]
    fn rule_store_status_lists_installed_packs() {
        let svc = RuleStoreService::new();
        let v = svc.store_status();
        assert_eq!(v["url"], rulestore::DEFAULT_RULE_STORE_URL);
        assert!(v["packs"].is_array());
    }

    #[test]
    fn update_status_starts_idle() {
        let svc = UpdateService::new();
        let v = svc.status();
        assert_eq!(v["state"], "idle");
        assert!(!v["current"].as_str().unwrap().is_empty());
    }
}

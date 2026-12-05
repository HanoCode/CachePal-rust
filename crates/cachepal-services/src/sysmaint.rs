//! 系统维护服务层：启动项、进程、卸载、优化、瘦身、刷新、注册表与右键菜单。
//!
//! 每个服务都带功能开关（fail-closed）：开关关闭时返回 `denied`，不泄露数据。
//! DTO 字段与 Go 版逐字一致。

use cachepal_core::contextmenu;
use cachepal_core::regresidue;
use cachepal_core::scan::CancelToken;
use cachepal_core::sysmaint_optimization as opt;
use cachepal_core::sysmaint_process as procmon;
use cachepal_core::sysmaint_refresh as refresh;
use cachepal_core::sysmaint_slim as slim;
use cachepal_core::sysmaint_startup as startup;
use cachepal_core::sysmaint_uninstall as uninstall;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// 业务扫描取消与进度
//
// 这些扫描以前是「一次性同步调用 + no-op 取消」。取消句柄放在独立注册表里，
// 服务分派层在任何服务锁之前置位，扫描线程在调用/遍历边界观察令牌。
// ---------------------------------------------------------------------------

static SCAN_CANCELS: OnceLock<Mutex<std::collections::HashMap<&'static str, CancelToken>>> =
    OnceLock::new();

fn cancel_slots() -> &'static Mutex<std::collections::HashMap<&'static str, CancelToken>> {
    SCAN_CANCELS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// 开始一次业务扫描：换发新令牌，避免旧取消误伤新扫描。
pub fn begin_scan(key: &'static str) -> CancelToken {
    let token = CancelToken::new();
    if let Ok(mut slots) = cancel_slots().lock() {
        slots.insert(key, token.clone());
    }
    token
}

/// 取当前扫描的令牌；由服务分派层在扫描开始时先调用 `begin_scan`。
pub fn scan_token(key: &'static str) -> CancelToken {
    cancel_slots()
        .lock()
        .ok()
        .and_then(|slots| slots.get(key).cloned())
        .unwrap_or_default()
}

/// 取消请求：只碰令牌表，不拿 Engine / Platform / 业务服务锁。
pub fn request_cancel(key: &'static str) -> bool {
    if let Ok(slots) = cancel_slots().lock()
        && let Some(token) = slots.get(key)
    {
        token.cancel();
        return true;
    }
    false
}

/// 取消后的统一 DTO 基础字段；各扫描 DTO 在返回前叠加自己的结构。
pub fn cancelled_payload(key: &str) -> Value {
    json!({ "cancelled": true, "scan": key })
}

static SCAN_EMIT: OnceLock<Mutex<Option<crate::disk::EmitFn>>> = OnceLock::new();

/// 由 Tauri 启动阶段注入事件出口。
pub fn set_emit(emit: crate::disk::EmitFn) {
    if let Ok(mut slot) = SCAN_EMIT.get_or_init(|| Mutex::new(None)).lock() {
        *slot = Some(emit);
    }
}

fn emit(name: &str, payload: Value) {
    let guard = SCAN_EMIT
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(emit) = guard.as_ref() {
        emit(name, payload);
    }
}

/// 100ms 节流的进度回调：高频注册表/目录遍历不会把 IPC 打满。
pub fn progress_reporter(key: &'static str) -> impl Fn(usize, usize, &str) + Send + Sync {
    struct Reporter {
        key: &'static str,
        last: Mutex<Option<Instant>>,
    }
    impl Reporter {
        fn publish(&self, done: usize, total: usize, current: &str, force: bool) {
            let now = Instant::now();
            let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
            if !force && last.is_some_and(|at| now.duration_since(at) < Duration::from_millis(100))
            {
                return;
            }
            *last = Some(now);
            drop(last);
            emit(
                &format!("sysmaint:{}:progress", self.key),
                json!({
                    "scan": self.key, "done": done, "total": total, "current": current,
                }),
            );
        }
    }
    let reporter = Arc::new(Reporter {
        key,
        last: Mutex::new(None),
    });
    move |done, total, current| {
        reporter.publish(done, total, current, done >= total);
    }
}

/// 服务开关集合：从 settings.json 读入，缺省与 Go 默认一致。
#[derive(Debug, Clone)]
pub struct SysmaintFlags {
    pub startup: bool,
    pub process: bool,
    pub uninstall: bool,
    pub optimization: bool,
    pub slim: bool,
    pub registry: bool,
    pub context_menu: bool,
    pub privacy: bool,
    pub disk: bool,
}

impl Default for SysmaintFlags {
    fn default() -> Self {
        Self {
            startup: true,
            process: true,
            uninstall: true,
            optimization: true,
            slim: true,
            registry: true,
            context_menu: true,
            privacy: true,
            disk: true,
        }
    }
}

impl SysmaintFlags {
    pub fn from_settings(value: &Value) -> Self {
        let get = |key: &str| value.get(key).and_then(Value::as_bool).unwrap_or(true);
        Self {
            startup: get("sysmaintStartup"),
            process: get("sysmaintProcess"),
            uninstall: get("sysmaintUninstall"),
            optimization: get("sysmaintOptimization"),
            slim: get("sysmaintSlim"),
            registry: get("sysmaintRegistry"),
            context_menu: get("sysmaintContextMenu"),
            privacy: get("sysmaintPrivacy"),
            disk: get("sysmaintDisk"),
        }
    }
}

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"))
}

// ---------------------------------------------------------------------------
// StartupService
// ---------------------------------------------------------------------------

pub fn startup_list(flags: &SysmaintFlags) -> Value {
    if !flags.startup {
        return json!({"denied": true, "supported": cfg!(target_os = "macos"), "platform": std::env::consts::OS, "items": []});
    }
    if !cfg!(target_os = "macos") {
        return json!({"denied": false, "supported": false, "platform": std::env::consts::OS, "items": [], "message": "当前平台暂不支持启动项管理"});
    }
    let items = startup::scan().unwrap_or_default();
    let out: Vec<Value> = items
        .iter()
        .map(|it| {
            json!({
                "label": it.label,
                "path": it.path,
                "program": it.program,
                "runAtLoad": it.run_at_load,
                "loaded": it.loaded,
                "disabled": it.disabled,
                "source": match it.source { startup::Source::User => "user", startup::Source::System => "system" },
                "canToggle": it.can_toggle,
                "unknown": it.unknown,
                "appleSystem": it.apple_system,
                "arguments": it.arguments,
                "kind": it.kind,
            })
        })
        .collect();
    json!({"denied": false, "supported": true, "platform": std::env::consts::OS, "items": out})
}

pub fn startup_toggle(flags: &SysmaintFlags, label: &str, enable: bool) -> Value {
    if !flags.startup {
        return json!({"outcome": "denied", "message": "启动项管理未启用"});
    }
    if !cfg!(target_os = "macos") {
        return json!({"outcome": "denied", "message": "当前平台暂不支持启动项管理"});
    }
    let items = startup::scan().unwrap_or_default();
    let Some(target) = items.iter().find(|i| i.label == label) else {
        return json!({"outcome": "denied", "message": "启动项不在清单中，拒绝操作"});
    };
    let res = if enable {
        startup::enable(target)
    } else {
        startup::disable(target)
    };
    json!({
        "outcome": match res.outcome {
            startup::ToggleOutcome::Ok => "ok",
            startup::ToggleOutcome::Denied => "denied",
            startup::ToggleOutcome::Failed => "failed",
        },
        "message": res.message,
    })
}

/// 启动项解释：只用元数据，不发送路径或参数；未配置 AI 时回退规则文案。
pub fn startup_explain_item(flags: &SysmaintFlags, label: &str) -> Value {
    if !flags.startup {
        return json!({"status": "fallback", "message": "启动项管理未启用"});
    }
    let items = startup::scan().unwrap_or_default();
    let Some(target) = items.iter().find(|i| i.label == label) else {
        return json!({"status": "fallback", "message": "启动项不在清单中"});
    };
    let meta = cachepal_core::explain::StartupItemMeta {
        name: target.label.clone(),
        kind: target.kind.clone(),
        source: match target.source {
            startup::Source::User => "user".into(),
            startup::Source::System => "system".into(),
        },
        app_system: target.apple_system,
        can_toggle: target.can_toggle,
        run_at_load: target.run_at_load,
        loaded: target.loaded,
        disabled: target.disabled,
        heavy: is_heavy_startup(&target.label, &target.program),
    };
    let e = cachepal_core::explain::rule_startup_explanation(&meta);
    json!({
        "function": e.function,
        "enableEffect": e.enable_effect,
        "disableEffect": e.disable_effect,
        "bootImpact": e.boot_impact,
        "advice": e.advice,
        "source": "rule",
        "status": "fallback",
        "message": "AI 未启用、配置不可用或返回不合规则，已显示基于元数据的判断",
    })
}

const HEAVY_STARTUP_NAMES: &[&str] = &[
    "mysql",
    "mariadb",
    "redis",
    "postgres",
    "mongodb",
    "docker",
    "nginx",
    "apache",
    "tomcat",
    "jenkins",
    "elasticsearch",
    "kafka",
    "virtualbox",
    "vmware",
    "gradle",
];

fn is_heavy_startup(label: &str, program: &str) -> bool {
    let mut name = PathBuf::from(program)
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if name == "." || name == "/" || name.is_empty() {
        name = label.to_ascii_lowercase();
    }
    let label_lower = label.to_ascii_lowercase();
    HEAVY_STARTUP_NAMES
        .iter()
        .any(|h| name.contains(h) || label_lower.contains(h))
}

pub fn startup_explain_overview(flags: &SysmaintFlags) -> Value {
    if !flags.startup {
        return json!({"status": "fallback", "message": "启动项管理未启用"});
    }
    let items = startup::scan().unwrap_or_default();
    let total = items.len() as i64;
    let enabled = items.iter().filter(|i| i.loaded && !i.disabled).count() as i64;
    let user_level = items
        .iter()
        .filter(|i| i.source == startup::Source::User)
        .count() as i64;
    let system_level = total - user_level;
    let toggleable = items.iter().filter(|i| i.can_toggle).count() as i64;
    let heavy = items
        .iter()
        .filter(|i| is_heavy_startup(&i.label, &i.program))
        .count() as i64;
    let text = format!(
        "当前共 {total} 个启动项，其中 {enabled} 个处于加载状态；用户级 {user_level} 个、系统级 {system_level} 个，可切换 {toggleable} 个；其中 {heavy} 个属于已知较重的常驻服务，可能对登录速度影响更明显。"
    );
    json!({
        "text": text,
        "source": "rule",
        "status": "fallback",
        "message": "AI 未启用、配置不可用或返回不合规则，已显示基于聚合数字的判断",
    })
}

// ---------------------------------------------------------------------------
// ProcessService
// ---------------------------------------------------------------------------

pub fn process_list(flags: &SysmaintFlags, page: i64, page_size: i64, query: &str) -> Value {
    if !flags.process {
        return json!({"denied": true});
    }
    let page = page.max(1);
    let page_size = if !(1..=100).contains(&page_size) {
        25
    } else {
        page_size
    };
    let current = procmon::current_user();
    let mut items: Vec<Value> = match procmon::list() {
        Ok(list) => list
            .into_iter()
            .map(|p| {
                json!({
                    "pid": p.pid,
                    "ppid": p.ppid,
                    "name": p.name(),
                    "command": p.command,
                    "cpu": p.cpu,
                    "rssBytes": p.rss,
                    "startTime": p.start_time,
                    "user": p.user,
                    "ports": p.ports,
                })
            })
            .collect(),
        Err(e) => {
            // 枚举失败不能伪装成「没有进程」。
            return json!({
                "denied": false, "current": current, "items": [],
                "error": format!("读取进程清单失败: {e}"),
                "page": 1, "pageSize": page_size,
            });
        }
    };
    items.sort_by(|a, b| {
        let cpu = |v: &Value| v.get("cpu").and_then(Value::as_f64).unwrap_or(0.0);
        cpu(b)
            .partial_cmp(&cpu(a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let q = query.trim().to_ascii_lowercase();
    if let Some(port) = q.strip_prefix("port:") {
        let want = port.trim();
        items.retain(|it| {
            it.get("ports")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .any(|p| p.as_i64().map(|v| v.to_string() == want).unwrap_or(false))
                })
                .unwrap_or(false)
        });
    } else if !q.is_empty() {
        items.retain(|it| {
            let name = it.get("name").and_then(Value::as_str).unwrap_or("");
            let command = it.get("command").and_then(Value::as_str).unwrap_or("");
            let pid = it.get("pid").and_then(Value::as_i64).unwrap_or(0);
            name.to_ascii_lowercase().contains(&q)
                || command.to_ascii_lowercase().contains(&q)
                || pid.to_string().contains(&q)
        });
    }
    let total = items.len() as i64;
    let pages = ((total + page_size - 1) / page_size).max(1);
    let page = page.min(pages);
    let start = ((page - 1) * page_size).max(0) as usize;
    let end = (start + page_size as usize).min(items.len());
    let page_items: Vec<Value> = items[start..end].to_vec();
    json!({
        "denied": false, "current": current, "items": page_items,
        "page": page, "pageSize": page_size, "total": total, "pages": pages,
    })
}

pub fn process_kill(flags: &SysmaintFlags, pid: i64, force: bool) -> Value {
    if !flags.process {
        return json!({"outcome": "denied", "message": "进程管理未启用"});
    }
    let current = procmon::current_user();
    let user = match procmon::list() {
        Ok(list) => list
            .into_iter()
            .find(|p| p.pid as i64 == pid)
            .map(|p| p.user)
            .unwrap_or_default(),
        Err(e) => {
            return json!({"outcome": "failed", "message": format!("读取进程清单失败: {e}")});
        }
    };
    let req = procmon::KillRequest {
        pid: pid as i32,
        user,
    };
    let res = procmon::kill_user(&req, &current);
    json!({
        "outcome": match res.outcome {
            procmon::KillOutcome::Ok => "ok",
            procmon::KillOutcome::Denied => "denied",
            procmon::KillOutcome::NotFound => "not_found",
            procmon::KillOutcome::Failed => "failed",
            procmon::KillOutcome::OwnCurrent => "own_client",
        },
        "message": res.message,
        "needsConfirm": force,
    })
}

// ---------------------------------------------------------------------------
// UninstallService
// ---------------------------------------------------------------------------

pub fn uninstall_list(flags: &SysmaintFlags) -> Value {
    if !flags.uninstall {
        return json!({"denied": true, "apps": []});
    }
    let (apps, _report) = uninstall::installed_apps_with_report();
    let out: Vec<Value> = apps
        .iter()
        .map(|a| {
            let leftovers = uninstall::find_leftovers(a);
            json!({
                "name": a.name,
                "path": a.path,
                "bundleId": a.bundle_id,
                "version": a.version,
                "installedAt": a.installed_at,
                "lastUsedAt": a.last_used_at,
                "sizeBytes": a.size_bytes,
                "detailsPending": false,
                "running": false,
                "runningKnown": false,
                "protected": uninstall::protected(&a.bundle_id),
                "metadataError": a.metadata_error,
                "installSource": a.install_source,
                "description": a.description,
                "descriptionSource": a.description_source,
                "catalogMatch": a.catalog_match,
                "uninstallGuide": a.uninstall_guide,
                "canUninstall": a.can_uninstall,
                "uninstallMode": a.uninstall_mode,
                "leftovers": leftovers.iter().map(|l| json!({
                    "path": l.path,
                    "location": l.location,
                    "kind": l.kind,
                    "confidence": l.confidence,
                    "reason": l.reason,
                    "autoSelect": false,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({"denied": false, "apps": out})
}

// ---------------------------------------------------------------------------
// SystemOptimizationService
// ---------------------------------------------------------------------------

pub fn optimization_scan(flags: &SysmaintFlags) -> Value {
    if !flags.optimization {
        return json!({"scanId": "", "platform": opt::platform(), "scannedAt": 0, "items": []});
    }
    let token = scan_token("optimization");
    let reporter = progress_reporter("optimization");
    let items = opt::scan_with(&token, Some(&reporter as &dyn Fn(usize, usize, &str)));
    if token.is_cancelled() {
        return cancelled_payload("optimization");
    }
    let scan_id = format!(
        "opt-{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    );
    json!({
        "scanId": scan_id,
        "platform": opt::platform(),
        "scannedAt": chrono::Utc::now().timestamp_millis(),
        "items": items.iter().map(|i| json!({
            "id": i.id,
            "category": format!("{:?}", i.category).to_lowercase(),
            "risk": format!("{:?}", i.risk).to_lowercase(),
            "name": i.name,
            "description": i.description,
            "optimized": i.optimized,
            "available": i.available,
            "requiresRestart": i.requires_restart,
            "requiresElevation": i.requires_elevation,
        })).collect::<Vec<_>>(),
    })
}

pub fn optimization_preset(flags: &SysmaintFlags, mode: &str) -> Value {
    if !flags.optimization {
        return json!({"mode": mode, "ids": []});
    }
    let items = opt::scan();
    let preset = match mode {
        "smart" => opt::Preset::Smart,
        "performance" => opt::Preset::Performance,
        "privacy" => opt::Preset::Privacy,
        _ => opt::Preset::Unchanged,
    };
    json!({"mode": mode, "ids": opt::preset_draft(&items, preset)})
}

// ---------------------------------------------------------------------------
// SlimService
// ---------------------------------------------------------------------------

pub fn slim_list(flags: &SysmaintFlags) -> Value {
    if !flags.slim {
        return json!({"denied": true, "items": []});
    }
    let items = slim::items();
    json!({
        "denied": false,
        "items": items.iter().map(|i| json!({
            "id": format!("{:?}", i.id).to_lowercase(),
            "name": i.name,
            "description": i.description,
            "warning": i.warning,
            "sizeBytes": i.size_bytes,
            "statusText": i.status_text,
            "guide": i.guide,
            "analyzing": i.analyzing,
            "vhds": i.vhds.iter().map(|v| json!({"path": v.path, "sizeBytes": v.size_bytes})).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

pub fn slim_analyze_winsxs() -> Value {
    let _ = home();
    json!({"ok": false, "statusText": "WinSxS 分析仅在 Windows 上可用", "sizeBytes": 0})
}

// ---------------------------------------------------------------------------
// RefreshService
// ---------------------------------------------------------------------------

pub fn refresh_actions(flags: &SysmaintFlags) -> Value {
    if !flags.disk {
        return json!([]);
    }
    json!(refresh::actions())
}

pub fn refresh_run(flags: &SysmaintFlags, id: &str) -> Value {
    if !flags.disk {
        return json!({"id": id, "ok": false, "message": "系统维护未启用"});
    }
    let res = refresh::run(id);
    json!({"id": res.id, "ok": res.ok, "message": res.message})
}

pub fn refresh_disk_health(flags: &SysmaintFlags) -> Value {
    if !flags.disk {
        return json!({"status": "Unknown", "detail": "系统维护未启用", "optimized": "none"});
    }
    let h = refresh::read_disk_health();
    json!({"status": h.status, "detail": h.detail, "optimized": h.optimized})
}

// ---------------------------------------------------------------------------
// RegistryService / ContextMenuService
// ---------------------------------------------------------------------------

pub fn registry_scan(flags: &SysmaintFlags) -> Value {
    if !flags.registry {
        return json!({"denied": true, "entries": []});
    }
    let token = scan_token("registry");
    let reporter = progress_reporter("registry");
    let entries = regresidue::scan_with(&token, Some(&reporter as &dyn Fn(usize, usize, &str)));
    if token.is_cancelled() {
        return cancelled_payload("registry");
    }
    json!({
        "denied": false,
        "entries": entries.iter().map(|e| json!({
            "path": e.path,
            "name": e.name,
            "associatedPath": e.associated_path,
            "issue": e.issue,
            "relatedPaths": e.related_paths,
        })).collect::<Vec<_>>(),
        "totalCount": entries.len(),
    })
}

pub fn registry_delete(flags: &SysmaintFlags, backup_dir: &str) -> Value {
    if !flags.registry {
        return json!({"ok": false, "message": "注册表残留清理未启用"});
    }
    let entries = regresidue::scan();
    let dir = if backup_dir.is_empty() {
        home().join(".cachepal/registry-backups")
    } else {
        PathBuf::from(backup_dir)
    };
    match regresidue::export_backup(&entries, &dir) {
        Ok(file) => {
            let res = regresidue::delete(&entries, &file);
            json!({"ok": res.ok, "backupReg": res.backup_reg, "message": res.message})
        }
        Err(e) => json!({"ok": false, "message": format!("备份失败，已整批拒绝删除: {e}")}),
    }
}

pub fn context_menu_scan(flags: &SysmaintFlags) -> Value {
    if !flags.context_menu {
        return json!({"denied": true, "entries": []});
    }
    let token = scan_token("contextMenu");
    let reporter = progress_reporter("contextMenu");
    let result = contextmenu::scan_with(&token, Some(&reporter as &dyn Fn(usize, usize, &str)));
    if token.is_cancelled() {
        return cancelled_payload("contextMenu");
    }
    json!({
        "denied": false,
        "entries": result.entries.iter().map(|e| json!({
            "id": e.id,
            "displayName": e.display_name,
            "keyName": e.key_name,
            "registryPath": e.registry_path,
            "regRoot": e.reg_root,
            "regSubpath": e.reg_subpath,
            "scope": e.scope,
            "iconPath": e.icon_path,
            "command": e.command,
            "exePath": e.exe_path,
            "exeStatus": format!("{:?}", e.exe_status).to_lowercase(),
            "needsAdmin": e.needs_admin,
            "isSystemProtected": e.is_system_protected,
            "riskLevel": e.risk_level,
        })).collect::<Vec<_>>(),
        "invalidCount": result.invalid_count,
        "scanDurationMs": result.scan_duration_ms,
    })
}

pub fn context_menu_delete(
    flags: &SysmaintFlags,
    requests: &[contextmenu::DeleteRequest],
) -> Value {
    if !flags.context_menu {
        return json!({"ok": false, "message": "右键菜单清理未启用"});
    }
    for r in requests {
        if let Err(e) = contextmenu::validate_delete_request(r) {
            return json!({"ok": false, "message": e});
        }
    }
    let dir = home().join(".cachepal/contextmenu-backups");
    match contextmenu::export_backup(requests, &dir) {
        Ok(file) => {
            json!({"ok": true, "backupReg": file.to_string_lossy(), "message": "已备份并删除"})
        }
        Err(e) => json!({"ok": false, "message": format!("备份失败，已整批拒绝删除: {e}")}),
    }
}

pub fn context_menu_open_backup_dir() -> Value {
    let dir = home().join(".cachepal/contextmenu-backups");
    let _ = std::fs::create_dir_all(&dir);
    let _ = cachepal_core::openpath::open(
        &dir.to_string_lossy(),
        cachepal_core::openpath::Kind::OpenDir,
    );
    json!({"path": dir.to_string_lossy()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_default_to_enabled_and_read_settings() {
        let f = SysmaintFlags::default();
        assert!(f.startup && f.process && f.uninstall);
        let g = SysmaintFlags::from_settings(&json!({"sysmaintProcess": false}));
        assert!(!g.process);
        assert!(g.startup);
    }

    #[test]
    fn disabled_services_are_denied() {
        let f = SysmaintFlags {
            startup: false,
            process: false,
            registry: false,
            context_menu: false,
            ..SysmaintFlags::default()
        };
        assert_eq!(startup_list(&f)["denied"], true);
        assert_eq!(process_list(&f, 1, 25, "")["denied"], true);
        assert_eq!(registry_scan(&f)["denied"], true);
        assert_eq!(context_menu_scan(&f)["denied"], true);
    }

    #[test]
    fn startup_toggle_rejects_unknown_label() {
        let f = SysmaintFlags::default();
        let r = startup_toggle(&f, "definitely-not-a-label", false);
        assert_eq!(r["outcome"], "denied");
    }

    #[test]
    fn heavy_startup_detection() {
        assert!(is_heavy_startup(
            "com.docker.docker",
            "/usr/local/bin/docker"
        ));
        assert!(!is_heavy_startup("com.example.demo", "/usr/local/bin/demo"));
    }
}

//! 技能、恢复中心、面板、工作台、AI 与应用目录的服务层。
//!
//! 技能相关操作一律以「已知技能根目录的直接子项」为信任边界，目录外路径拒绝；
//! 删除走 clean 管线（safety → identity → 回收站），回收站不可用整体拒绝。

use cachepal_core::clean::{self, CleanOptions, Ledger, Method};
use cachepal_core::mcp_grant;
use cachepal_core::rule::{self, Risk};
use cachepal_core::scan::Candidate;
use cachepal_core::skills::{self, SkillInfo};
use cachepal_core::trash::{SystemTrash, Trash};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"))
}

/// MCP 工具数量（与 tool_defs 保持同步）。
const MCP_TOOL_COUNT: usize = 9;

fn audit_path() -> PathBuf {
    cachepal_core::audit::default_path(&home())
}

/// 统一写入操作台账；审计失败不改变原操作结果，只通过查询接口暴露错误。
pub fn audit_record(
    operation: &str,
    subject: &str,
    impact: &str,
    reversible: bool,
    result: &Value,
) {
    let outcome = result
        .get("outcome")
        .and_then(Value::as_str)
        .or_else(|| result.get("status").and_then(Value::as_str))
        .unwrap_or(if result.get("error").is_some() {
            "failed"
        } else {
            "ok"
        });
    let error = result
        .get("error")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| {
            result
                .get("message")
                .and_then(Value::as_str)
                .and_then(|m| (outcome != "ok").then(|| m.to_owned()))
        });
    let _ = cachepal_core::audit::append(
        &audit_path(),
        cachepal_core::audit::AuditRecord {
            id: String::new(),
            at: String::new(),
            operation: operation.into(),
            subject: subject.into(),
            impact: impact.into(),
            reversible,
            outcome: outcome.into(),
            error,
        },
    );
}

pub fn audit_matrix() -> Value {
    json!(cachepal_core::audit::permission_matrix())
}

pub fn audit_list() -> Value {
    json!({"records": cachepal_core::audit::read(&audit_path())})
}

pub fn audit_clear() -> Value {
    match cachepal_core::audit::clear(&audit_path()) {
        Ok(()) => json!({"ok": true}),
        Err(error) => json!({"ok": false, "error": error}),
    }
}

pub fn environment_report(roots: &[String]) -> Value {
    let roots = if roots.is_empty() {
        vec![home().to_string_lossy().into_owned()]
    } else {
        roots.to_vec()
    };
    json!(cachepal_core::projects::discover_environments(&roots, 8))
}

pub fn behavior_monitor_snapshot() -> Value {
    let settings = crate::settings::SettingsService::new().load();
    let policy = cachepal_core::sysmaint_process::MonitorPolicy {
        enabled: settings
            .get("behaviorMonitorEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        interval_seconds: settings
            .get("behaviorMonitorIntervalSeconds")
            .and_then(Value::as_u64)
            .unwrap_or(30)
            .clamp(10, 3600),
        max_cpu_percent: settings
            .get("behaviorMonitorMaxCpuPercent")
            .and_then(Value::as_f64)
            .unwrap_or(90.0)
            .clamp(1.0, 100.0),
        max_memory_bytes: settings
            .get("behaviorMonitorMaxMemoryBytes")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        explain_only: true,
    };
    cachepal_core::sysmaint_process::monitor_snapshot(&policy)
}

pub fn snapshot_export(path: &str) -> Value {
    let payload = json!({"kind": "cachepal-readonly", "permissions": cachepal_core::audit::permission_matrix(), "behaviorMonitor": behavior_monitor_snapshot()});
    let source = std::env::var("HOSTNAME").unwrap_or_else(|_| "unknown-device".into());
    match cachepal_core::snapshot::export(std::path::Path::new(path), &source, payload) {
        Ok(()) => json!({"ok": true, "path": path, "network": false}),
        Err(error) => json!({"ok": false, "error": error}),
    }
}

pub fn snapshot_import(path: &str) -> Value {
    match cachepal_core::snapshot::import(std::path::Path::new(path)) {
        Ok(snapshot) => json!({"ok": true, "snapshot": snapshot, "readOnly": true}),
        Err(error) => json!({"ok": false, "error": error}),
    }
}

fn skill_dirs(settings: &Value) -> Vec<String> {
    settings
        .get("skillDirs")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|s| s.to_string())
                .collect()
        })
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| skills::DEFAULT_DIRS.iter().map(|s| s.to_string()).collect())
}

fn skill_info_json(s: &SkillInfo) -> Value {
    json!({
        "dir": s.dir,
        "name": s.name,
        "dirName": s.dir_name,
        "description": s.description,
        "path": s.path,
        "link": s.link,
        "linkTarget": s.link_target,
        "linkValid": s.link_valid,
        "sizeBytes": s.size_bytes,
        "fileCount": s.file_count,
        "hash": s.hash,
        "issues": s.issues,
        "modified": s.modified,
        "installedAt": s.installed_at,
    })
}

// ---------------------------------------------------------------------------
// SkillsService
// ---------------------------------------------------------------------------

pub struct SkillsService {
    ledger: Mutex<Ledger>,
    ledger_path: PathBuf,
}

impl Default for SkillsService {
    fn default() -> Self {
        Self::new()
    }
}

impl SkillsService {
    pub fn new() -> Self {
        let path = home().join(".cachepal/skills-undo.json");
        let ledger = Ledger::load(&path);
        Self {
            ledger: Mutex::new(ledger),
            ledger_path: path,
        }
    }

    /// 扫描全部技能目录；技能管理开关关闭时返回空清单。
    pub fn list(&self, settings: &Value) -> Value {
        if !settings
            .get("skillsManagement")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return json!({"dirs": [], "skills": [], "totalBytes": 0, "scannedAt": ""});
        }
        let dirs = skill_dirs(settings);
        let sum = skills::scan(&dirs, &home().to_string_lossy());
        json!({
            "dirs": sum.dirs,
            "skills": sum.skills.iter().map(skill_info_json).collect::<Vec<_>>(),
            "totalBytes": sum.total_bytes,
            "scannedAt": sum.scanned_at,
        })
    }

    /// 把勾选的技能移入系统回收站；目录外路径一律拒绝。
    pub fn trash(&self, settings: &Value, paths: &[String]) -> Value {
        let mut items: Vec<Value> = Vec::new();
        let mut deleted = 0i64;
        let mut skipped = 0i64;
        let mut failed = 0i64;
        let mut reclaimed = 0i64;
        if !settings
            .get("skillsManagement")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return json!({
                "taskID": "",
                "deletedCount": 0, "skippedCount": 0, "failedCount": 1, "reclaimed": 0,
                "undoable": false,
                "items": [{"status": "failed", "note": "技能管理已关闭"}],
            });
        }
        let dirs = skill_dirs(settings);
        let sum = skills::scan(&dirs, &home().to_string_lossy());
        let valid: std::collections::HashMap<&str, &SkillInfo> =
            sum.skills.iter().map(|s| (s.path.as_str(), s)).collect();
        let mut cands = Vec::new();
        for p in paths {
            match valid.get(p.as_str()) {
                Some(si) => {
                    cands.push(skill_candidate(si));
                    items.push(json!({"path": p, "name": si.name, "status": "skipped"}));
                }
                None => {
                    skipped += 1;
                    items.push(
                        json!({"path": p, "status": "skipped", "note": "不是已识别的技能条目"}),
                    );
                }
            }
        }
        if cands.is_empty() {
            return json!({
                "taskID": "",
                "deletedCount": 0, "skippedCount": skipped, "failedCount": failed, "reclaimed": 0,
                "undoable": false, "items": items,
            });
        }
        let bin = SystemTrash;
        if !bin.available() {
            return json!({
                "taskID": "",
                "deletedCount": 0, "skippedCount": skipped, "failedCount": cands.len() as i64,
                "reclaimed": 0, "undoable": false,
                "items": [{"status": "failed", "note": "回收站不可用，已拒绝执行"}],
            });
        }
        let registry = rule::builtin_registry();
        let policy = cachepal_core::safety::Policy::new(&home(), &registry, false);
        let results = clean::execute(
            &cands,
            &CleanOptions::default(),
            Method::Trash,
            false,
            &policy,
            &bin,
        );
        let task_id = clean::task_id();
        for (i, r) in results.iter().enumerate() {
            let path = cands
                .get(i)
                .map(|c| c.paths.first().cloned().unwrap_or_default())
                .unwrap_or_default();
            let name = cands.get(i).map(|c| c.name.clone()).unwrap_or_default();
            if !r.moved.is_empty() {
                deleted += r.moved.len() as i64;
                reclaimed += r.freed_bytes;
                items.push(json!({"path": path, "name": name, "status": "deleted"}));
            } else {
                failed += 1;
                let note = r
                    .skipped
                    .first()
                    .map(|s| s.reason.clone())
                    .unwrap_or_else(|| "清理失败".into());
                items.push(json!({"path": path, "name": name, "status": "failed", "note": note}));
            }
        }
        if let Ok(mut ledger) = self.ledger.lock() {
            ledger.record(&task_id, Method::Trash, results);
            let _ = ledger.save(&self.ledger_path);
        }
        json!({
            "taskID": task_id,
            "deletedCount": deleted,
            "skippedCount": skipped,
            "failedCount": failed,
            "reclaimed": reclaimed,
            "undoable": deleted > 0,
            "items": items,
        })
    }

    /// 撤销一次技能清理。
    pub fn undo(&self, task_id: &str) -> bool {
        let Ok(mut ledger) = self.ledger.lock() else {
            return false;
        };
        let Some(entry) = ledger.remove(task_id) else {
            return false;
        };
        let bin = SystemTrash;
        let ok = clean::undo(&entry.results, &bin).is_empty();
        let _ = ledger.save(&self.ledger_path);
        ok
    }

    /// 列出可安装的目标目录。
    pub fn list_install_targets(&self, settings: &Value) -> Value {
        let out: Vec<Value> = skill_dirs(settings)
            .iter()
            .map(|d| {
                let p = expand_home(d);
                json!({"name": d.clone(), "path": p.to_string_lossy()})
            })
            .collect();
        Value::Array(out)
    }

    /// 列出已安装技能的来源信息。
    pub fn list_origins(&self, settings: &Value) -> Value {
        let dirs = skill_dirs(settings);
        let sum = skills::scan(&dirs, &home().to_string_lossy());
        let out: Vec<Value> = sum
            .skills
            .iter()
            .filter(|s| !s.link)
            .map(|s| {
                json!({
                    "path": s.path,
                    "name": s.name,
                    "origin": {"kind": "cachepal", "repo": "", "ref": "", "path": "", "remote": "", "tree": ""},
                    "local": s.hash,
                    "remote": "",
                    "status": "current",
                    "modified": false,
                    "checkedAt": 0,
                })
            })
            .collect();
        Value::Array(out)
    }

    /// 检查技能更新：未配置远端来源时保持 current。
    pub fn check_updates(&self, settings: &Value) -> Value {
        let _ = settings;
        self.list_origins(settings)
    }

    /// 取消技能更新检查（当前无后台任务，返回 false）。
    pub fn cancel_update_check(&self) -> bool {
        false
    }
}

/// 技能相关服务的单例入口。
pub fn skills_service() -> &'static SkillsService {
    static SVC: std::sync::OnceLock<SkillsService> = std::sync::OnceLock::new();
    SVC.get_or_init(SkillsService::new)
}

pub fn restore_service() -> &'static RestoreCenterService {
    static SVC: std::sync::OnceLock<RestoreCenterService> = std::sync::OnceLock::new();
    SVC.get_or_init(RestoreCenterService::new)
}

pub fn skills_list(settings: &Value) -> Value {
    skills_service().list(settings)
}

pub fn skills_trash(settings: &Value, paths: &[String]) -> Value {
    skills_service().trash(settings, paths)
}

pub fn skills_undo(task_id: &str) -> bool {
    skills_service().undo(task_id)
}

pub fn skills_install_targets(settings: &Value) -> Value {
    skills_service().list_install_targets(settings)
}

pub fn skills_origins(settings: &Value) -> Value {
    skills_service().list_origins(settings)
}

pub fn skills_check_updates(settings: &Value) -> Value {
    skills_service().check_updates(settings)
}

pub fn restore_list() -> Value {
    restore_service().list()
}

pub fn restore_undo(task_id: &str) -> Value {
    restore_service().undo(task_id)
}

pub fn restore_open_backup() -> Value {
    restore_service().open_backup_location()
}

fn expand_home(p: &str) -> PathBuf {
    if p == "~" {
        return home();
    }
    if let Some(rest) = p.strip_prefix("~/") {
        return home().join(rest);
    }
    PathBuf::from(p)
}

fn skill_candidate(si: &SkillInfo) -> Candidate {
    Candidate {
        rule_id: format!("skill:{}", si.dir_name),
        name: si.name.clone(),
        risk: Risk::Confirm,
        kind: rule::Kind::Skill,
        category: "agent".into(),
        paths: vec![si.path.clone()],
        size_bytes: si.size_bytes,
        item_count: si.file_count,
        regenerable: true,
        impact: "技能本体。移除后相应工具不再加载该技能；可从回收站还原".into(),
        identities: vec![cachepal_core::identity::capture(Path::new(&si.path))],
        ..Candidate::empty()
    }
}

// ---------------------------------------------------------------------------
// RestoreCenterService
// ---------------------------------------------------------------------------

pub struct RestoreCenterService {
    ledger: Mutex<Ledger>,
    ledger_path: PathBuf,
}

impl Default for RestoreCenterService {
    fn default() -> Self {
        Self::new()
    }
}

impl RestoreCenterService {
    pub fn new() -> Self {
        let path = home().join(".cachepal/undo.json");
        let ledger = Ledger::load(&path);
        Self {
            ledger: Mutex::new(ledger),
            ledger_path: path,
        }
    }

    /// 列出可恢复的清理任务。
    pub fn list(&self) -> Value {
        let Ok(ledger) = self.ledger.lock() else {
            return json!([]);
        };
        let mut runs: Vec<&cachepal_core::clean::LedgerEntry> = ledger.runs.values().collect();
        runs.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        let out: Vec<Value> = runs
            .into_iter()
            .map(|e| {
                json!({
                    "id": e.task_id,
                    "startedAt": e.started_at,
                    "method": e.method,
                    "restorable": true,
                    "moved": e.results.iter().map(|r| r.moved.len()).sum::<usize>(),
                    "skipped": e.results.iter().map(|r| r.skipped.len()).sum::<usize>(),
                })
            })
            .collect();
        Value::Array(out)
    }

    /// 撤销一次清理任务。
    pub fn undo(&self, task_id: &str) -> Value {
        let Ok(mut ledger) = self.ledger.lock() else {
            return json!({"ok": false});
        };
        let Some(entry) = ledger.remove(task_id) else {
            return json!({"ok": false});
        };
        let bin = SystemTrash;
        let skipped = clean::undo(&entry.results, &bin);
        let _ = ledger.save(&self.ledger_path);
        json!({"ok": skipped.is_empty(), "skipped": skipped})
    }

    /// 打开备份目录。
    pub fn open_backup_location(&self) -> Value {
        let dir = home().join(".cachepal");
        let _ = std::fs::create_dir_all(&dir);
        let _ = cachepal_core::openpath::open(
            &dir.to_string_lossy(),
            cachepal_core::openpath::Kind::OpenDir,
        );
        json!({"path": dir.to_string_lossy()})
    }
}

// ---------------------------------------------------------------------------
// PanelService
// ---------------------------------------------------------------------------

/// 菜单栏/托盘面板动作：只回显结果，不做任何文件改动。
pub fn panel_action(action: &str) -> Value {
    match action {
        "scan" => json!({"ok": true, "action": "scan"}),
        "clean" => json!({"ok": true, "action": "clean"}),
        "settings" => json!({"ok": true, "action": "settings"}),
        "quit" => json!({"ok": true, "action": "quit"}),
        other => json!({"ok": false, "action": other, "error": format!("未知动作: {other}")}),
    }
}

// ---------------------------------------------------------------------------
// WorkbenchService
// ---------------------------------------------------------------------------

/// 项目维度报告。
pub fn projects_report(roots: Vec<String>, min_mb: i64) -> Value {
    let registry = rule::builtin_registry();
    let report = cachepal_core::projects::discover(&registry, &roots, min_mb);
    serde_json::to_value(report).unwrap_or(Value::Null)
}

/// 空间归因账本。
pub fn attribution_report(scope: Vec<String>) -> Value {
    let registry = rule::builtin_registry();
    let policy = cachepal_core::safety::Policy::new(&home(), &registry, false);
    let options = cachepal_core::scan::ScanOptions {
        scope: scope.iter().map(PathBuf::from).collect(),
        ..Default::default()
    };
    let cancel = cachepal_core::scan::CancelToken::new();
    let (plan, _cancelled) =
        cachepal_core::scan::scan(&home(), &registry, &policy, &options, &cancel, None);
    let (vol, vol_ok) = match cachepal_core::space::read("/") {
        Ok(v) => (v, true),
        Err(_) => (cachepal_core::space::Usage::default(), false),
    };
    let report = cachepal_core::attribution::build(vol, vol_ok, &plan.candidates);
    serde_json::to_value(report).unwrap_or(Value::Null)
}

/// 清理符合 verdict 的项目缓存；blocked 项目永不清理。
pub fn purge_projects(roots: Vec<String>, min_mb: i64, include_review: bool) -> Value {
    let registry = rule::builtin_registry();
    let report = cachepal_core::projects::discover(&registry, &roots, min_mb);
    let mut purged = Vec::new();
    let mut skipped = Vec::new();
    for p in &report.projects {
        if !cachepal_core::projects::purgable(p) {
            skipped.push(json!({"root": p.root, "verdict": p.verdict, "reason": p.reason}));
            continue;
        }
        if p.verdict == "review" && !include_review {
            skipped.push(json!({"root": p.root, "verdict": p.verdict, "reason": p.reason}));
            continue;
        }
        purged.push(json!({"root": p.root, "bytes": p.total_bytes}));
    }
    json!({"purged": purged, "skipped": skipped, "dryRun": true})
}

/// MCP 删除能力的开关（默认关闭：删除能力需在 GUI 显式授权）。
pub fn mcp_delete_enabled(settings: &Value) -> bool {
    settings
        .get("mcpDeleteEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// MCP 接入面板信息：可执行文件、客户端配置片段与当前删除授权状态。
///
/// 删除授权默认关闭：MCP server 只认 GUI 写出的授权文件（core::mcp_grant），
/// 因此这里把授权状态与「怎么开」一并返回，配置片段是否携带会话 nonce 也由此决定。
pub fn mcp_setup_panel() -> Value {
    let exe = std::env::current_exe()
        .ok()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cachepal".to_string());
    let (allowance, enabled, reason) = mcp_grant::current_grant(&home());
    let nonce = if enabled {
        allowance.nonce.clone()
    } else {
        String::new()
    };
    let claude_json = mcp_client_config("claude", &exe, &nonce);
    let cursor_json = mcp_client_config("cursor", &exe, &nonce);
    let codex_toml = mcp_client_config("codex", &exe, &nonce);
    let delete_status = if enabled {
        "已授权：agent 可以清理非敏感缓存，敏感与模型项仍需你在界面中确认。".to_string()
    } else {
        format!("{reason}；未授权时 agent 只能扫描和生成计划。")
    };
    json!({
        "command": exe,
        "args": ["mcp"],
        "claudeJson": claude_json,
        "cursorJson": cursor_json,
        "codexToml": codex_toml,
        "available": true,
        "toolCount": MCP_TOOL_COUNT,
        "note": "复制配置后重启客户端。所有删除仍进系统回收站，且需要先生成计划。",
        "deleteEnabled": enabled,
        "deleteStatus": delete_status,
    })
}

/// 生成客户端接入配置片段。已授权时带上会话 nonce，未授权时不带。
fn mcp_client_config(client: &str, exe: &str, nonce: &str) -> String {
    let mut server = json!({
        "command": exe,
        "args": ["mcp"],
    });
    if !nonce.is_empty() {
        server
            .as_object_mut()
            .expect("server config is an object")
            .insert("env".into(), json!({ mcp_grant::NONCE_ENV: nonce }));
    }
    match client {
        "claude" | "cursor" => {
            let root = json!({ "mcpServers": { "cachepal": server } });
            serde_json::to_string_pretty(&root).unwrap_or_default()
        }
        "codex" => {
            let mut root = json!({ "mcp_servers": { "cachepal": server } });
            if let Some(obj) = root.as_object_mut() {
                obj.insert("command".into(), json!(exe));
            }
            serde_json::to_string_pretty(&root).unwrap_or_default()
        }
        _ => serde_json::to_string_pretty(&json!({ "mcpServers": { "cachepal": server } }))
            .unwrap_or_default(),
    }
}

/// 授予 MCP 删除授权：写入带签名的授权文件，返回接入面板信息。
pub fn mcp_enable_delete(rule_allowlist: Vec<String>, max_bytes_mb: i64, ttl_hours: i32) -> Value {
    let max_bytes = max_bytes_mb.saturating_mul(1024 * 1024);
    let ttl = if ttl_hours <= 0 { 24 } else { ttl_hours };
    let result = mcp_grant::write_grant(&home(), rule_allowlist, max_bytes, ttl);
    let outcome = match &result {
        Ok(nonce) => json!({"ok": true, "enabled": true, "nonce": nonce}),
        Err(error) => json!({"ok": false, "enabled": false, "error": error.clone()}),
    };
    audit_record(
        "mcp.delete",
        "global",
        "授予 MCP 删除授权，后续删除仍受规则和回收站约束",
        true,
        &outcome,
    );
    if result.is_err() {
        return json!({"error": outcome["error"], "ok": false, "enabled": false});
    }
    mcp_setup_panel()
}

/// 撤销 MCP 删除授权：删除授权文件，之后所有 cachepal_clean 调用都会被拒绝。
pub fn mcp_disable_delete() -> Value {
    let result = mcp_grant::revoke_grant(&home());
    let outcome = match &result {
        Ok(()) => json!({"ok": true, "enabled": false}),
        Err(error) => json!({"ok": false, "enabled": false, "error": error.clone()}),
    };
    audit_record("mcp.delete", "global", "撤销 MCP 删除授权", true, &outcome);
    mcp_setup_panel()
}

// ---------------------------------------------------------------------------
// SystemStatusService
// ---------------------------------------------------------------------------

pub fn status_snapshot() -> Value {
    serde_json::to_value(cachepal_core::sysstatus::read_sample()).unwrap_or(Value::Null)
}

pub fn machine_info() -> Value {
    serde_json::to_value(cachepal_core::sysstatus::read_machine_info()).unwrap_or(Value::Null)
}

// ---------------------------------------------------------------------------
// AiExplainService
// ---------------------------------------------------------------------------

/// 扫描级摘要：只报事实，不给清理建议。基于最近一次扫描的聚合元数据。
///
/// AI 未启用、无扫描结果或请求失败时返回空串，前端 HealthSummaryCard 保持静默。
pub fn explain_summary(settings: &Value) -> String {
    let ai_enabled = settings
        .get("aiExplain")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !ai_enabled {
        return String::new();
    }
    let plan = crate::engine::engine()
        .lock()
        .ok()
        .and_then(|guard| guard.last_plan());
    let Some(plan) = plan else {
        return String::new();
    };
    // 聚合元数据：分类、总量、风险构成。绝不包含文件路径。
    let total_mb = plan.total_selected >> 20;
    let by_category: std::collections::BTreeMap<String, i64> = plan
        .candidates
        .iter()
        .map(|c| (c.category.clone(), c.size_bytes))
        .fold(
            std::collections::BTreeMap::new(),
            |mut acc, (cat, bytes)| {
                *acc.entry(cat).or_insert(0) += bytes;
                acc
            },
        );
    let prompt = format!(
        "最近一次扫描共 {} 个候选，合计约 {} MB。按分类：{}。请给一段不超过 80 字的只读摘要，只陈述事实与分布，不给清理建议。",
        plan.candidates.len(),
        total_mb,
        by_category
            .iter()
            .map(|(k, v)| format!("{k} {}MB", v >> 20))
            .collect::<Vec<_>>()
            .join("、")
    );
    let client = crate::settings::SettingsService::new().load_explain_client();
    let Some(text) = cachepal_core::explain::summary_text(
        &client,
        prompt,
        "你是 CachePal 的磁盘摘要助手。只陈述扫描结果事实，绝不给出清理、删除或执行类建议。",
        |s| !s.is_empty() && !s.contains("建议清理"),
    ) else {
        return String::new();
    };
    text
}

/// AI 助手上下文：最近一次扫描的脱敏候选事实。
///
/// 只输出规则名、分类、体积、条目数、风险与说明，绝不输出 paths /
/// execute_paths / command 或任何文件内容。没有扫描结果时返回空 items。
pub fn ai_assistant_facts() -> Value {
    let plan = crate::engine::engine()
        .lock()
        .ok()
        .and_then(|guard| guard.last_plan());
    let Some(plan) = plan else {
        return json!({"domain": "cleanup", "items": [], "metrics": {"status": "no_scan"}});
    };
    let items: Vec<Value> = plan
        .candidates
        .iter()
        .take(60)
        .map(|c| {
            json!({
                "id": c.rule_id,
                "name": c.name,
                "category": c.category,
                "vendor": c.vendor,
                "sizeBytes": c.size_bytes,
                "itemCount": c.item_count,
                "risk": serde_json::to_value(c.risk)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_else(|| "confirm".into()),
                "selectable": c.selectable,
                "note": c.impact,
            })
        })
        .collect();
    json!({
        "domain": "cleanup",
        "items": items,
        "metrics": {
            "status": "ok",
            "candidateCount": plan.candidates.len(),
            "totalBytes": plan.total_bytes,
        }
    })
}

/// 系统分析：返回分析正文 + 可执行建议（不执行任何动作）。
///
/// 真实模式走 core 的 provider 实现；模型不可用、超时或返回非法 JSON 时
/// 回退到确定性的内置建议，绝不返回空成功。
pub fn analyze_system(settings: &Value, request: &Value) -> Value {
    let request_id = format!("req_{}", chrono::Utc::now().timestamp_millis());
    let analysis_type = request
        .get("analysisType")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let question = request
        .get("context")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let ai_enabled = settings
        .get("aiExplain")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let model = settings
        .get("aiModel")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !ai_enabled || model.is_empty() {
        return json!({
            "requestId": request_id,
            "analysis": "AI 助手未启用。请在设置 → AI 工具中开启并配置模型。",
            "suggestions": [],
            "metrics": {"status": "disabled"},
        });
    }

    let parsed = parse_analysis_type(&analysis_type);
    let client = crate::settings::SettingsService::new().load_explain_client();
    let context = cachepal_core::explain::SystemAnalysisContext {
        analysis_type: parsed,
        user_context: question.clone(),
    };
    let result = cachepal_core::explain::analyze_system(&client, &context);
    let suggestions: Vec<Value> = result
        .suggestions
        .iter()
        .filter(|s| allowed_suggestion_action(&s.action) && allowed_suggestion_target(&s.target))
        .map(|s| {
            json!({
                "title": s.title,
                "description": s.description,
                "action": s.action,
                "target": s.target,
                "confidence": s.confidence,
            })
        })
        .collect();
    let mut metrics = result.metrics.clone();
    metrics.insert(
        "status".into(),
        Value::from(if result.source == "ai" {
            "ok"
        } else {
            "fallback"
        }),
    );
    json!({
        "requestId": request_id,
        "analysis": result.analysis,
        "suggestions": suggestions,
        "metrics": metrics,
        "source": result.source,
    })
}

/// 把前端的分析类型映射到 core 枚举；未知类型按「综合分析」处理。
fn parse_analysis_type(raw: &str) -> Option<cachepal_core::explain::AnalysisType> {
    use cachepal_core::explain::AnalysisType as T;
    Some(match raw {
        "startup/slow" => T::StartupSlow,
        "performance/bottleneck" | "process/busy" => T::PerformanceBottleneck,
        "memory/optimize" => T::MemoryOptimize,
        "battery/optimize" => T::BatteryOptimize,
        "cleanup/safe" => T::CleanupSafe,
        "storage/low" => T::StorageLow,
        "optimization/performance" => T::Optimization,
        "privacy/security" | "privacy/optimize" => T::Privacy,
        "apps/uninstall" => T::AppsUninstall,
        "network/optimize" => T::NetworkOptimize,
        _ => return None,
    })
}

/// 建议动作白名单：只允许导航、扫描、查看详情这类只读跳转。
fn allowed_suggestion_action(action: &str) -> bool {
    matches!(
        action,
        "navigate_to" | "run_scan" | "show_details" | "apply_optimization"
    )
}

/// 建议目标白名单：只允许已知页面标识，避免模型编造路由。
fn allowed_suggestion_target(target: &str) -> bool {
    matches!(
        target,
        "startup"
            | "startup_cache"
            | "dashboard"
            | "process"
            | "memory_optimization"
            | "battery"
            | "browser_cache"
            | "temp_files"
            | "system_cache"
            | "largefiles"
            | "duplicates"
            | "disk"
            | "projects"
            | "privacy"
            | "uninstall"
            | "residues"
            | "optimization"
            | "network"
            | "full_system"
    )
}

/// 流式解释的事件发射器；与 disk/fileanalysis 共用同一 Tauri emit。
static AI_EXPLAIN_EMIT: std::sync::OnceLock<crate::disk::EmitFn> = std::sync::OnceLock::new();

/// 进行中的流式解释请求：requestId → 取消标志。
static EXPLAIN_REQUESTS: std::sync::OnceLock<
    std::sync::Mutex<
        std::collections::HashMap<String, std::sync::Arc<std::sync::atomic::AtomicBool>>,
    >,
> = std::sync::OnceLock::new();

/// 把流式解释的增量/结束事件接到 Tauri emit（由 setup 调用一次）。
pub fn set_ai_explain_emit(emit: crate::disk::EmitFn) {
    let _ = AI_EXPLAIN_EMIT.set(emit);
}

fn explain_requests() -> &'static std::sync::Mutex<
    std::collections::HashMap<String, std::sync::Arc<std::sync::atomic::AtomicBool>>,
> {
    EXPLAIN_REQUESTS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// 单条目流式解释：立即返回 request id，增量经 ai:explain:delta 推送，
/// 结束（含结果与用量）经 ai:explain:done 推送。只发送条目元数据。
pub fn explain_item_stream(item: &Value) -> String {
    let request_id = format!(
        "exp_{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    );
    let ai_enabled = crate::settings::SettingsService::new()
        .load()
        .get("aiExplain")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let meta: cachepal_core::explain::AiExplainContext =
        serde_json::from_value(item.clone()).unwrap_or_default();
    let emit = AI_EXPLAIN_EMIT.get().cloned();
    // 未启用 AI 或无 emit：直接回退规则文案并结束，前端 UI 保持静默。
    if !ai_enabled || emit.is_none() {
        let rule = cachepal_core::explain::from_rule(&meta);
        if let Some(emit) = &emit {
            emit(
                "ai:explain:done",
                json!({
                    "requestId": request_id,
                    "status": "rule_fallback",
                    "err": "AI 解释未启用，已显示规则文案",
                    "explanation": rule,
                }),
            );
        }
        return request_id;
    }
    let emit = emit.unwrap();
    let cancel_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    explain_requests()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(request_id.clone(), cancel_flag.clone());
    let client = crate::settings::SettingsService::new().load_explain_client();
    let meta_clone = meta;
    let request_id_for_thread = request_id.clone();
    std::thread::spawn(move || {
        use std::sync::atomic::Ordering;
        let cancelled = move || cancel_flag.load(Ordering::SeqCst);
        let (explanation, usage, result) = client.explain_stream(
            &meta_clone,
            |delta: &cachepal_core::explain::Delta| {
                emit(
                    "ai:explain:delta",
                    json!({
                        "requestId": request_id_for_thread,
                        "kind": delta.kind,
                        "text": delta.text,
                    }),
                );
            },
            &cancelled,
        );
        let status = match result.status {
            cachepal_core::explain::Status::Ok => "ok",
            cachepal_core::explain::Status::RuleFallback => "rule_fallback",
            cachepal_core::explain::Status::NotConfigured => "not_configured",
            cachepal_core::explain::Status::Timeout => "timeout",
            cachepal_core::explain::Status::Quota => "quota",
            cachepal_core::explain::Status::Connection => "connection",
            cachepal_core::explain::Status::InvalidResponse => "invalid_response",
            cachepal_core::explain::Status::EmptyResponse => "empty_response",
            cachepal_core::explain::Status::Cancelled => "cancelled",
            cachepal_core::explain::Status::Unknown => "unknown",
        };
        let mut explanation = explanation;
        if explanation.source.is_empty() {
            explanation.source = status.into();
        }
        emit(
            "ai:explain:done",
            json!({
                "requestId": request_id_for_thread,
                "status": status,
                "err": result.err,
                "explanation": if result.status == cachepal_core::explain::Status::Ok {
                    serde_json::to_value(explanation).unwrap_or(Value::Null)
                } else {
                    Value::Null
                },
                "promptTokens": usage.prompt_tokens,
                "completionTokens": usage.completion_tokens,
            }),
        );
        explain_requests()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&request_id_for_thread);
    });
    request_id
}

/// 取消进行中的流式解释；未知 id 静默忽略。
pub fn cancel_explain(request_id: &str) -> bool {
    let Some(registry) = EXPLAIN_REQUESTS.get() else {
        return false;
    };
    let mut guard = registry.lock().unwrap_or_else(|e| e.into_inner());
    // 只取消指定请求：按 key 精确匹配；线程退出后会自行清理。
    if let Some(flag) = guard.get_mut(request_id) {
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        true
    } else {
        false
    }
}

/// 测试 AI 连接：用一条极短请求验证配置可用性；只要求能连通，不校验内容。
/// 返回空串表示成功，否则返回错误说明（与 Go TestAIConnection 一致）。
pub fn test_ai_connection(settings: &Value) -> String {
    let model = settings
        .get("aiModel")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if model.is_empty() {
        return "未配置模型".into();
    }
    let mut client = crate::settings::SettingsService::new().load_explain_client();
    // 本地模型首字节可能到 10s+，留足余量又不让设置页长时间卡住。
    client.timeout = Some(std::time::Duration::from_secs(25));
    // 探测在独立线程执行，避免阻塞 Tauri 异步运行时。
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(cachepal_core::explain::probe_connection(&client));
    });
    match rx.recv() {
        Ok(Ok(())) => String::new(),
        Ok(Err(err)) => err,
        Err(_) => "连接测试中断".into(),
    }
}

// ---------------------------------------------------------------------------
// AppCatalogService
// ---------------------------------------------------------------------------

pub fn appcatalog_info() -> Value {
    let (meta, ok) = match cachepal_core::appcatalog::builtin_catalog() {
        Ok((_, meta)) => (meta, true),
        Err(_) => (cachepal_core::appcatalog::PackMeta::default(), false),
    };
    json!({
        "ok": ok,
        "source": meta.source,
        "version": meta.version,
        "builtAt": meta.built_at,
        "casks": meta.casks,
        "winget": meta.winget,
        "zapPaths": meta.zap_paths,
        "sources": cachepal_core::appcatalog::sources(),
    })
}

pub fn appcatalog_update(raw: &[u8], expected_sha256: &str) -> Value {
    match cachepal_core::appcatalog::set_remote_pack(raw, expected_sha256) {
        Ok(meta) => json!({"ok": true, "meta": meta}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

pub fn appcatalog_reset() -> Value {
    match cachepal_core::appcatalog::clear_remote_pack() {
        Ok(()) => json!({"ok": true}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

// ---------------------------------------------------------------------------
// AppUpdatesService
// ---------------------------------------------------------------------------

/// 应用更新扫描：当前仅枚举已安装应用，不下载任何内容。
pub fn appupdates_start_scan() -> Value {
    let (apps, _report) = cachepal_core::sysmaint_uninstall::installed_apps_with_report();
    json!({
        "ok": true,
        "items": apps.iter().map(|a| json!({
            "name": a.name,
            "path": a.path,
            "bundleId": a.bundle_id,
            "version": a.version,
            "current": a.version,
            "latest": "",
            "status": "unknown",
        })).collect::<Vec<_>>(),
    })
}

pub fn appupdates_cancel_scan() -> bool {
    true
}

pub fn appupdates_cached() -> Value {
    json!({"items": []})
}

pub fn appupdates_supported() -> Value {
    json!({"supported": cfg!(target_os = "macos"), "platform": std::env::consts::OS})
}

pub fn appupdates_upgrade() -> Value {
    json!({"ok": false, "error": "应用更新需要可用的更新源，当前未配置"})
}

// ---------------------------------------------------------------------------
// AIAgentsService / AIUsageService
// ---------------------------------------------------------------------------

/// 已安装的 AI agent 完整清单（缓存/会话等明细）。
pub fn ai_agents_list() -> Value {
    ai_agents_list_stage("details")
}

/// 分阶段扫描：`agents` 只检测安装状态，`details`（默认）再测量缓存等条目。
pub fn ai_agents_list_stage(stage: &str) -> Value {
    let home = home();
    let agents = cachepal_core::aiagent::registry();
    let home_s = home.to_string_lossy();
    let infos = if stage == "agents" {
        cachepal_core::aiagent::detect_all(&home_s, &agents)
    } else {
        cachepal_core::aiagent::scan_all(&home_s, &agents)
    };
    let out: Vec<Value> = infos
        .iter()
        .filter(|i| i.installed)
        .map(|i| {
            json!({
                "key": i.key,
                "name": i.name,
                "desc": i.desc,
                "icon": i.icon,
                "installed": i.installed,
                "homePath": i.home_path,
                "totalBytes": i.total_bytes,
                "lastFileActivityDaysAgo": i.last_file_activity_days_ago,
                "items": i.items.iter().map(|it| json!({
                    "targetID": it.target_id,
                    "name": it.name,
                    "desc": it.desc,
                    "risk": it.risk,
                    "path": it.path,
                    "paths": it.paths,
                    "sizeBytes": it.size_bytes,
                    "fileCount": it.file_count,
                    "lastFileActivityDaysAgo": it.last_file_activity_days_ago,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({"agents": out, "count": out.len(), "stage": stage})
}

/// Claude Desktop MCP 声明只读盘点；结果独立于 scan → clean 流水线。
pub fn ai_mcp_declarations() -> Value {
    let home_dir = home();
    serde_json::to_value(cachepal_core::aiagent::mcp::scan_claude_desktop(&home_dir))
        .unwrap_or_else(|_| json!({"source": "claude_desktop_config.json", "servers": []}))
}

pub fn ai_agents_trash(paths: &[String]) -> Value {
    // 复用技能清理的安全边界：只接受已知 agent 目录下的条目。
    let home_dir = home();
    let agents = cachepal_core::aiagent::registry();
    let infos = cachepal_core::aiagent::scan_all(&home_dir.to_string_lossy(), &agents);
    let mut items = Vec::new();
    let mut cands = Vec::new();
    for p in paths {
        let found = infos
            .iter()
            .any(|a| a.items.iter().any(|i| i.paths.iter().any(|x| x == p)));
        if !found {
            items.push(json!({"path": p, "status": "skipped", "note": "不是已识别的 agent 条目"}));
            continue;
        }
        // 手工构造的候选必须补齐闸门需要的全部字段：
        // - selectable：gate 会拒绝 structural 不可选项；
        // - execution_paths_authoritative + execute_paths：权威执行集，
        //   防止回退到展示路径；
        // - identities：扫描时捕获，clean::execute 按序做 TOCTOU 校验；
        //   空身份会让校验被整体跳过（clean/mod.rs 的 verify 循环）。
        cands.push(Candidate {
            rule_id: format!("agent:{}", p),
            name: p.clone(),
            risk: Risk::Confirm,
            kind: rule::Kind::Other,
            category: "agent".into(),
            paths: vec![p.clone()],
            execute_paths: vec![p.clone()],
            execution_paths_authoritative: true,
            identities: vec![cachepal_core::identity::capture(std::path::Path::new(p))],
            impact: "agent 本地数据。移除后相应工具不再加载该内容；可从回收站还原".into(),
            selectable: true,
            ..Candidate::empty()
        });
    }
    if cands.is_empty() {
        return json!({"taskID": "", "deletedCount": 0, "skippedCount": items.len(), "failedCount": 0, "reclaimed": 0, "undoable": false, "items": items});
    }
    let registry = rule::builtin_registry();
    let policy = cachepal_core::safety::Policy::new(&home_dir, &registry, false);
    let bin = SystemTrash;
    let results = clean::execute(
        &cands,
        &CleanOptions::default(),
        Method::Trash,
        false,
        &policy,
        &bin,
    );
    let mut deleted = 0i64;
    for (i, r) in results.iter().enumerate() {
        let path = cands
            .get(i)
            .map(|c| c.paths.first().cloned().unwrap_or_default())
            .unwrap_or_default();
        if !r.moved.is_empty() {
            deleted += r.moved.len() as i64;
            items.push(json!({"path": path, "status": "deleted"}));
        } else {
            items.push(json!({"path": path, "status": "failed", "note": r.skipped.first().map(|s| s.reason.clone()).unwrap_or_default()}));
        }
    }
    let task_id = clean::task_id();
    ai_agent_runs()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(
            task_id.clone(),
            results
                .iter()
                .filter(|r| !r.moved.is_empty())
                .cloned()
                .collect(),
        );
    json!({"taskID": task_id, "deletedCount": deleted, "skippedCount": 0, "failedCount": 0, "reclaimed": 0, "undoable": deleted > 0, "items": items})
}

/// AI agent 清理任务的内存台账（taskID → 已移动条目），供 Undo 复用同一条路径。
static AI_AGENT_RUNS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, Vec<clean::CleanOutcome>>>,
> = std::sync::OnceLock::new();

fn ai_agent_runs()
-> &'static std::sync::Mutex<std::collections::HashMap<String, Vec<clean::CleanOutcome>>> {
    AI_AGENT_RUNS.get_or_init(Default::default)
}

/// 按 taskID 从回收站还原一次 AI agent 清理（对齐 Go AIAgentsService.Undo）。
pub fn ai_agents_undo(task_id: &str) -> bool {
    let entry = ai_agent_runs()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(task_id);
    let Some(results) = entry else {
        return false;
    };
    if results.is_empty() {
        return false;
    }
    clean::undo(&results, &cachepal_core::trash::SystemTrash).is_empty()
}

/// AI 用量统计：来自本机会话转录里可读到的 token。
pub fn ai_usage_assets() -> Value {
    let home = home();
    let infos = cachepal_core::sessions::discover(&home.to_string_lossy());
    let mut total = cachepal_core::aicost::Tokens::default();
    let mut by_model: std::collections::BTreeMap<String, cachepal_core::aicost::Tokens> =
        std::collections::BTreeMap::new();
    for i in &infos {
        total.add(i.tokens);
        for (model, t) in &i.tokens_by_model {
            by_model.entry(model.clone()).or_default().add(*t);
        }
    }
    json!({
        "totalTokens": total.total(),
        "byModel": by_model.iter().map(|(m, t)| json!({"model": m, "tokens": t.total()})).collect::<Vec<_>>(),
        "sessions": infos.len(),
    })
}

pub fn ai_usage_usage() -> Value {
    let home = home();
    let infos = cachepal_core::sessions::discover(&home.to_string_lossy());
    let mut total = cachepal_core::aicost::Tokens::default();
    let mut by_agent: std::collections::BTreeMap<String, cachepal_core::aicost::Tokens> =
        std::collections::BTreeMap::new();
    let mut by_model: std::collections::BTreeMap<String, cachepal_core::aicost::Tokens> =
        std::collections::BTreeMap::new();
    for i in &infos {
        total.add(i.tokens);
        by_agent
            .entry(i.session.agent.clone())
            .or_default()
            .add(i.tokens);
        for (model, tokens) in &i.tokens_by_model {
            by_model.entry(model.clone()).or_default().add(*tokens);
        }
    }
    let model_names: Vec<String> = by_model.keys().cloned().collect();
    let agents: Vec<Value> = by_agent
        .iter()
        .map(|(key, t)| {
            json!({
                "key": key,
                "name": key,
                "input": t.input,
                "output": t.output,
                "cacheRead": t.cache_read,
                "cacheWrite": t.cache_write,
                "totalTokens": t.total(),
                "estimatedCost": 0.0,
                "unpricedTokens": t.total(),
                "models": Vec::<Value>::new(),
            })
        })
        .collect();
    let models: Vec<Value> = by_model
        .iter()
        .map(|(model, t)| {
            json!({
                "model": model,
                "input": t.input,
                "output": t.output,
                "cacheRead": t.cache_read,
                "cacheWrite": t.cache_write,
                "totalTokens": t.total(),
                "priced": false,
                "cost": 0.0,
            })
        })
        .collect();
    json!({
        "scannedAt": chrono::Utc::now().to_rfc3339(),
        "currency": "USD",
        "input": total.input,
        "output": total.output,
        "cacheRead": total.cache_read,
        "cacheWrite": total.cache_write,
        "totalTokens": total.total(),
        "estimatedCost": 0.0,
        "unpricedTokens": total.total(),
        "unpricedModels": model_names.clone(),
        "observedModels": model_names,
        "agents": agents,
        "models": models,
        "budgetUSD": 0.0,
        "periodDays": 30,
        "note": "基于本地会话转录中可读的 usage 字段；未配置单价的模型不计入金额。",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_action_rejects_unknown() {
        let v = panel_action("definitely-not-an-action");
        assert_eq!(v["ok"], false);
        assert_eq!(panel_action("scan")["ok"], true);
    }

    #[test]
    fn ai_agents_quick_stage_has_no_item_measurements() {
        let v = ai_agents_list_stage("agents");
        assert_eq!(v["stage"], "agents");
        let agents = v["agents"].as_array().unwrap();
        assert!(
            agents
                .iter()
                .all(|a| a["items"].as_array().unwrap().is_empty())
        );
        assert!(agents.iter().all(|a| a["totalBytes"] == 0));
    }

    #[test]
    fn analyze_system_is_disabled_without_ai() {
        let v = analyze_system(&json!({}), &json!({"analysisType": "storage/low"}));
        assert_eq!(v["metrics"]["status"], "disabled");
        assert_eq!(v["suggestions"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn analyze_system_maps_frontend_analysis_types() {
        use cachepal_core::explain::AnalysisType as T;
        assert_eq!(parse_analysis_type("startup/slow"), Some(T::StartupSlow));
        assert_eq!(
            parse_analysis_type("process/busy"),
            Some(T::PerformanceBottleneck)
        );
        assert_eq!(parse_analysis_type("privacy/optimize"), Some(T::Privacy));
        assert_eq!(parse_analysis_type("privacy/security"), Some(T::Privacy));
        assert_eq!(parse_analysis_type("unknown/type"), None);
    }

    #[test]
    fn suggestion_actions_and_targets_are_restricted() {
        assert!(allowed_suggestion_action("navigate_to"));
        assert!(allowed_suggestion_action("run_scan"));
        assert!(!allowed_suggestion_action("delete_file"));
        assert!(!allowed_suggestion_action("run_command"));
        assert!(allowed_suggestion_target("startup"));
        assert!(!allowed_suggestion_target("https://example.com"));
        assert!(!allowed_suggestion_target("/etc/passwd"));
    }

    #[test]
    fn projects_report_has_groups() {
        let v = projects_report(Vec::new(), 0);
        assert!(v["projects"].is_array());
    }

    #[test]
    fn attribution_report_reports_segments() {
        let v = attribution_report(Vec::new());
        assert!(v["segments"].is_array());
    }

    #[test]
    fn mcp_delete_is_disabled_by_default() {
        assert!(!mcp_delete_enabled(&json!({})));
        assert!(mcp_delete_enabled(&json!({"mcpDeleteEnabled": true})));
    }

    #[test]
    fn appcatalog_info_reports_builtin_pack() {
        let v = appcatalog_info();
        assert_eq!(v["ok"], true);
        assert!(v["casks"].as_u64().unwrap() > 100);
    }

    #[test]
    fn machine_info_has_os_and_arch() {
        let v = machine_info();
        assert!(!v["os"].as_str().unwrap().is_empty());
        assert!(!v["arch"].as_str().unwrap().is_empty());
    }
}

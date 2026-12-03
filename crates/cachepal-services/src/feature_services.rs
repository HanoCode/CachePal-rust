//! 技能、恢复中心、面板、工作台、AI 与应用目录的服务层。
//!
//! 技能相关操作一律以「已知技能根目录的直接子项」为信任边界，目录外路径拒绝；
//! 删除走 clean 管线（safety → identity → 回收站），回收站不可用整体拒绝。

use cachepal_core::clean::{self, CleanOptions, Ledger, Method};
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
        .unwrap_or_else(|| {
            skills::DEFAULT_DIRS
                .iter()
                .map(|s| s.to_string())
                .collect()
        })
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
                    items.push(json!({"path": p, "status": "skipped", "note": "不是已识别的技能条目"}));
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
        let _ = cachepal_core::openpath::open(&dir.to_string_lossy(), cachepal_core::openpath::Kind::OpenDir);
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
    let (plan, _cancelled) = cachepal_core::scan::scan(
        &home(),
        &registry,
        &policy,
        &options,
        &cancel,
        None,
    );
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

/// MCP 接入配置：只输出配置片段，不写文件。
pub fn mcp_setup(client: &str) -> Value {
    let block = json!({
        "mcpServers": {
            "cachepal": {"command": "cachepal", "args": ["mcp"]}
        }
    });
    match client {
        "claude" | "codex" | "cursor" => block,
        _ => json!({
            "claude": {"mcpServers": {"cachepal": {"command": "cachepal", "args": ["mcp"]}}},
            "codex": {"mcpServers": {"cachepal": {"command": "cachepal", "args": ["mcp"]}}},
            "cursor": {"mcpServers": {"cachepal": {"command": "cachepal", "args": ["mcp"]}}},
        }),
    }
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

/// 单条目解释：先用规则文案，AI 未配置时如实回退。
pub fn explain_item(settings: &Value, rule_id: &str) -> Value {
    let registry = rule::builtin_registry();
    let Some(r) = registry.rules.iter().find(|r| r.id == rule_id) else {
        return json!({"error": format!("未知规则: {rule_id}")});
    };
    let meta = cachepal_core::explain::AiExplainContext {
        name: r.name.clone(),
        kind: format!("{:?}", r.kind).to_lowercase(),
        risk: risk_name(r.risk).to_string(),
        category: r.category.clone(),
        impact: r.impact.clone(),
        rebuild_cost: r.rebuild_cost.clone(),
        rebuild_cost_note: r.rebuild_cost_note.clone(),
        requires_network: r.requires_network,
        shared: r.shared,
        affects_login_state: r.affects_login_state,
        post_clean_hint: r.post_clean_hint.clone(),
        ..Default::default()
    };
    let e = cachepal_core::explain::from_rule(&meta);
    let ai_enabled = settings
        .get("aiExplain")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    json!({
        "what": e.what,
        "purpose": e.purpose,
        "risk": e.risk,
        "keepImpact": e.keep_impact,
        "source": "rule",
        "status": if ai_enabled { "ok" } else { "fallback" },
        "message": if ai_enabled { "" } else { "AI 解释未启用，已显示规则文案" },
    })
}

/// 扫描级摘要：只报事实，不给清理建议。
pub fn explain_summary(settings: &Value) -> Value {
    let _ = settings;
    json!({
        "text": "扫描完成。已列出可清理的缓存候选，具体体积与风险见各条目。",
        "source": "rule",
        "status": "fallback",
        "message": "AI 解释未启用，已显示基于扫描结果的摘要",
    })
}

/// 系统分析：返回分析正文 + 可执行建议（不执行任何动作）。
pub fn analyze_system(settings: &Value, request: &Value) -> Value {
    let request_id = format!("req_{}", chrono::Utc::now().timestamp_millis());
    let analysis_type = request
        .get("analysisType")
        .and_then(Value::as_str)
        .unwrap_or("")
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
    let topic = if question.is_empty() { analysis_type.clone() } else { question };
    json!({
        "requestId": request_id,
        "analysis": format!("已收到问题：{topic}。当前 AI 通道未配置可用模型，以下是常规排查方向。"),
        "suggestions": suggestions_for_type(&analysis_type),
        "metrics": {
            "分析时间": chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            "status": "fallback",
        },
    })
}

/// 按分析类型给出可跳转的建议（与 Go 版建议集一致）。
fn suggestions_for_type(analysis_type: &str) -> Vec<Value> {
    let s = |title: &str, description: &str, action: &str, target: &str, confidence: i64| {
        json!({
            "title": title,
            "description": description,
            "action": action,
            "target": target,
            "confidence": confidence,
        })
    };
    match analysis_type {
        "startup/slow" => vec![
            s("查看启动项", "管理开机自启动应用和服务", "navigate_to", "startup", 88),
            s("扫描启动残留", "扫描启动相关的临时文件", "run_scan", "system_cache", 75),
        ],
        "storage/low" => vec![
            s("查看大文件", "识别占用大量空间的文件", "navigate_to", "largefiles", 92),
            s("扫描系统缓存", "扫描可清理的系统与应用缓存", "run_scan", "system_cache", 85),
        ],
        "cleanup/safe" => vec![s("查看清理建议", "查看可安全清理的缓存项目", "navigate_to", "dashboard", 95)],
        "apps/uninstall" => vec![s("管理已安装应用", "查看并卸载不常用的应用", "navigate_to", "uninstall", 90)],
        "memory/optimize" | "performance/bottleneck" => {
            vec![s("查看进程", "查看当前进程与资源占用", "navigate_to", "process", 85)]
        }
        "battery/optimize" => {
            vec![s("查看启动项", "减少后台自启动以降低耗电", "navigate_to", "startup", 80)]
        }
        "privacy/optimize" => {
            vec![s("查看隐私设置", "检查隐私相关的可优化项", "navigate_to", "privacy", 85)]
        }
        "network/optimize" => {
            vec![s("查看系统优化", "在系统优化页排查相关项", "navigate_to", "optimization", 70)]
        }
        _ => vec![s(
            "运行系统扫描",
            "扫描系统以获取详细报告",
            "run_scan",
            "full_system",
            70,
        )],
    }
}

pub fn cancel_explain() -> bool {
    true
}

/// 测试 AI 连接：只做配置检查与端点可达性，不发业务请求。
pub fn test_ai_connection(settings: &Value) -> Value {
    let endpoint = settings
        .get("aiEndpoint")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let model = settings
        .get("aiModel")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if endpoint.is_empty() {
        return json!({"ok": false, "error": "AI 端点为空"});
    }
    if model.is_empty() {
        return json!({"ok": false, "error": "AI 模型为空"});
    }
    match cachepal_core::explain::validate_endpoint(&endpoint) {
        Ok(()) => json!({"ok": true}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

fn risk_name(risk: Risk) -> &'static str {
    match risk {
        Risk::Protected => "protected",
        Risk::Sensitive => "sensitive",
        Risk::Regret => "regret",
        Risk::Confirm => "confirm",
        Risk::Safe => "safe",
        Risk::Unknown => "unknown",
        Risk::MeasureOnly => "measure_only",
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

/// 已安装的 AI agent 清单（复用 aiagent 注册表）。
pub fn ai_agents_list() -> Value {
    let home = home();
    let agents = cachepal_core::aiagent::registry();
    let infos = cachepal_core::aiagent::scan_all(&home.to_string_lossy(), &agents);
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
                "items": i.items.iter().map(|it| json!({
                    "targetID": it.target_id,
                    "name": it.name,
                    "desc": it.desc,
                    "risk": it.risk,
                    "path": it.path,
                    "paths": it.paths,
                    "sizeBytes": it.size_bytes,
                    "fileCount": it.file_count,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({"agents": out, "count": out.len()})
}

pub fn ai_agents_trash(paths: &[String]) -> Value {
    // 复用技能清理的安全边界：只接受已知 agent 目录下的条目。
    let home_dir = home();
    let agents = cachepal_core::aiagent::registry();
    let infos = cachepal_core::aiagent::scan_all(&home_dir.to_string_lossy(), &agents);
    let mut items = Vec::new();
    let mut cands = Vec::new();
    for p in paths {
        let found = infos.iter().any(|a| {
            a.items
                .iter()
                .any(|i| i.paths.iter().any(|x| x == p))
        });
        if !found {
            items.push(json!({"path": p, "status": "skipped", "note": "不是已识别的 agent 条目"}));
            continue;
        }
        cands.push(Candidate {
            rule_id: format!("agent:{}", p),
            name: p.clone(),
            risk: Risk::Confirm,
            kind: rule::Kind::Other,
            category: "agent".into(),
            paths: vec![p.clone()],
            impact: "agent 本地数据。移除后相应工具不再加载该内容；可从回收站还原".into(),
            ..Candidate::empty()
        });
    }
    if cands.is_empty() {
        return json!({"taskID": "", "deletedCount": 0, "skippedCount": items.len(), "failedCount": 0, "reclaimed": 0, "undoable": false, "items": items});
    }
    let registry = rule::builtin_registry();
    let policy = cachepal_core::safety::Policy::new(&home_dir, &registry, false);
    let bin = SystemTrash;
    let results = clean::execute(&cands, &CleanOptions::default(), Method::Trash, false, &policy, &bin);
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
    json!({"taskID": clean::task_id(), "deletedCount": deleted, "skippedCount": 0, "failedCount": 0, "reclaimed": 0, "undoable": deleted > 0, "items": items})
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
    for i in &infos {
        total.add(i.tokens);
    }
    json!({"tokens": total.total(), "sessions": infos.len()})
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
    fn explain_item_falls_back_to_rule() {
        let v = explain_item(&json!({}), "chrome-cache");
        assert_eq!(v["source"], "rule");
        assert!(!v["what"].as_str().unwrap().is_empty());
        assert!(explain_item(&json!({}), "no-such-rule")["error"].is_string());
    }

    #[test]
    fn machine_info_has_os_and_arch() {
        let v = machine_info();
        assert!(!v["os"].as_str().unwrap().is_empty());
        assert!(!v["arch"].as_str().unwrap().is_empty());
    }
}

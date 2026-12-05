//! 服务分派层：前端所有 Wails 风格调用统一从这里进入。
//! 已实现的调用返回 Value，未移植的调用返回 NotImplemented，
//! 前端据此决定使用真实结果还是只读 fixture。

pub mod aianalysis;
pub mod disk;
pub mod engine;
pub mod feature_services;
pub mod fileanalysis;
pub mod platform_services;
pub mod settings;
pub mod sysmaint;
pub mod uninstall_services;

use cachepal_ai::AiProvider;
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ServiceEnvelope {
    Value { value: Value },
    NotImplemented,
}

impl ServiceEnvelope {
    pub fn value(value: Value) -> Self {
        Self::Value { value }
    }
}

/// 隔离区 / 隐私 / 规则商店 / 应用更新的进程内服务实例。
static PLATFORM: std::sync::OnceLock<PlatformServices> = std::sync::OnceLock::new();

/// 平台服务的聚合容器。
pub struct PlatformServices {
    pub quarantine: platform_services::QuarantineService,
    pub privacy: platform_services::PrivacyService,
    pub rule_store: platform_services::RuleStoreService,
    pub update: platform_services::UpdateService,
}

fn platform() -> &'static PlatformServices {
    PLATFORM.get_or_init(|| PlatformServices {
        quarantine: platform_services::QuarantineService::new(),
        privacy: platform_services::PrivacyService::new(),
        rule_store: platform_services::RuleStoreService::new(),
        update: platform_services::UpdateService::new(),
    })
}

/// 按调用名分派。阶段 B 方法先走真实引擎；其余仍返回 NotImplemented。
pub fn dispatch(call: &str, args: Vec<Value>) -> ServiceEnvelope {
    // 取消必须在任何长任务持有服务锁之前生效，否则按钮只能等扫描自然结束。
    if call == "TaskService.CancelScan" {
        return ServiceEnvelope::value(serde_json::json!(engine::request_scan_cancel()));
    }
    // 业务扫描取消同样在拿任何服务锁之前置位；否则扫描持锁时按钮只能排队。
    let business_cancel = match call {
        "RegistryService.CancelScan" => Some("registry"),
        "ContextMenuService.CancelScan" => Some("contextMenu"),
        "SystemOptimizationService.CancelScan" => Some("optimization"),
        "PrivacyService.CancelScan" => Some("privacy"),
        "SlimService.CancelWinSxSAnalyze" => Some("winsxs"),
        _ => None,
    };
    if let Some(key) = business_cancel {
        let token_cancelled = sysmaint::request_cancel(key);
        let slim_cancelled =
            key == "winsxs" && cachepal_core::sysmaint_slim::cancel_winsxs_analyze();
        return ServiceEnvelope::value(json!(token_cancelled || slim_cancelled));
    }
    // 扫描开始时换发令牌：旧扫描的取消请求不会误伤新扫描。
    match call {
        "RegistryService.Scan" => {
            sysmaint::begin_scan("registry");
        }
        "ContextMenuService.Scan" => {
            sysmaint::begin_scan("contextMenu");
        }
        "SystemOptimizationService.Scan" => {
            sysmaint::begin_scan("optimization");
        }
        "PrivacyService.Scan" => {
            sysmaint::begin_scan("privacy");
        }
        _ => {}
    }
    if let Some(value) = dispatch_platform(call, args.clone()) {
        return ServiceEnvelope::value(value);
    }
    if let Some(value) = dispatch_features(call, args.clone()) {
        return ServiceEnvelope::value(value);
    }
    if let Some(value) = dispatch_uninstall(call, args.clone()) {
        return ServiceEnvelope::value(value);
    }
    if (call.starts_with("LargeFilesService.")
        || call.starts_with("DuplicatesService.")
        || call.starts_with("InstallerService.")
        || call.starts_with("CustomCleanupService."))
        && let Some(value) = fileanalysis::dispatch(call, args.clone())
    {
        return ServiceEnvelope::value(value);
    }
    if call.starts_with("DiskAnalysisService.")
        && let Some(value) = disk::dispatch(call, args.clone())
    {
        return ServiceEnvelope::value(value);
    }
    // ── 无锁快速路径 ──────────────────────────────────────────────────
    // 扫描进度与最近一次扫描摘要存放在独立的 RwLock 快照里（见 engine::ScanSnapshot）。
    // 这两个调用必须在拿 Engine 锁之前返回，否则扫描持锁期间前端进度条会
    // 停住、LastScan 会一直转圈直到扫描结束。
    match call {
        "TaskService.ScanProgress" => {
            let (active, done, total) = engine::scan_progress_snapshot();
            return ServiceEnvelope::value(json!({"active": active, "done": done, "total": total}));
        }
        "TaskService.LastScan" => {
            return ServiceEnvelope::value(
                engine::last_scan_summary()
                    .map(|summary| (*summary).clone())
                    .unwrap_or(Value::Null),
            );
        }
        _ => {}
    }
    // 锁毒化时取回内部状态继续分派：一次 panic 不应让后续所有调用
    // 静默降级成 NotImplemented（前端会误判为「功能未实现」而非「出错了」）。
    let mut guard = engine::engine()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(value) = guard.dispatch(call, args.clone()) {
        return ServiceEnvelope::value(value);
    }
    drop(guard);
    match call {
        "AuditService.Matrix" => ServiceEnvelope::value(feature_services::audit_matrix()),
        "AuditService.List" => ServiceEnvelope::value(feature_services::audit_list()),
        "AuditService.Clear" => ServiceEnvelope::value(feature_services::audit_clear()),
        "ProjectsService.Environments" => {
            ServiceEnvelope::value(feature_services::environment_report(
                &args
                    .first()
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect::<Vec<String>>()
                    })
                    .unwrap_or_default(),
            ))
        }
        "BehaviorMonitorService.Snapshot" => {
            ServiceEnvelope::value(feature_services::behavior_monitor_snapshot())
        }
        "SnapshotService.Export" => ServiceEnvelope::value(feature_services::snapshot_export(
            args.first().and_then(Value::as_str).unwrap_or(""),
        )),
        "SnapshotService.Import" => ServiceEnvelope::value(feature_services::snapshot_import(
            args.first().and_then(Value::as_str).unwrap_or(""),
        )),
        "app.metadata" => ServiceEnvelope::value(json!({
            "name": "CachePal",
            "edition": "rust",
            "version": env!("CARGO_PKG_VERSION"),
        })),
        "ai.providers" => {
            ServiceEnvelope::value(json!([AiProvider::Ollama, AiProvider::OpenAiCompatible,]))
        }
        "core.ping" => ServiceEnvelope::value(json!({
            "ok": true,
            "echo": args.first().cloned().unwrap_or(Value::Null),
        })),
        _ => ServiceEnvelope::NotImplemented,
    }
}

/// 应用卸载、清理工作台、系统优化执行与技能目录管理的分派。
fn dispatch_uninstall(call: &str, args: Vec<Value>) -> Option<Value> {
    let st = settings::SettingsService::new();
    let current = st.load();
    let enabled = current
        .get("sysmaintUninstall")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let str_list = |idx: usize| -> Vec<String> {
        args.get(idx)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.to_string())
                    .collect()
            })
            .unwrap_or_default()
    };
    match call {
        "UninstallService.List" => Some(uninstall_services::uninstall_service().list(enabled)),
        "UninstallService.CachedList" => {
            Some(uninstall_services::uninstall_service().cached_list(enabled))
        }
        "UninstallService.StartScan" => {
            Some(uninstall_services::uninstall_service().start_scan(enabled))
        }
        "UninstallService.CancelScan" => {
            Some(json!(uninstall_services::uninstall_service().cancel_scan()))
        }
        "UninstallService.Size" => {
            let path = args.first().and_then(Value::as_str).unwrap_or("");
            Some(uninstall_services::uninstall_service().size(enabled, path))
        }
        "UninstallService.Uninstall" => {
            let path = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(uninstall_services::uninstall_service().uninstall(enabled, &path, &str_list(1)))
        }
        "UninstallService.CleanResidues" => {
            Some(uninstall_services::uninstall_service().clean_residues(enabled, &str_list(0)))
        }
        "UninstallService.ExecuteOfficialUninstall" => {
            let path = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let confirm = args.get(1).and_then(Value::as_bool).unwrap_or(false);
            Some(
                uninstall_services::uninstall_service()
                    .execute_official_uninstall(enabled, &path, confirm),
            )
        }
        "UninstallService.IgnoreOrphan" => {
            let id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(json!(
                uninstall_services::uninstall_service().ignore_orphan(&id)
            ))
        }
        "UninstallService.History" => Some(uninstall_services::uninstall_service().history()),
        "UninstallService.ClearHistory" => {
            Some(uninstall_services::uninstall_service().clear_history())
        }
        "UninstallService.Undo" => {
            let id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(json!(uninstall_services::uninstall_service().undo(&id)))
        }
        "SystemOptimizationService.Prepare" => {
            let changes: Vec<(String, String)> = args
                .get(1)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| {
                            let id = v.get("id")?.as_str()?.to_string();
                            let target = v.get("target")?.as_str()?.to_string();
                            Some((id, target))
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(json!({
                "planId": format!("opt-plan-{}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()),
                "scanId": args.first().and_then(Value::as_str).unwrap_or(""),
                "items": changes.iter().map(|(id, t)| json!({"id": id, "target": t})).collect::<Vec<_>>(),
                "expiresAt": (chrono::Utc::now() + chrono::Duration::minutes(2)).timestamp_millis(),
            }))
        }
        "SystemOptimizationService.Execute" => {
            let changes: Vec<(String, String)> = args
                .get(1)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| {
                            let id = v.get("id")?.as_str()?.to_string();
                            let target = v.get("target")?.as_str()?.to_string();
                            Some((id, target))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let result = uninstall_services::optimization_execute(&changes);
            feature_services::audit_record(
                "system.optimize",
                "optimization-plan",
                "系统优化逐项应用，可通过回滚恢复的项目依赖实现",
                true,
                &result,
            );
            Some(result)
        }
        "SystemOptimizationService.CancelScan" => {
            Some(json!(sysmaint::request_cancel("optimization")))
        }
        "CleanWorkbenchService.Aggregate" => Some(uninstall_services::clean_workbench_aggregate()),
        "CleanWorkbenchService.Undo" => {
            let id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(json!(feature_services::restore_undo(&id)))
        }
        "SkillsService.BrowseSkillRepository" => {
            let repo = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let r = args
                .get(1)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let sub = args
                .get(2)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(uninstall_services::skills_browse_repository(
                &repo, &r, &sub,
            ))
        }
        "SkillsService.SearchSkillCatalog" => {
            let q = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(uninstall_services::skills_search_catalog(&q))
        }
        "SkillsService.InstallCatalogSkill" => {
            let name = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let dirs = str_list(1);
            Some(uninstall_services::skills_install_catalog(&name, &dirs))
        }
        "SkillsService.BindCatalogSkillSource" => {
            let folder = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let name = args
                .get(1)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let repo = args
                .get(2)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let r = args
                .get(3)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(uninstall_services::skills_bind_source(
                &folder, &name, &repo, &r,
            ))
        }
        "SkillsService.ListSkillHistory" => {
            let folder = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(uninstall_services::skills_list_history(&folder))
        }
        "SkillsService.RestoreSkillVersion" => {
            let id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let replace = args.get(1).and_then(Value::as_bool).unwrap_or(false);
            Some(uninstall_services::skills_restore_version(&id, replace))
        }
        "SkillsService.UpgradeSkills" => Some(uninstall_services::skills_upgrade(&str_list(0))),
        "UpdateService.Apply" => Some(platform_services::update_service().install()),
        _ => None,
    }
}

/// 隔离区 / 隐私 / 规则商店 / 更新服务的分派。
fn dispatch_features(call: &str, args: Vec<Value>) -> Option<Value> {
    let st = settings::SettingsService::new();
    let current = st.load();
    let s = |v: &str| v.to_string();
    let str_list = |idx: usize| -> Vec<String> {
        args.get(idx)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(s).collect())
            .unwrap_or_default()
    };
    match call {
        "SettingsService.LoadSettings" => Some(current),
        "SettingsService.DefaultSettings" => Some(settings::default_settings()),
        "SettingsService.SaveSettings" => {
            let v = args.first().cloned().unwrap_or(Value::Null);
            match st.save(v) {
                Ok(()) => Some(json!(true)),
                Err(e) => Some(json!({"error": e})),
            }
        }
        "SettingsService.ExportCleanupSettings" => Some(st.export_cleanup_settings()),
        "SettingsService.ImportCleanupSettingsPreview" => {
            let v = args.first().cloned().unwrap_or(Value::Null);
            Some(st.import_cleanup_settings_preview(&v))
        }
        "SettingsService.ApplyCleanupSettingsImport" => {
            let v = args.first().cloned().unwrap_or(Value::Null);
            match st.apply_cleanup_settings_import(&v) {
                Ok(()) => Some(json!(true)),
                Err(e) => Some(json!({"error": e})),
            }
        }
        "SettingsService.FDAStatus" => {
            let d = cachepal_core::fda::detect();
            Some(json!({
                "status": format!("{:?}", d.status).to_lowercase(),
                "granted": d.granted,
                "detail": d.detail,
            }))
        }
        "SettingsService.OpenPrivacySettings" => {
            match cachepal_core::fda::open_privacy_settings() {
                Ok(()) => Some(json!(true)),
                Err(e) => Some(json!({"error": e})),
            }
        }
        "SettingsService.OpenPath" | "SettingsService.OpenFile" => {
            let path = args.first().and_then(Value::as_str).unwrap_or("");
            let kind = if call.ends_with("OpenFile") {
                cachepal_core::openpath::Kind::OpenFile
            } else {
                cachepal_core::openpath::Kind::OpenDir
            };
            match cachepal_core::openpath::open(path, kind) {
                Ok(()) => Some(json!(true)),
                Err(e) => Some(json!({"error": e})),
            }
        }
        "SkillsService.List" => Some(feature_services::skills_list(&current)),
        "SkillsService.Trash" => Some(feature_services::skills_trash(&current, &str_list(0))),
        "SkillsService.Undo" => {
            let id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(json!(feature_services::skills_undo(&id)))
        }
        "SkillsService.ListSkillInstallTargets" => {
            Some(feature_services::skills_install_targets(&current))
        }
        "SkillsService.ListSkillOrigins" => Some(feature_services::skills_origins(&current)),
        "SkillsService.CheckSkillUpdates" => Some(feature_services::skills_check_updates(&current)),
        "SkillsService.CancelSkillUpdateCheck" => Some(json!(false)),
        "RestoreCenterService.List" => Some(feature_services::restore_list()),
        "RestoreCenterService.Undo" => {
            let id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(feature_services::restore_undo(&id))
        }
        "RestoreCenterService.OpenBackupLocation" => Some(feature_services::restore_open_backup()),
        "PanelService.PanelAction" => {
            let action = args.first().and_then(Value::as_str).unwrap_or("");
            Some(feature_services::panel_action(action))
        }
        "WorkbenchService.ProjectsReport" => {
            Some(feature_services::projects_report(Vec::new(), 50))
        }
        "WorkbenchService.ProjectsReportCustom" => {
            let roots = str_list(0);
            let min_mb = args.get(1).and_then(Value::as_i64).unwrap_or(50);
            Some(feature_services::projects_report(roots, min_mb))
        }
        "WorkbenchService.PurgeProjects" => {
            let roots = str_list(0);
            let min_mb = args.get(1).and_then(Value::as_i64).unwrap_or(50);
            let include_review = args.get(2).and_then(Value::as_bool).unwrap_or(false);
            Some(feature_services::purge_projects(
                roots,
                min_mb,
                include_review,
            ))
        }
        "WorkbenchService.AttributionReport" => {
            Some(feature_services::attribution_report(str_list(0)))
        }
        "WorkbenchService.MCPSetup" => Some(feature_services::mcp_setup_panel()),
        "WorkbenchService.EnableMCPDelete" => {
            let allowlist: Vec<String> = args
                .first()
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let max_bytes_mb = args.get(1).and_then(Value::as_i64).unwrap_or(0);
            let ttl_hours = args.get(2).and_then(Value::as_i64).unwrap_or(24) as i32;
            Some(feature_services::mcp_enable_delete(
                allowlist,
                max_bytes_mb,
                ttl_hours,
            ))
        }
        "WorkbenchService.DisableMCPDelete" => Some(feature_services::mcp_disable_delete()),
        "SystemStatusService.Snapshot" => Some(feature_services::status_snapshot()),
        "SystemStatusService.MachineInfo" => Some(feature_services::machine_info()),
        "AiExplainService.ExplainItem" => {
            let item = args.first().cloned().unwrap_or(Value::Null);
            Some(json!(feature_services::explain_item_stream(&item)))
        }
        "AiExplainService.ExplainSummary" => {
            Some(json!(feature_services::explain_summary(&current)))
        }
        "AiExplainService.AnalyzeSystem" => {
            let req = args.first().cloned().unwrap_or(Value::Null);
            Some(feature_services::analyze_system(&current, &req))
        }
        "AiExplainService.CancelExplain" => {
            let id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(json!(feature_services::cancel_explain(&id)))
        }
        "AiExplainService.TestAIConnection" => {
            Some(json!(feature_services::test_ai_connection(&current)))
        }
        "AppCatalogService.Info" => Some(feature_services::appcatalog_info()),
        "AppCatalogService.Update" => {
            let raw = args.first().and_then(Value::as_str).unwrap_or("");
            let sha = args.get(1).and_then(Value::as_str).unwrap_or("");
            Some(feature_services::appcatalog_update(raw.as_bytes(), sha))
        }
        "AppCatalogService.Reset" => Some(feature_services::appcatalog_reset()),
        "AppUpdatesService.StartScan" => Some(feature_services::appupdates_start_scan()),
        "AppUpdatesService.CancelScan" => Some(json!(feature_services::appupdates_cancel_scan())),
        "AppUpdatesService.CachedUpdates" => Some(feature_services::appupdates_cached()),
        "AppUpdatesService.Supported" => Some(feature_services::appupdates_supported()),
        "AppUpdatesService.Upgrade" => Some(feature_services::appupdates_upgrade()),
        "AIAgentsService.List" => {
            let stage = args.first().and_then(Value::as_str).unwrap_or("details");
            Some(feature_services::ai_agents_list_stage(stage))
        }
        "AIAgentsService.MCPDeclarations" => Some(feature_services::ai_mcp_declarations()),
        "AIAgentsService.Trash" => Some(feature_services::ai_agents_trash(&str_list(0))),
        "AIAgentsService.Undo" => {
            let id = args.first().and_then(Value::as_str).unwrap_or("");
            Some(json!(feature_services::ai_agents_undo(id)))
        }
        "AIUsageService.Assets" => Some(feature_services::ai_usage_assets()),
        "AIUsageService.Usage" => Some(feature_services::ai_usage_usage()),
        "AIAnalysisService.Analyze" => {
            let raw = args.first().cloned().unwrap_or(Value::Null);
            let input: Result<aianalysis::SnapshotInput, _> = serde_json::from_value(raw);
            match input {
                Ok(input) => Some(aianalysis::analyze(&aianalysis::snapshot_from_input(input))),
                Err(error) => {
                    Some(json!({"error": error.to_string(), "status": "invalid_response"}))
                }
            }
        }
        // AnalyzeResult：前端传「域 + 该域已有扫描结果 JSON」，后端按域做字段白名单
        // 与路径脱敏，再生成分析。避免前端手工构造事实导致误传完整路径。
        "AIAnalysisService.AnalyzeResult" => {
            let domain = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let payload = args.get(1).cloned().unwrap_or(Value::Null);
            if domain.is_empty() {
                return Some(json!({"error": "domain is required", "status": "invalid_response"}));
            }
            if !payload.is_object() {
                return Some(
                    json!({"error": "payload must be a scan result object", "status": "invalid_response"}),
                );
            }
            let snapshot = aianalysis::snapshot_from_result(&domain, &payload);
            Some(aianalysis::analyze(&snapshot))
        }
        "AIAnalysisService.Feedback" => {
            let snapshot_id = args.first().and_then(Value::as_str).unwrap_or("");
            let domain = args.get(1).and_then(Value::as_str).unwrap_or("cleanup");
            let useful = args.get(2).and_then(Value::as_bool).unwrap_or(false);
            let index = args.get(3).and_then(Value::as_u64).unwrap_or(0) as usize;
            Some(aianalysis::record_feedback(
                snapshot_id,
                domain,
                useful,
                index,
            ))
        }
        "AIAnalysisService.FeedbackStats" => Some(aianalysis::feedback_stats()),
        "AIAnalysisService.AnalyzeCross" => {
            let raw = args.first().cloned().unwrap_or(Value::Null);
            let input: Result<aianalysis::CrossInput, _> = serde_json::from_value(raw);
            match input {
                Ok(input) => Some(aianalysis::analyze_cross(input)),
                Err(error) => {
                    Some(json!({"error": error.to_string(), "status": "invalid_response"}))
                }
            }
        }
        _ => None,
    }
}

/// 隔离区 / 隐私 / 规则商店 / 更新服务的分派。
fn dispatch_platform(call: &str, args: Vec<Value>) -> Option<Value> {
    let p = platform();
    let s = |v: &str| v.to_string();
    match call {
        "QuarantineService.Preview" => {
            let prefix = args.first().and_then(Value::as_u64).unwrap_or(0) as usize;
            Some(p.quarantine.preview(prefix))
        }
        "QuarantineService.Prepare" => {
            let days = args.first().and_then(Value::as_i64).unwrap_or(30);
            Some(p.quarantine.prepare(days))
        }
        "QuarantineService.Confirm" => {
            let plan_id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let ids = args
                .get(1)
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(s).collect())
                .unwrap_or_default();
            match p.quarantine.confirm(&plan_id, ids) {
                Ok(v) => Some(v),
                Err(e) => Some(json!({"error": e})),
            }
        }
        "QuarantineService.Execute" => {
            let c = args.first().cloned().unwrap_or(Value::Null);
            Some(p.quarantine.execute(&c))
        }
        "QuarantineService.List" => Some(p.quarantine.list()),
        "QuarantineService.Restore" => {
            let id = args.first().and_then(Value::as_str).unwrap_or("");
            Some(p.quarantine.restore(id))
        }
        "QuarantineService.Purge" => {
            let id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let mode = args
                .get(1)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let permanent = args.get(2).and_then(Value::as_bool).unwrap_or(false);
            let force = args.get(3).and_then(Value::as_bool).unwrap_or(false);
            Some(p.quarantine.purge(&id, &mode, permanent, force))
        }
        "PrivacyService.Scan" => Some(p.privacy.scan()),
        "PrivacyService.Prepare" => {
            let scan_id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let only = args
                .get(1)
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(s).collect())
                .unwrap_or_default();
            Some(p.privacy.prepare(&scan_id, only))
        }
        "PrivacyService.Confirm" => {
            let plan_id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let ids = args
                .get(1)
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(s).collect())
                .unwrap_or_default();
            let second = args.get(2).and_then(Value::as_bool).unwrap_or(false);
            match p.privacy.confirm(&plan_id, ids, second) {
                Ok(v) => Some(v),
                Err(e) => Some(json!({"error": e})),
            }
        }
        "PrivacyService.Execute" => {
            let c = args.first().cloned().unwrap_or(Value::Null);
            let result = p.privacy.execute(&c);
            feature_services::audit_record(
                "privacy.clean",
                "privacy-plan",
                "隐私数据移入隔离区，可撤销",
                true,
                &result,
            );
            Some(result)
        }
        "PrivacyService.Undo" => {
            let id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(p.privacy.undo(&id))
        }
        "PrivacyService.CancelScan" => Some(json!(sysmaint::request_cancel("privacy"))),
        "RuleStoreService.StoreStatus" => Some(p.rule_store.store_status()),
        "RuleStoreService.ListInstalledRulePacks" => Some(p.rule_store.list_installed()),
        "RuleStoreService.PreviewRulePack" => {
            let path = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(
                p.rule_store
                    .preview(std::path::Path::new(&path).as_os_str().as_encoded_bytes()),
            )
        }
        "RuleStoreService.InstallLocalRulePack" => {
            let path = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(p.rule_store.install_local(&path))
        }
        "RuleStoreService.SetRulePackEnabled" => {
            let id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let enabled = args.get(1).and_then(Value::as_bool).unwrap_or(false);
            Some(p.rule_store.set_enabled(&id, enabled))
        }
        "RuleStoreService.UninstallRulePack" => {
            let id = args
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(p.rule_store.uninstall(&id))
        }
        "UpdateService.Status" => Some(p.update.status()),
        "UpdateService.Check" => Some(p.update.check()),
        "UpdateService.Download" => Some(p.update.download()),
        "UpdateService.Install" => Some(p.update.install()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_calls_are_explicitly_unimplemented() {
        let result = dispatch("Unknown.Service", vec![]);
        let json = serde_json::to_value(result).unwrap();
        assert_eq!(json["kind"], "notImplemented");
    }

    #[test]
    fn implemented_call_returns_value() {
        let result = dispatch("core.ping", vec![json!("hi")]);
        let json = serde_json::to_value(result).unwrap();
        assert_eq!(json["kind"], "value");
        assert_eq!(json["value"]["echo"], "hi");
    }

    #[test]
    fn cancel_scan_does_not_wait_for_the_engine_lock() {
        // 故意持有 Engine 锁：扫描中取消必须仍能在锁外立即返回。
        let _guard = engine::engine()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let result = dispatch("TaskService.CancelScan", vec![]);
        let json = serde_json::to_value(result).unwrap();
        assert_eq!(json["kind"], "value");
        assert_eq!(json["value"], true);
    }

    #[test]
    fn read_only_scan_queries_do_not_wait_for_the_engine_lock() {
        // 故意持有 Engine 锁，模拟扫描进行中。
        // ScanProgress / LastScan 读的是独立 RwLock 快照，必须立即返回。
        // 若哪天有人把这两个调用挪回 Engine 分派内部，这个测试会死锁而不是静默变慢。
        let _guard = engine::engine()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let progress = serde_json::to_value(dispatch("TaskService.ScanProgress", vec![])).unwrap();
        assert_eq!(progress["kind"], "value");
        assert!(progress["value"]["active"].is_boolean());

        let last = serde_json::to_value(dispatch("TaskService.LastScan", vec![])).unwrap();
        assert_eq!(last["kind"], "value");
    }

    #[test]
    fn business_scan_cancel_marks_scan_as_cancelled() {
        let cases = [
            ("registry", "RegistryService.CancelScan"),
            ("contextMenu", "ContextMenuService.CancelScan"),
            ("optimization", "SystemOptimizationService.CancelScan"),
            ("privacy", "PrivacyService.CancelScan"),
        ];
        let flags = sysmaint::SysmaintFlags::default();
        for (key, cancel_call) in cases {
            sysmaint::begin_scan(key);
            let cancel = serde_json::to_value(dispatch(cancel_call, vec![])).unwrap();
            assert_eq!(cancel["value"], true, "cancel failed: {cancel_call}");
            let scan = match key {
                "registry" => sysmaint::registry_scan(&flags),
                "contextMenu" => sysmaint::context_menu_scan(&flags),
                "optimization" => sysmaint::optimization_scan(&flags),
                "privacy" => platform_services::PrivacyService::new().scan(),
                _ => unreachable!(),
            };
            assert_eq!(
                scan["cancelled"], true,
                "scan should report cancelled: {key}"
            );
        }
    }
}

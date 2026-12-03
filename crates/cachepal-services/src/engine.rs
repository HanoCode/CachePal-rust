//! 阶段 B 服务引擎：扫描/清理/撤销/历史的进程内状态与 DTO 适配。
//! 与 Go TaskService 对齐：服务层只组合 core，不重新推导风险语义。

use cachepal_core::clean::{self, CleanOptions, Ledger, Method};
use cachepal_core::rule::{self, Registry, Risk};
use cachepal_core::safety::Policy;
use cachepal_core::scan::{self, CancelToken, Plan, Progress, ProgressFn};
use cachepal_core::trash::{self, Trash};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// 事件：由 Tauri 层注入 emit 回调，把 core 进度转成 typed 事件。
pub type EmitFn = Arc<dyn Fn(&str, Value) + Send + Sync>;

#[derive(Debug, Clone, Default)]
struct Settings {
    keep_recent_days: i64,
    agent_deep_clean: bool,
    default_method: String,
    perf_gate: bool,
    min_free_gb_scan: f64,
    min_free_gb_clean: f64,
    max_load: f64,
    app_residue_enabled: bool,
    sysmaint_uninstall_enabled: bool,
    /// 系统维护各模块的开关快照（fail-closed 闸门）。
    sysmaint: crate::sysmaint::SysmaintFlags,
}

/// 进程内服务状态。
pub struct Engine {
    pub registry: Registry,
    settings: Settings,
    last_plan: Option<Plan>,
    last_summary: Option<Value>,
    history: Vec<Value>,
    scan_history: Vec<Value>,
    ledger: Ledger,
    cancel: CancelToken,
    bins: Arc<dyn Trash + Send + Sync>,
    emit: Option<EmitFn>,
    app_version: String,
    disk_enabled: bool,
    /// 扫描进度快照：托盘与状态栏按它显示「扫描中」。
    scan_progress: (bool, i64, i64),
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("rules", &self.registry.rules.len())
            .field("history", &self.history.len())
            .finish()
    }
}

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"))
}

impl Engine {
    pub fn new() -> Self {
        Self {
            registry: rule::builtin_registry(),
            settings: Settings::default(),
            last_plan: None,
            last_summary: None,
            history: Vec::new(),
            scan_history: Vec::new(),
            ledger: Ledger::load(&ledger_path()),
            cancel: CancelToken::default(),
            bins: Arc::new(trash::SystemTrash),
            emit: None,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            disk_enabled: true,
            scan_progress: (false, 0, 0),
        }
    }

    pub fn set_emit(&mut self, emit: EmitFn) {
        self.emit = Some(emit);
    }

    /// 设置保存后同步扫描相关参数，使下次 Scan 立即生效（对齐 Go TaskService）。
    pub fn apply_settings(&mut self, value: &Value) {
        let get_bool =
            |key: &str| -> bool { value.get(key).and_then(Value::as_bool).unwrap_or(false) };
        self.settings.keep_recent_days = value
            .get("keepRecentDays")
            .and_then(Value::as_i64)
            .unwrap_or(30);
        self.disk_enabled = value
            .get("sysmaintDisk")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        self.settings.agent_deep_clean = get_bool("agentDeepClean");
        self.settings.default_method = value
            .get("defaultMethod")
            .and_then(Value::as_str)
            .unwrap_or("trash")
            .to_string();
        self.settings.perf_gate = value
            .get("perfGate")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        self.settings.min_free_gb_scan = value
            .get("minFreeGBScan")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        self.settings.min_free_gb_clean = value
            .get("minFreeGBClean")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        self.settings.max_load = value.get("maxLoad").and_then(Value::as_f64).unwrap_or(0.0);
        self.settings.app_residue_enabled = value
            .get("appResidueEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        self.settings.sysmaint_uninstall_enabled = value
            .get("sysmaintUninstall")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        self.settings.sysmaint = crate::sysmaint::SysmaintFlags::from_settings(value);
    }

    pub fn disk_enabled(&self) -> bool {
        self.disk_enabled
    }

    fn policy(&self) -> Policy {
        Policy::new(&home(), &self.registry, false)
    }

    /// 把 Plan 转成前端 SummaryDTO。
    fn summary_from_plan(&self, plan: &Plan, disk: Value) -> Value {
        // 按 vendor/category 分组为前端 SourceDTO。
        let mut grouped: std::collections::BTreeMap<String, Vec<Value>> =
            std::collections::BTreeMap::new();
        for c in &plan.candidates {
            let sid = if c.vendor.is_empty() {
                c.category.clone()
            } else {
                c.vendor.clone()
            };
            grouped.entry(sid).or_default().push(json!({
                "id": c.rule_id,
                "name": c.name,
                "risk": risk_str(c.risk),
                "kind": kind_str(c.kind),
                "regenerability": match c.risk {
                    Risk::Safe => "regenerable",
                    Risk::Sensitive | Risk::Regret => "redownload",
                    _ => "destructive",
                },
                "selectable": c.selectable,
                "defaultChecked": c.selected,
                "sizeBytes": c.size_bytes,
                "itemCount": c.item_count,
                "lastUsedDaysAgo": c.min_age_days,
                "impact": c.impact,
                "impactWarning": c.impact_warning,
                "paths": c.paths,
                "pathSizes": c.path_sizes,
                "needsReview": c.needs_review,
                "rebuildCost": if c.regenerable { "low" } else { "high" },
                "guide": c.guide,
            }));
        }
        let sources_out: Vec<Value> = grouped
            .into_iter()
            .map(|(sid, items)| {
                let sample = plan
                    .candidates
                    .iter()
                    .find(|c| {
                        let s = if c.vendor.is_empty() { c.category.clone() } else { c.vendor.clone() };
                        s == sid
                    })
                    .unwrap();
                json!({
                    "id": sid,
                    "name": if sample.vendor.is_empty() { titlecase(&sample.category) } else { titlecase(&sample.vendor) },
                    "icon": icon_for(&sample.category),
                    "category": sample.category,
                    "vendor": sample.vendor,
                    "worstRegenerability": worst_regen(&items),
                    "items": items,
                })
            })
            .collect();

        let reclaimable: i64 = plan
            .candidates
            .iter()
            .filter(|c| c.selectable)
            .map(|c| c.size_bytes)
            .sum();
        let coverage = json!({
            "skippedCount": plan.skipped_counts.values().sum::<i64>(),
            "permissionDenied": plan.skipped_counts.get("permissionDenied").copied().unwrap_or(0),
            "readErrors": plan.skipped_counts.get("readErrors").copied().unwrap_or(0),
            "excluded": plan.skipped_counts.get("excluded").copied().unwrap_or(0),
            "truncated": plan.skipped.len() >= 200,
            "items": plan.skipped,
        });
        json!({
            "disk": disk,
            "sources": sources_out,
            "reclaimableBytes": reclaimable,
            "scannedAt": now(),
            "coverage": coverage,
        })
    }

    fn do_scan(&mut self, _args: Vec<Value>) -> Value {
        if let Some(result) = self.check_gate(cachepal_core::gate::Stage::Scan) {
            return result;
        }
        // 取消上一次扫描（若还在跑则让其自然退出）。
        self.cancel.cancel();
        self.cancel = CancelToken::default();
        let cancel = self.cancel.clone();
        let emit = self.emit.clone();
        self.scan_progress = (true, 0, 0);
        let progress: Option<Box<ProgressFn>> = emit.map(|e| -> Box<ProgressFn> {
            Box::new(move |p: Progress| {
                e(
                    "task:scan:progress",
                    json!({
                        "current": p.current,
                        "done": p.done,
                        "total": p.total,
                        "filesChecked": p.files_checked,
                        "bytesScanned": p.bytes_scanned,
                    }),
                );
            })
        });
        let progress_sink = Arc::new(Mutex::new((true, 0i64, 0i64)));

        let options = scan::ScanOptions {
            keep_recent_days: self.settings.keep_recent_days,
            agent_deep_clean: self.settings.agent_deep_clean,
            custom_rules: None,
            min_mb: 0,
            scope: Vec::new(),
        };
        let policy = self.policy();
        let sink = progress_sink.clone();
        let progress: Option<Box<ProgressFn>> = match progress {
            Some(p) => Some(Box::new(move |pr: Progress| {
                if let Ok(mut s) = sink.lock() {
                    s.1 = pr.done;
                    s.2 = pr.total;
                }
                p(pr);
            })),
            None => {
                let sink = progress_sink.clone();
                Some(Box::new(move |pr: Progress| {
                    if let Ok(mut s) = sink.lock() {
                        s.1 = pr.done;
                        s.2 = pr.total;
                    }
                }))
            }
        };
        let (plan, cancelled) = scan::scan(
            &home(),
            &self.registry,
            &policy,
            &options,
            &cancel,
            progress.as_deref(),
        );
        self.scan_progress = match progress_sink.lock() {
            Ok(s) => (false, s.1, s.2),
            Err(_) => (false, 0, 0),
        };
        if cancelled {
            return json!({ "cancelled": true });
        }
        let disk = self.disk_dto(plan.total_bytes);
        let summary = self.summary_from_plan(&plan, disk);
        self.last_plan = Some(plan);
        self.last_summary = Some(summary.clone());
        self.scan_history.push(json!({
            "startedAt": now(),
            "durationMs": 0,
            "sourceCount": summary["sources"].as_array().map(|a| a.len()).unwrap_or(0),
            "itemCount": summary["sources"].as_array().map(|a| a.iter().map(|s| s["items"].as_array().map(|i| i.len()).unwrap_or(0)).sum::<usize>()).unwrap_or(0),
            "reclaimableBytes": summary["reclaimableBytes"],
        }));
        summary
    }

    fn disk_dto(&self, reclaimable: i64) -> Value {
        let volumes = volumes();
        let (label, _, total, free) = volumes
            .first()
            .cloned()
            .unwrap_or_else(|| ("Macintosh HD".into(), "/".into(), 0, 0));
        json!({
            "label": label,
            "totalBytes": total,
            "freeBytes": free,
            "reclaimableBytes": reclaimable,
        })
    }

    fn do_clean(&mut self, args: Vec<Value>) -> Value {
        if let Some(result) = self.check_gate(cachepal_core::gate::Stage::Clean) {
            return result;
        }
        let ids: Option<Vec<String>> = args.first().and_then(|v| {
            if v.is_null() {
                None
            } else {
                serde_json::from_value(v.clone()).ok()
            }
        });
        let opts = parse_clean_options(args.get(1));
        let plan = match &self.last_plan {
            Some(p) => p.clone(),
            None => {
                return json!({
                    "taskId": clean::task_id(),
                    "reclaimed": 0,
                    "deletedCount": 0,
                    "skippedCount": 0,
                    "failedCount": 0,
                    "results": [],
                    "method": "trash",
                    "undoable": false,
                });
            }
        };
        let selected: Vec<_> = plan
            .candidates
            .into_iter()
            .filter(|c| {
                ids.as_ref()
                    .map(|set| set.contains(&c.rule_id))
                    .unwrap_or(c.selected)
            })
            .collect();
        let method = if self
            .settings
            .default_method
            .eq_ignore_ascii_case("permanent")
        {
            Method::Permanent
        } else {
            Method::Trash
        };
        if let Some(emit) = &self.emit {
            emit(
                "task:clean:start",
                json!({
                    "current": "开始清理…",
                    "done": 0,
                    "total": selected.len() as i64,
                }),
            );
        }
        let outcomes = clean::execute(
            &selected,
            &opts,
            method,
            false,
            &self.policy(),
            self.bins.as_ref(),
        );
        if let Some(emit) = &self.emit {
            for (i, r) in outcomes.iter().enumerate() {
                emit(
                    "task:clean:item",
                    json!({
                        "current": r.rule_id,
                        "done": (i + 1) as i64,
                        "total": outcomes.len() as i64,
                    }),
                );
            }
        }
        let task_id = clean::task_id();
        let reclaimed: i64 = outcomes.iter().map(|r| r.freed_bytes).sum();
        let deleted = outcomes.iter().filter(|r| r.skipped.is_empty()).count() as i64;
        let skipped = outcomes.iter().filter(|r| !r.skipped.is_empty()).count() as i64;
        let undoable = method == Method::Trash && outcomes.iter().any(|r| !r.moved.is_empty());
        self.ledger.record(&task_id, method, outcomes.clone());
        if let Err(e) = self.ledger.save(&ledger_path()) {
            log::warn!("ledger_save_failed error={e}");
        }
        let results: Vec<Value> = outcomes
            .iter()
            .map(|r| {
                json!({
                    "ruleId": r.rule_id,
                    "status": if r.skipped.is_empty() { "deleted" } else { "failed" },
                    "note": r.skipped.first().map(|s| s.reason.clone()).unwrap_or_default(),
                })
            })
            .collect();
        let result = json!({
            "taskId": task_id,
            "reclaimed": reclaimed,
            "deletedCount": deleted,
            "skippedCount": skipped,
            "failedCount": skipped,
            "results": results,
            "method": if method == Method::Trash { "trash" } else { "permanent" },
            "undoable": undoable,
        });
        self.history.push(json!({
            "id": task_id,
            "startedAt": now(),
            "reclaimedBytes": reclaimed,
            "deletedCount": deleted,
            "skippedCount": skipped,
            "failedCount": skipped,
            "method": if method == Method::Trash { "trash" } else { "permanent" },
            "results": results,
            "undoable": undoable,
            "source": "clean",
        }));
        // 清理后计划失效，下次 Scan 重新测量。
        self.last_plan = None;
        result
    }

    fn check_gate(&self, stage: cachepal_core::gate::Stage) -> Option<Value> {
        let config = cachepal_core::gate::Config {
            enabled: self.settings.perf_gate,
            min_free_gb_scan: self.settings.min_free_gb_scan,
            min_free_gb_clean: self.settings.min_free_gb_clean,
            max_load: self.settings.max_load,
            min_mem_gb: 0.0,
        };
        let (_, _, _, free) = volumes().first().cloned().unwrap_or_default();
        let sample = cachepal_core::gate::Snapshot {
            free_bytes: Some(free.max(0) as u64),
            ..Default::default()
        };
        let result = cachepal_core::gate::check(stage, &config, sample);
        if result.decision == cachepal_core::gate::Decision::Block {
            Some(json!({ "blocked": true, "gate": result }))
        } else {
            None
        }
    }

    /// 主入口：阶段 B 所有方法在这里分派。
    pub fn dispatch(&mut self, call: &str, args: Vec<Value>) -> Option<Value> {
        match call {
            "TaskService.Scan" | "TaskService.ScanCustom" | "TaskService.ScanFromProtocol" => {
                Some(self.do_scan(args))
            }
            "TaskService.LastScan" => Some(
                self.last_summary
                    .clone()
                    .unwrap_or_else(|| self.do_scan(vec![])),
            ),
            "TaskService.ScanProgress" => {
                let (active, done, total) = self.scan_progress;
                Some(json!({"active": active, "done": done, "total": total}))
            }
            "TaskService.CancelScan" => {
                self.cancel.cancel();
                Some(json!(true))
            }
            "TaskService.Clean" | "TaskService.CleanWith" | "CleanWorkbenchService.Clean" => {
                Some(self.do_clean(args))
            }
            "TaskService.Undo" => {
                let id = args
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let entry = self.ledger.remove(&id);
                let ok = match &entry {
                    Some(e) => clean::undo(&e.results, self.bins.as_ref()).is_empty(),
                    None => false,
                };
                if ok {
                    let _ = self.ledger.save(&ledger_path());
                    self.history.retain(|h| h["id"] != id);
                }
                Some(json!(ok))
            }
            "TaskService.Disk" => {
                let reclaimable = self
                    .last_plan
                    .as_ref()
                    .map(|p| {
                        p.candidates
                            .iter()
                            .filter(|c| c.selectable)
                            .map(|c| c.size_bytes)
                            .sum()
                    })
                    .unwrap_or(0);
                Some(self.disk_dto(reclaimable))
            }
            "StartupService.List" => Some(crate::sysmaint::startup_list(&self.settings.sysmaint)),
            "StartupService.Toggle" => {
                let label = args.first().and_then(Value::as_str).unwrap_or("").to_string();
                let enable = args.get(1).and_then(Value::as_bool).unwrap_or(false);
                Some(crate::sysmaint::startup_toggle(&self.settings.sysmaint, &label, enable))
            }
            "StartupService.ExplainItem" => {
                let label = args.first().and_then(Value::as_str).unwrap_or("").to_string();
                Some(crate::sysmaint::startup_explain_item(&self.settings.sysmaint, &label))
            }
            "StartupService.ExplainOverview" => {
                Some(crate::sysmaint::startup_explain_overview(&self.settings.sysmaint))
            }
            "ProcessService.List" => {
                let page = args.first().and_then(Value::as_i64).unwrap_or(1);
                let page_size = args.get(1).and_then(Value::as_i64).unwrap_or(25);
                let query = args.get(2).and_then(Value::as_str).unwrap_or("");
                Some(crate::sysmaint::process_list(
                    &self.settings.sysmaint,
                    page,
                    page_size,
                    query,
                ))
            }
            "ProcessService.Kill" => {
                let pid = args.first().and_then(Value::as_i64).unwrap_or(0);
                let force = args.get(1).and_then(Value::as_bool).unwrap_or(false);
                Some(crate::sysmaint::process_kill(&self.settings.sysmaint, pid, force))
            }
            "UninstallService.List" => Some(crate::sysmaint::uninstall_list(&self.settings.sysmaint)),
            "SystemOptimizationService.Scan" => {
                Some(crate::sysmaint::optimization_scan(&self.settings.sysmaint))
            }
            "SystemOptimizationService.Preset" => {
                let mode = args.first().and_then(Value::as_str).unwrap_or("unchanged");
                Some(crate::sysmaint::optimization_preset(&self.settings.sysmaint, mode))
            }
            "SlimService.List" => Some(crate::sysmaint::slim_list(&self.settings.sysmaint)),
            "SlimService.AnalyzeWinSxS" => Some(crate::sysmaint::slim_analyze_winsxs()),
            "SlimService.CancelWinSxSAnalyze" => Some(json!(false)),
            "RegistryService.Scan" => Some(crate::sysmaint::registry_scan(&self.settings.sysmaint)),
            "RegistryService.Delete" => {
                let backup_dir = args.first().and_then(Value::as_str).unwrap_or("");
                Some(crate::sysmaint::registry_delete(&self.settings.sysmaint, backup_dir))
            }
            "RegistryService.CancelScan" => Some(json!(false)),
            "ContextMenuService.Scan" => {
                Some(crate::sysmaint::context_menu_scan(&self.settings.sysmaint))
            }
            "ContextMenuService.Delete" => {
                let reqs = args
                    .first()
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| {
                                serde_json::from_value::<cachepal_core::contextmenu::DeleteRequest>(
                                    v.clone(),
                                )
                                .ok()
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                Some(crate::sysmaint::context_menu_delete(&self.settings.sysmaint, &reqs))
            }
            "ContextMenuService.OpenBackupDir" => Some(crate::sysmaint::context_menu_open_backup_dir()),
            "ContextMenuService.CancelScan" => Some(json!(false)),
            "RefreshService.Actions" => Some(crate::sysmaint::refresh_actions(&self.settings.sysmaint)),
            "RefreshService.Run" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Some(crate::sysmaint::refresh_run(&self.settings.sysmaint, id))
            }
            "RefreshService.DiskHealth" => {
                Some(crate::sysmaint::refresh_disk_health(&self.settings.sysmaint))
            }
            "TaskService.ListRules" => Some(self.list_rules()),
            "TaskService.ListChildren" => Some(self.list_children(&args)),
            "TaskService.RuleStats" => Some(self.rule_stats()),
            "TaskService.GetHistory" => Some(json!(self.history)),
            "TaskService.GetScanHistory" => Some(json!(self.scan_history)),
            "TaskService.Agents" => Some(self.agents()),
            "TaskService.Overview" => Some(self.overview()),
            "TaskService.ArchivePreview"
            | "TaskService.ArchiveSessions"
            | "TaskService.FileArchive"
            | "TaskService.FileArchivePreview"
            | "TaskService.ClearSpaceHistory" => Some(json!(null)),
            "TaskService.PendingCleans"
            | "TaskService.SessionSyncPull"
            | "TaskService.RecoverPending" => Some(json!([])),
            "TaskService.SessionSyncStatus" => {
                Some(json!({ "enabled": false, "lastSyncAt": null }))
            }
            "TaskService.GetSessionSyncConfig" => Some(json!({ "enabled": false, "endpoint": "" })),
            "TaskService.SaveSessionSyncConfig" | "TaskService.SessionSyncPush" => {
                Some(json!(true))
            }
            "TaskService.ProcessDiagnostics" => Some(json!({ "zombies": [], "ports": [] })),
            "TaskService.TerminatePortProcess"
            | "TaskService.RunElevatedGuide"
            | "TaskService.ResidueReinstallGuard" => {
                let enabled = self.settings.app_residue_enabled;
                if !enabled {
                    return Some(json!(false));
                }
                let paths = args
                    .first()
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>())
                    .unwrap_or_default();
                let residues = cachepal_core::extras::app_residues(&home().to_string_lossy());
                Some(json!(cachepal_core::extras::reinstall_guard(&paths, &residues)))
            }
            "TaskService.ListResidues" => {
                let enabled = self.settings.app_residue_enabled;
                if !enabled {
                    return Some(json!([]));
                }
                let items = cachepal_core::extras::app_residues(&home().to_string_lossy());
                Some(json!(items
                    .iter()
                    .map(|r| json!({
                        "path": r.path, "bundle": r.bundle, "bundleId": r.bundle_id,
                        "risk": r.risk, "selectable": false
                    }))
                    .collect::<Vec<_>>()))
            }
            "TaskService.CreateCustomRule" | "TaskService.SaveBuiltinRuleEdit" => Some(json!(true)),
            "TaskService.ResetBuiltinRuleEdit" => Some(json!(true)),
            "TaskService.ScanTrend" => Some(self.scan_trend()),
            "RuleStoreService.StoreStatus" => Some(json!({
                "url": "https://rules.cachepal.app/index.json",
                "defaultUrl": "https://rules.cachepal.app/index.json",
                "custom": false,
                "off": false,
                "appVersion": self.app_version,
                "signatureEnforced": true,
            })),
            "RuleStoreService.ListRemotePacks"
            | "RuleStoreService.RefreshRemotePacks"
            | "RuleStoreService.ListInstalledRulePacks" => Some(self.rule_packs()),
            "RuleStoreService.PreviewRulePack" => Some(json!({ "rules": [], "valid": true })),
            "RuleStoreService.ChooseRulePackFile" => Some(json!(null)),
            "RuleStoreService.DownloadAndInstallRulePack"
            | "RuleStoreService.InstallLocalRulePack"
            | "RuleStoreService.SetRulePackEnabled" => Some(json!(true)),
            "RuleStoreService.UninstallRulePack" => Some(json!(true)),
            _ => None,
        }
    }

    fn list_rules(&self) -> Value {
        let rules: Vec<Value> = self
            .registry
            .rules
            .iter()
            .map(|r| {
                json!({
                    "id": r.id,
                    "name": r.name,
                    "category": r.category,
                    "impact": r.impact,
                    "paths": r.paths,
                    "risk": risk_str(r.risk),
                    "guide": r.guide,
                    "noPathDelete": r.no_path_delete,
                    "source": "builtin",
                    "modified": false,
                })
            })
            .collect();
        json!(rules)
    }

    fn list_children(&self, args: &[Value]) -> Value {
        let rule_id = args.first().and_then(Value::as_str).unwrap_or_default();
        let dir = args
            .get(1)
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .unwrap_or_default();
        let Some(rule) = self.registry.rules.iter().find(|r| r.id == rule_id) else {
            return json!([]);
        };
        let roots: Vec<PathBuf> = rule
            .paths
            .iter()
            .filter_map(|raw| {
                let p = if raw == "~" {
                    home()
                } else if let Some(rest) = raw.strip_prefix("~/") {
                    home().join(rest)
                } else {
                    PathBuf::from(raw)
                };
                p.exists().then_some(p)
            })
            .collect();
        let root = if dir.as_os_str().is_empty() {
            roots.first().cloned().unwrap_or_default()
        } else {
            dir
        };
        if root.as_os_str().is_empty()
            || self.policy().check(&root).is_err()
            || (!roots.iter().any(|p| root == *p || root.starts_with(p)))
        {
            return json!([]);
        }
        let offset = args.get(2).and_then(Value::as_u64).unwrap_or(0) as usize;
        let limit = args
            .get(3)
            .and_then(Value::as_u64)
            .unwrap_or(200)
            .clamp(1, 2000) as usize;
        let children = scan::list_children(&self.policy(), &root, offset, limit);
        json!(children.into_iter().map(|c| json!({
            "key": format!("{}::{}", rule_id, c.path), "ruleId": rule_id, "path": c.path,
            "name": c.name, "isDir": c.is_dir, "sizeBytes": c.size_bytes, "itemCount": c.item_count,
        })).collect::<Vec<_>>())
    }

    fn rule_stats(&self) -> Value {
        let rules: Vec<Value> = self
            .registry
            .rules
            .iter()
            .map(|r| {
                let measured = self
                    .last_plan
                    .as_ref()
                    .and_then(|p| p.measured.iter().find(|m| m.rule_id == r.id));
                json!({
                    "ruleId": r.id,
                    "name": r.name,
                    "scans": self.scan_history.len() as i64,
                    "hits": if measured.is_some() { self.scan_history.len() as i64 } else { 0 },
                    "hitRate": if measured.is_some() { 1.0 } else { 0.0 },
                    "bytes": measured.map(|m| m.bytes).unwrap_or(0),
                    "items": measured.map(|m| m.items).unwrap_or(0),
                    "lastBytes": measured.map(|m| m.bytes).unwrap_or(0),
                })
            })
            .collect();
        json!({
            "generatedAt": now(),
            "totalScans": self.scan_history.len() as i64,
            "rules": rules,
        })
    }

    fn agents(&self) -> Value {
        let plan = match &self.last_plan {
            Some(p) => p,
            None => return json!([]),
        };
        let mut agents: std::collections::BTreeMap<String, Value> =
            std::collections::BTreeMap::new();
        for c in &plan.candidates {
            if c.vendor.is_empty() {
                continue;
            }
            let entry = agents.entry(c.vendor.clone()).or_insert_with(|| {
                json!({
                    "id": c.vendor,
                    "name": titlecase(&c.vendor),
                    "icon": "bot",
                    "sessionBytes": 0i64,
                    "cacheBytes": 0i64,
                    "modelBytes": 0i64,
                    "totalBytes": 0i64,
                    "lastActiveDaysAgo": -1,
                    "worstRegenerability": "regenerable",
                })
            });
            let key = match kind_str(c.kind) {
                "session" => "sessionBytes",
                "model" => "modelBytes",
                _ => "cacheBytes",
            };
            let cur = entry[key].as_i64().unwrap_or(0) + c.size_bytes;
            entry[key] = json!(cur);
            entry["totalBytes"] = json!(entry["totalBytes"].as_i64().unwrap_or(0) + c.size_bytes);
        }
        json!(agents.into_values().collect::<Vec<_>>())
    }

    fn overview(&self) -> Value {
        let reclaimable = self
            .last_plan
            .as_ref()
            .map(|p| {
                p.candidates
                    .iter()
                    .filter(|c| c.selectable)
                    .map(|c| c.size_bytes)
                    .sum::<i64>()
            })
            .unwrap_or(0);
        let item_count = self
            .last_plan
            .as_ref()
            .map(|p| p.candidates.len() as i64)
            .unwrap_or(0);
        let disk = self.disk_dto(reclaimable);
        let volumes = volumes();
        json!({
            "device": {
                "cpuPercent": 0, "memoryPercent": 0, "gpuPercent": 0,
                "networkUploadBps": 0, "networkDownloadBps": 0,
                "diskReadBps": 0, "diskWriteBps": 0,
                "cpuAvailable": false, "memoryAvailable": false, "gpuAvailable": false,
                "temperatureAvailable": false, "networkAvailable": false, "diskIOAvailable": false,
            },
            "hardware": {
                "deviceName": hostname(),
                "cpuName": std::env::consts::ARCH,
                "coreCount": std::thread::available_parallelism().map(|n| n.get() as i64).unwrap_or(0),
                "threadCount": 0,
                "memoryBytes": 0,
                "gpuName": "",
                "osName": std::env::consts::OS,
                "osVersion": "",
                "arch": std::env::consts::ARCH,
            },
            "cleanup": {
                "reclaimableBytes": reclaimable,
                "scannedAt": self.last_summary.as_ref().and_then(|s| s.get("scannedAt")).cloned().unwrap_or(json!(null)),
                "sourceCount": self.last_plan.as_ref().map(|p| p.candidates.len() as i64).unwrap_or(0),
                "itemCount": item_count,
            },
            "disk": disk,
            "disks": volumes.into_iter().map(|(name, mount, total, free)| json!({
                "name": name, "mountPoint": mount, "totalBytes": total,
                "availableBytes": free, "usedBytes": total - free, "system": mount == "/",
            })).collect::<Vec<_>>(),
            "updatedAt": now(),
        })
    }

    fn scan_trend(&self) -> Value {
        json!(self.scan_history)
    }



    fn rule_packs(&self) -> Value {
        // 规则包元数据来自内置 registry：每个 TOML 视作一个包。
        let packs: Vec<Value> = vec![json!({
            "id": "builtin",
            "name": "内置规则",
            "version": "1.0.0",
            "description": "随应用分发的内置清理规则",
            "ruleCount": self.registry.rules.len() as i64,
            "author": "CachePal",
            "verified": true,
            "installed": true,
            "enabled": true,
            "updateAvailable": false,
        })];
        json!(packs)
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

fn risk_str(r: Risk) -> &'static str {
    match r {
        Risk::Protected => "protected",
        Risk::Sensitive => "sensitive",
        Risk::Regret => "regret",
        Risk::Confirm => "confirm",
        Risk::Safe => "safe",
        Risk::Unknown => "unknown",
        Risk::MeasureOnly => "measure_only",
    }
}

fn kind_str(k: cachepal_core::rule::Kind) -> &'static str {
    use cachepal_core::rule::Kind::*;
    match k {
        Unset => "other",
        Cache => "cache",
        Session => "session",
        Plugin => "plugin",
        Skill => "skill",
        Mcp => "mcp",
        Codegraph => "codegraph",
        DepCache => "depcache",
        Log => "log",
        Temp => "temp",
        Worktree => "worktree",
        Model => "model",
        Config => "config",
        Cred => "credential",
        Snapshot => "snapshot",
        Version => "version",
        Other => "other",
    }
}

fn worst_regen(items: &[Value]) -> &'static str {
    if items.iter().any(|i| i["regenerability"] == "destructive") {
        "destructive"
    } else if items.iter().any(|i| i["regenerability"] == "redownload") {
        "redownload"
    } else {
        "regenerable"
    }
}

fn titlecase(s: &str) -> String {
    let mut out = String::new();
    let mut upper = true;
    for c in s.chars() {
        if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
        if c == '-' || c == '_' || c == ' ' {
            upper = true;
        }
    }
    out
}

fn icon_for(category: &str) -> &'static str {
    match category {
        "browser" => "globe",
        "devenv" | "devtool" => "code",
        "agent" => "bot",
        "system" => "settings",
        _ => "package",
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn hostname() -> String {
    std::fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| std::env::var("HOSTNAME").unwrap_or_default())
}

/// (label, mount, total, free)
fn volumes() -> Vec<(String, String, i64, i64)> {
    let home = home();
    let mount = "/";
    // 用 statfs 近似：通过 df 命令读取，只读且稳定。
    let output = std::process::Command::new("df")
        .arg("-k")
        .arg(mount)
        .output()
        .ok();
    if let Some(out) = output
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = text.lines().nth(1) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 4 {
                let total = cols[1].parse::<i64>().unwrap_or(0) * 1024;
                let free = cols[3].parse::<i64>().unwrap_or(0) * 1024;
                let label = if std::env::consts::OS == "macos" {
                    "Macintosh HD".to_string()
                } else {
                    "System".to_string()
                };
                return vec![(label, mount.to_string(), total, free)];
            }
        }
    }
    let _ = home;
    vec![("Macintosh HD".into(), mount.to_string(), 0, 0)]
}

fn ledger_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(home)
        .join("app.cachepal.desktop")
        .join("undo-ledger.json")
}

fn parse_clean_options(value: Option<&Value>) -> CleanOptions {
    match value {
        Some(Value::Object(map)) => serde_json::from_value(Value::Object(map.clone()))
            .unwrap_or_else(|_| CleanOptions {
                confirm_measure_only: map
                    .get("confirmMeasureOnly")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                confirm_sensitive: map
                    .get("confirmSensitive")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                confirm_permanent: map
                    .get("confirmPermanent")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            }),
        Some(Value::Bool(b)) => CleanOptions {
            confirm_measure_only: *b,
            confirm_sensitive: *b,
            confirm_permanent: false,
        },
        _ => CleanOptions::default(),
    }
}

/// 全局引擎：Tauri 命令与 dispatch 共享同一份状态。
static ENGINE: std::sync::OnceLock<Mutex<Engine>> = std::sync::OnceLock::new();

pub fn engine() -> &'static Mutex<Engine> {
    ENGINE.get_or_init(|| Mutex::new(Engine::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_reports_unimplemented() {
        let mut e = Engine::new();
        assert!(e.dispatch("Unknown.Service", vec![]).is_none());
        assert!(e.dispatch("TaskService.ListRules", vec![]).is_some());
    }

    #[test]
    fn risk_and_kind_are_strings_not_objects() {
        assert_eq!(risk_str(Risk::Safe), "safe");
        assert_eq!(kind_str(cachepal_core::rule::Kind::Session), "session");
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use std::time::SystemTime;

    /// 端到端：真实扫描临时目录 → 清理（trash）→ 撤销，验证链路完整。
    #[test]
    fn scan_clean_undo_end_to_end() {
        let tmp = std::env::temp_dir().join(format!("cp-e2e-{}", std::process::id()));
        let cache = tmp.join("Library/Caches/test-app");
        std::fs::create_dir_all(&cache).unwrap();
        let file = cache.join("blob.bin");
        std::fs::write(&file, vec![7u8; 2048]).unwrap();
        let old = SystemTime::now() - std::time::Duration::from_secs(48 * 3600);
        std::fs::File::open(&file)
            .unwrap()
            .set_modified(old)
            .unwrap();

        let mut e = Engine::new();
        // 用测试专用 registry + 允许临时目录 home，避免触碰真实用户目录。
        let mut reg = Registry::default();
        reg.rules.push(
            serde_json::from_value(json!({
                "id": "e2e-cache",
                "name": "测试缓存",
                "risk": "safe",
                "kind": "cache",
                "regenerable": true,
                "paths": [cache.to_string_lossy()],
                "mode": "whole"
            }))
            .unwrap(),
        );
        e.registry = reg;
        // 关闭 recency 对根路径的影响已由 mtime 处理。
        let summary = e.do_scan(vec![]);
        let sources = summary["sources"].as_array().unwrap();
        assert!(!sources.is_empty(), "扫描应返回 source");
        let items = sources[0]["items"].as_array().unwrap();
        assert!(items.iter().any(|i| i["id"] == "e2e-cache"));

        // 清理：需要 trash 可用。macOS 有 ~/.Trash；其他平台若不可用则跳过。
        if !trash::SystemTrash.available() {
            std::fs::remove_dir_all(&tmp).ok();
            return;
        }
        let result = e.do_clean(vec![json!(["e2e-cache"]), json!({})]);
        assert_eq!(result["method"], "trash");
        assert!(result["reclaimed"].as_i64().unwrap_or(0) >= 2048);
        assert!(!file.exists(), "清理后源文件应不存在");
        let task_id = result["taskId"].as_str().unwrap().to_string();

        let undo = e.dispatch("TaskService.Undo", vec![json!(task_id)]);
        assert_eq!(undo, Some(json!(true)), "撤销应成功");
        assert!(file.exists(), "撤销后文件应回到原位置");

        std::fs::remove_dir_all(&tmp).ok();
    }
}

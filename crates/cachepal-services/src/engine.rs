//! 阶段 B 服务引擎：扫描/清理/撤销/历史的进程内状态与 DTO 适配。
//! 与 Go TaskService 对齐：服务层只组合 core，不重新推导风险语义。

use cachepal_core::clean::{self, CleanOptions, Ledger, Method};
use cachepal_core::rule::{self, Registry, Risk};
use cachepal_core::safety::Policy;
use cachepal_core::scan::{self, CancelToken, Plan, Progress, ProgressFn};
use cachepal_core::trash::{self, Trash};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// 事件：由 Tauri 层注入 emit 回调，把 core 进度转成 typed 事件。
pub type EmitFn = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// 选择键分隔符，与前端 `selectionKeys.ts` 一致。
const CHILD_KEY_SEP: char = '\u{001f}';

/// 主扫描取消句柄放在 Engine 锁之外。
/// 扫描期间 Engine 会被长时间持有；取消命令必须能不拿这把锁直接置位。
static SCAN_CANCEL: OnceLock<Mutex<CancelToken>> = OnceLock::new();

fn scan_cancel_slot() -> &'static Mutex<CancelToken> {
    SCAN_CANCEL.get_or_init(|| Mutex::new(CancelToken::new()))
}

/// 开始新扫描时换发新令牌；旧扫描的 clone 不会误伤新扫描。
pub fn reset_scan_cancel() -> CancelToken {
    let token = CancelToken::new();
    *scan_cancel_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = token.clone();
    token
}

/// 供服务分派层在拿 Engine 锁之前调用，保证扫描中也能立即取消。
pub fn request_scan_cancel() -> bool {
    scan_cancel_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .cancel();
    true
}

/// 扫描进度与结果的共享快照。
///
/// **为什么独立于 Engine 锁**：`do_scan` 全程持有 `&mut Engine`（分派入口是
/// `engine().lock()`），一次全量扫描可以持续数十秒到数分钟。这期间任何需要
/// Engine 的调用——`TaskService.Overview`、`Disk`、`LastScan`、`ScanProgress`、
/// `StartupService.List`——都会阻塞在锁上，表现为「扫描时切到别的页面全部转圈」。
///
/// 进度与结果都是「读多写少、且读者不应被写者阻塞」的数据，因此放进独立的
/// `RwLock`：扫描线程只在开始和结束时短暂持写锁，读者随时可读。
/// 取消令牌同理（见 `SCAN_CANCEL`）。
#[derive(Default)]
struct ScanSnapshot {
    /// 扫描进度：托盘与状态栏按它显示「扫描中」。
    progress: (bool, i64, i64),
    /// 最近一次成功扫描的计划。清理与统计读它。
    plan: Option<Arc<Plan>>,
    /// 最近一次成功扫描的摘要 DTO。前端 LastScan 读它。
    summary: Option<Arc<Value>>,
}

static SCAN_SNAPSHOT: OnceLock<RwLock<ScanSnapshot>> = OnceLock::new();

fn scan_snapshot() -> &'static RwLock<ScanSnapshot> {
    SCAN_SNAPSHOT.get_or_init(|| RwLock::new(ScanSnapshot::default()))
}

/// 读取快照。锁毒化时退回内部值而不是 panic：
/// 扫描线程 panic 不应让只读查询整体失效。
fn read_snapshot() -> std::sync::RwLockReadGuard<'static, ScanSnapshot> {
    scan_snapshot()
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_snapshot() -> std::sync::RwLockWriteGuard<'static, ScanSnapshot> {
    scan_snapshot()
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 不拿 Engine 锁读取扫描进度。
///
/// 供分派层在 `engine().lock()` 之前调用，使扫描期间的进度查询立即返回。
pub fn scan_progress_snapshot() -> (bool, i64, i64) {
    read_snapshot().progress
}

/// 不拿 Engine 锁读取最近一次扫描摘要。
pub fn last_scan_summary() -> Option<Arc<Value>> {
    read_snapshot().summary.clone()
}

/// 不拿 Engine 锁读取最近一次扫描计划。
pub fn last_scan_plan() -> Option<Arc<Plan>> {
    read_snapshot().plan.clone()
}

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
    /// 会话/文件归档、规则覆盖所需设置（来自 settings.json）。
    session_archive_enabled: bool,
    file_archive_enabled: bool,
    file_archive_min_age_days: i64,
    allow_builtin_rule_edit: bool,
    custom_rules_dir: String,
    session_archive_max_age_days: i64,
    session_archive_max_inactivity_days: i64,
    session_archive_max_sessions_per_agent: i64,
    session_archive_per_agent: std::collections::HashMap<String, i64>,
}

/// 进程内服务状态。
pub struct Engine {
    pub registry: Registry,
    settings: Settings,
    history: Vec<Value>,
    scan_history: Vec<Value>,
    ledger: Ledger,
    cancel: CancelToken,
    bins: Arc<dyn Trash + Send + Sync>,
    emit: Option<EmitFn>,
    app_version: String,
    disk_enabled: bool,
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
            history: Vec::new(),
            scan_history: Vec::new(),
            ledger: Ledger::load(&ledger_path()),
            cancel: reset_scan_cancel(),
            bins: Arc::new(trash::SystemTrash),
            emit: None,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            disk_enabled: true,
        }
    }

    pub fn set_emit(&mut self, emit: EmitFn) {
        self.emit = Some(emit);
    }

    /// 最近一次扫描计划（只读克隆）；尚未扫描过返回 None。
    ///
    /// 从共享快照读取，不依赖 Engine 锁。`Arc` 让调用方拿到的是不可变快照：
    /// 后续扫描写入新计划不会影响已取出的引用。
    pub fn last_plan(&self) -> Option<Arc<Plan>> {
        last_scan_plan()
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
        let get_i64 = |key: &str, d: i64| value.get(key).and_then(Value::as_i64).unwrap_or(d);
        self.settings.session_archive_enabled = get_bool("sessionArchiveEnabled");
        self.settings.file_archive_enabled = get_bool("fileArchiveEnabled");
        self.settings.file_archive_min_age_days = get_i64("fileArchiveMinAgeDays", 90);
        self.settings.allow_builtin_rule_edit = get_bool("allowBuiltinRuleEdit");
        self.settings.custom_rules_dir = value
            .get("customRulesDir")
            .and_then(Value::as_str)
            .unwrap_or("~/.cachepal/rules")
            .to_string();
        self.settings.session_archive_max_age_days = get_i64("sessionArchiveMaxAgeDays", 30);
        self.settings.session_archive_max_inactivity_days =
            get_i64("sessionArchiveMaxInactivityDays", 7);
        self.settings.session_archive_max_sessions_per_agent =
            get_i64("sessionArchiveMaxSessionsPerAgent", 10);
        self.settings.session_archive_per_agent = value
            .get("sessionArchivePerAgent")
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| v.as_i64().map(|n| (k.clone(), n)))
                    .collect()
            })
            .unwrap_or_default();
    }

    /// 读取当前 settings.json（fail-closed：失败时返回默认空配置）。
    fn current_settings(&self) -> Value {
        crate::settings::SettingsService::new().load()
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
        let cancel = reset_scan_cancel();
        self.cancel = cancel.clone();
        let emit = self.emit.clone();
        // 进度写共享快照：扫描期间只读查询不需要 Engine 锁。
        write_snapshot().progress = (true, 0, 0);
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
        let final_progress = match progress_sink.lock() {
            Ok(s) => (false, s.1, s.2),
            Err(_) => (false, 0, 0),
        };
        // 扫描结束（无论成功或取消）都要让「扫描中」标志复位，
        // 否则托盘会一直显示扫描中。
        write_snapshot().progress = final_progress;
        if cancelled {
            return json!({ "cancelled": true });
        }
        let disk = self.disk_dto(plan.total_bytes);
        let summary = self.summary_from_plan(&plan, disk);
        {
            let mut snapshot = write_snapshot();
            snapshot.plan = Some(Arc::new(plan));
            snapshot.summary = Some(Arc::new(summary.clone()));
        }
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
        // 从共享快照取计划。清理是低频操作，这里克隆一次 Plan 换取
        // 「清理期间不持有快照锁」，避免阻塞并发的只读查询。
        let plan = match last_scan_plan() {
            Some(p) => (*p).clone(),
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
        let policy = self.policy();
        let selected = select_candidates(plan, ids, &policy);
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
        let outcomes = clean::execute(&selected, &opts, method, false, &policy, self.bins.as_ref());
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
        {
            let mut snapshot = write_snapshot();
            snapshot.plan = None;
            snapshot.summary = None;
        }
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
        // 每次调用前同步设置，保证归档/规则覆盖等开关与 settings.json 一致。
        let settings = self.current_settings();
        self.apply_settings(&settings);
        match call {
            "TaskService.Scan" | "TaskService.ScanCustom" | "TaskService.ScanFromProtocol" => {
                Some(self.do_scan(args))
            }
            // 只读恢复：无缓存时返回 null。此前这里会同步 do_scan()，
            // 首次启动即全量扫描并长期持有 engine 锁，阻塞 Overview/Disk/Process 等调用。
            //
            // 现在从共享快照读，不依赖 Engine 锁——扫描进行中也能立即返回
            // 上一次的结果（而非阻塞到扫描结束）。
            "TaskService.LastScan" => Some(
                last_scan_summary()
                    .map(|summary| (*summary).clone())
                    .unwrap_or(Value::Null),
            ),
            "TaskService.ScanProgress" => {
                let (active, done, total) = scan_progress_snapshot();
                Some(json!({"active": active, "done": done, "total": total}))
            }
            "TaskService.CancelScan" => {
                self.cancel.cancel();
                Some(json!(true))
            }
            "TaskService.Clean" | "TaskService.CleanWith" | "CleanWorkbenchService.Clean" => {
                let result = self.do_clean(args);
                crate::feature_services::audit_record(
                    "clean.safe",
                    call,
                    "清理结果进入隔离区；永久删除由独立确认闸门控制",
                    result
                        .get("undoable")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    &result,
                );
                Some(result)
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
                    .last_plan()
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
                let label = args
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let enable = args.get(1).and_then(Value::as_bool).unwrap_or(false);
                let result =
                    crate::sysmaint::startup_toggle(&self.settings.sysmaint, &label, enable);
                crate::feature_services::audit_record(
                    "startup.toggle",
                    &label,
                    "启动项状态改变，可再次切换恢复",
                    true,
                    &result,
                );
                Some(result)
            }
            "StartupService.ExplainItem" => {
                let label = args
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                Some(crate::sysmaint::startup_explain_item(
                    &self.settings.sysmaint,
                    &label,
                ))
            }
            "StartupService.ExplainOverview" => Some(crate::sysmaint::startup_explain_overview(
                &self.settings.sysmaint,
            )),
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
                let result = crate::sysmaint::process_kill(&self.settings.sysmaint, pid, force);
                crate::feature_services::audit_record(
                    "process.terminate",
                    &pid.to_string(),
                    "终止进程，不可由 CachePal 恢复",
                    false,
                    &result,
                );
                Some(result)
            }
            "UninstallService.List" => {
                Some(crate::sysmaint::uninstall_list(&self.settings.sysmaint))
            }
            "SystemOptimizationService.Scan" => {
                Some(crate::sysmaint::optimization_scan(&self.settings.sysmaint))
            }
            "SystemOptimizationService.Preset" => {
                let mode = args.first().and_then(Value::as_str).unwrap_or("unchanged");
                Some(crate::sysmaint::optimization_preset(
                    &self.settings.sysmaint,
                    mode,
                ))
            }
            "SlimService.List" => Some(crate::sysmaint::slim_list(&self.settings.sysmaint)),
            "SlimService.AnalyzeWinSxS" => {
                let emit = self.emit.clone();
                let started = cachepal_core::sysmaint_slim::start_winsxs_analyze(move |result| {
                    if let Some(emit) = &emit
                        && let Ok(value) = serde_json::to_value(result)
                    {
                        emit("sysmaint:winsxs-ready", value);
                    }
                });
                if started {
                    Some(json!({"ok": true, "statusText": "analyzing", "sizeBytes": 0}))
                } else {
                    Some(crate::sysmaint::cancelled_payload("winsxs"))
                }
            }
            "SlimService.CancelWinSxSAnalyze" => {
                Some(json!(cachepal_core::sysmaint_slim::cancel_winsxs_analyze()))
            }
            "RegistryService.Scan" => Some(crate::sysmaint::registry_scan(&self.settings.sysmaint)),
            "RegistryService.Delete" => {
                let backup_dir = args.first().and_then(Value::as_str).unwrap_or("");
                Some(crate::sysmaint::registry_delete(
                    &self.settings.sysmaint,
                    backup_dir,
                ))
            }
            "RegistryService.CancelScan" => {
                Some(json!(crate::sysmaint::request_cancel("registry")))
            }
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
                Some(crate::sysmaint::context_menu_delete(
                    &self.settings.sysmaint,
                    &reqs,
                ))
            }
            "ContextMenuService.OpenBackupDir" => {
                Some(crate::sysmaint::context_menu_open_backup_dir())
            }
            "ContextMenuService.CancelScan" => {
                Some(json!(crate::sysmaint::request_cancel("contextMenu")))
            }
            "RefreshService.Actions" => {
                Some(crate::sysmaint::refresh_actions(&self.settings.sysmaint))
            }
            "RefreshService.Run" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Some(crate::sysmaint::refresh_run(&self.settings.sysmaint, id))
            }
            "RefreshService.DiskHealth" => Some(crate::sysmaint::refresh_disk_health(
                &self.settings.sysmaint,
            )),
            "TaskService.ListRules" => Some(self.list_rules()),
            "TaskService.ListChildren" => Some(self.list_children(&args)),
            "TaskService.RuleStats" => Some(self.rule_stats()),
            "TaskService.GetHistory" => Some(json!(self.history)),
            "TaskService.GetScanHistory" => Some(json!(self.scan_history)),
            "TaskService.Agents" => Some(self.agents()),
            "TaskService.Overview" => Some(self.overview()),
            "TaskService.ArchivePreview" => Some(self.archive_preview()),
            "TaskService.ArchiveSessions" => Some(self.archive_sessions(&args)),
            "TaskService.FileArchivePreview" => Some(self.file_archive_preview()),
            "TaskService.FileArchive" => Some(self.file_archive(&args)),
            "TaskService.ClearSpaceHistory" => Some(self.clear_space_history()),
            "TaskService.PendingCleans" => Some(self.pending_cleans()),
            "TaskService.RecoverPending" => Some(self.recover_pending()),
            "TaskService.SessionSyncPull" => Some(self.session_sync_pull()),
            "TaskService.SessionSyncStatus" => Some(self.session_sync_status()),
            "TaskService.GetSessionSyncConfig" => Some(self.session_sync_config()),
            "TaskService.SaveSessionSyncConfig" => Some(self.session_sync_save(&args)),
            "TaskService.SessionSyncPush" => Some(self.session_sync_push()),
            "TaskService.ProcessDiagnostics" => Some(
                serde_json::to_value(cachepal_core::procmon::snapshot()).unwrap_or_else(
                    |_| json!({"zombies": [], "ports": [], "errors": [], "checkedAt": ""}),
                ),
            ),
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
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let residues = cachepal_core::extras::app_residues(&home().to_string_lossy());
                Some(json!(cachepal_core::extras::reinstall_guard(
                    &paths, &residues
                )))
            }
            "TaskService.ListResidues" => {
                let enabled = self.settings.app_residue_enabled;
                if !enabled {
                    return Some(json!([]));
                }
                let items = cachepal_core::extras::app_residues(&home().to_string_lossy());
                Some(json!(
                    items
                        .iter()
                        .map(|r| json!({
                            "path": r.path, "bundle": r.bundle, "bundleId": r.bundle_id,
                            "risk": r.risk, "selectable": false
                        }))
                        .collect::<Vec<_>>()
                ))
            }
            "TaskService.CreateCustomRule" => Some(json!(self.create_custom_rule(&args))),
            "TaskService.SaveBuiltinRuleEdit" => Some(json!(self.save_builtin_rule_edit(&args))),
            "TaskService.ResetBuiltinRuleEdit" => Some(json!(self.reset_builtin_rule_edit(&args))),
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
            // 文件对话框由前端 Tauri dialog 插件处理（对齐 Go 的 Wails Dialog）。
            "RuleStoreService.ChooseRulePackFile" => Some(json!("")),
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

    /// 子项列表的根：优先用本次扫描发现的真实路径（discover 规则没有静态 paths），
    /// 未扫描时再回退到规则声明的路径。
    fn child_roots(&self, rule_id: &str, policy: &Policy) -> Vec<PathBuf> {
        let usable = |p: &PathBuf| p.is_dir() && policy.check(p).is_ok();
        if let Some(candidate) = self
            .last_plan()
            .as_ref()
            .and_then(|p| p.candidates.iter().find(|c| c.rule_id == rule_id))
        {
            let roots: Vec<PathBuf> = candidate
                .paths
                .iter()
                .map(PathBuf::from)
                .filter(usable)
                .collect();
            if !roots.is_empty() {
                return roots;
            }
        }
        let Some(rule) = self.registry.rules.iter().find(|r| r.id == rule_id) else {
            return Vec::new();
        };
        rule.paths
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
            .filter(usable)
            .collect()
    }

    fn list_children(&self, args: &[Value]) -> Value {
        let rule_id = args.first().and_then(Value::as_str).unwrap_or_default();
        let dir = args
            .get(1)
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .unwrap_or_default();
        let offset = args.get(2).and_then(Value::as_u64).unwrap_or(0) as usize;
        let limit = args
            .get(3)
            .and_then(Value::as_u64)
            .unwrap_or(200)
            .clamp(1, 2000) as usize;
        let policy = self.policy();
        let roots = self.child_roots(rule_id, &policy);
        if roots.is_empty() {
            return json!([]);
        }
        let dirs = if dir.as_os_str().is_empty() {
            roots
        } else {
            let within = roots.iter().any(|p| dir == *p || dir.starts_with(p));
            if !within
                || !dir.is_dir()
                || policy.check(&dir).is_err()
                || std::fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink())
            {
                return json!([]);
            }
            vec![dir]
        };
        // 一条规则可能对应多个发现目录（例如多个项目的 target/），逐根列出再合并。
        let mut children = Vec::new();
        for d in dirs {
            children.extend(scan::list_children(
                &policy,
                &d,
                0,
                offset.saturating_add(limit).min(2000),
            ));
        }
        children.sort_by(|a, b| {
            b.size_bytes
                .cmp(&a.size_bytes)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.path.cmp(&b.path))
        });
        json!(children
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|c| json!({
                "key": format!("{}{}{}", rule_id, CHILD_KEY_SEP, c.path),
                "ruleId": rule_id, "path": c.path,
                "name": c.name, "isDir": c.is_dir, "sizeBytes": c.size_bytes, "itemCount": c.item_count,
            }))
            .collect::<Vec<_>>())
    }

    fn rule_stats(&self) -> Value {
        // 绑定到局部变量：快照是 Arc，引用它的闭包不能借用临时值。
        let plan_snapshot = last_scan_plan();
        let rules: Vec<Value> = self
            .registry
            .rules
            .iter()
            .map(|r| {
                let measured = plan_snapshot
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
        let plan = match last_scan_plan() {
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
        // 一次性取快照，避免同一请求里重复加锁。
        let plan_snapshot = last_scan_plan();
        let summary_snapshot = last_scan_summary();
        let reclaimable = plan_snapshot
            .as_ref()
            .map(|p| {
                p.candidates
                    .iter()
                    .filter(|c| c.selectable)
                    .map(|c| c.size_bytes)
                    .sum::<i64>()
            })
            .unwrap_or(0);
        let item_count = plan_snapshot
            .as_ref()
            .map(|p| p.candidates.len() as i64)
            .unwrap_or(0);
        let disk = self.disk_dto(reclaimable);
        let volumes = volumes();
        // 硬件/设备指标来自 core/sysstatus 真实采集；对齐 Go 的
        // platformHardware() / platformDeviceStatus()，取不到时如实标不可用，
        // 不用示例值伪造。
        let hw = cachepal_core::sysstatus::read_machine_info();
        let sample = cachepal_core::sysstatus::read_sample();
        let cpu = sample.cpu;
        let mem = sample.memory;
        let machine = sample.machine;
        let known = |v: f64| v >= 0.0;
        let has_mem = mem.total > 0;
        let mem_percent = if has_mem {
            (mem.used as f64 / mem.total as f64) * 100.0
        } else {
            0.0
        };
        let has_cpu = cpu.usage >= 0.0;
        let gpu = machine.as_ref().map(|m| m.gpu).unwrap_or(-1.0);
        let chip_temp = machine.as_ref().map(|m| m.chip_temp).unwrap_or(-1.0);
        let net_up = machine.as_ref().map(|m| m.net_up).unwrap_or(-1.0);
        let net_down = machine.as_ref().map(|m| m.net_down).unwrap_or(-1.0);
        let disk_read = machine.as_ref().map(|m| m.disk_read).unwrap_or(-1.0);
        let disk_write = machine.as_ref().map(|m| m.disk_write).unwrap_or(-1.0);
        json!({
            "device": {
                "cpuPercent": if has_cpu { cpu.usage } else { 0.0 },
                "memoryPercent": mem_percent,
                "gpuPercent": known(gpu).then_some(gpu),
                "cpuTemperatureC": known(chip_temp).then_some(chip_temp),
                "networkUploadBps": if known(net_up) { net_up } else { 0.0 },
                "networkDownloadBps": if known(net_down) { net_down } else { 0.0 },
                "diskReadBps": if known(disk_read) { disk_read } else { 0.0 },
                "diskWriteBps": if known(disk_write) { disk_write } else { 0.0 },
                "cpuAvailable": has_cpu, "memoryAvailable": has_mem, "gpuAvailable": known(gpu),
                "temperatureAvailable": known(chip_temp), "networkAvailable": known(net_up) || known(net_down),
                "diskIOAvailable": known(disk_read) || known(disk_write),
            },
            "hardware": {
                "deviceName": if hw.model.is_empty() { hw.name } else { hw.model },
                "cpuName": hw.cpu,
                "coreCount": hw.cpu_cores,
                "threadCount": hw.cpu_threads,
                "memoryBytes": hw.memory as i64,
                "gpuName": hw.gpu_name,
                "osName": hw.os,
                "osVersion": hw.os_version,
                "arch": hw.arch,
            },
            "cleanup": {
                "reclaimableBytes": reclaimable,
                "scannedAt": summary_snapshot.as_ref().and_then(|s| s.get("scannedAt")).cloned().unwrap_or(json!(null)),
                "sourceCount": plan_snapshot.as_ref().map(|p| p.candidates.len() as i64).unwrap_or(0),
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

    // -----------------------------------------------------------------------
    // 归档（对齐 Go services/session_archive.go + file_archive.go）
    // -----------------------------------------------------------------------

    fn archive_retention(
        &self,
    ) -> (
        cachepal_core::archive::Retention,
        cachepal_core::archive::PerAgent,
    ) {
        use cachepal_core::archive::{self, Retention};
        let g = Retention::new(
            self.settings.session_archive_max_age_days,
            self.settings.session_archive_max_inactivity_days,
            self.settings.session_archive_max_sessions_per_agent,
        );
        let g =
            if g.max_age_days <= 0 && g.max_inactivity_days <= 0 && g.max_sessions_per_agent <= 0 {
                archive::default_retention()
            } else {
                g
            };
        let pa: cachepal_core::archive::PerAgent =
            if self.settings.session_archive_per_agent.is_empty() {
                archive::default_per_agent()
            } else {
                self.settings
                    .session_archive_per_agent
                    .iter()
                    .map(|(agent, days)| {
                        (
                            agent.clone(),
                            Retention::new(*days, g.max_inactivity_days, g.max_sessions_per_agent),
                        )
                    })
                    .collect()
            };
        (g, pa)
    }

    fn archive_cold_root() -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("~"))
            .join(".cachepal/histories_archived")
    }

    fn file_archive_cold_root() -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("~"))
            .join(".cachepal/files_archived")
    }

    fn file_archive_roots() -> Vec<String> {
        let home = home();
        ["Desktop", "Documents", "Downloads"]
            .iter()
            .map(|n| home.join(n))
            .filter(|p| p.is_dir())
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    fn file_archive_deny() -> Vec<String> {
        vec![
            "~/.cachepal/files_archived".into(),
            "~/.cachepal/histories_archived".into(),
            "~/.cachepal/quarantine".into(),
        ]
    }

    fn archive_preview(&self) -> Value {
        use cachepal_core::archive;
        let (g, pa) = self.archive_retention();
        let per_agent: std::collections::BTreeMap<String, i64> = pa
            .iter()
            .map(|(k, v)| (k.clone(), v.max_age_days))
            .collect();
        let mut decisions = Vec::new();
        let mut archived_cnt = 0i64;
        // 与 Go 一致：遍历所有 kind=session 的内置规则（排除环境快照）。
        for r in &self.registry.rules {
            if r.kind != cachepal_core::rule::Kind::Session || r.id == "agent-claude-session-env" {
                continue;
            }
            let sessions = archive::discover(&r.paths, &r.vendor, &home());
            for d in archive::select(&sessions, g, &pa, chrono::Utc::now()) {
                if d.archive {
                    archived_cnt += 1;
                }
                decisions.push(json!({
                    "path": d.session.path,
                    "agent": d.session.agent,
                    "sizeBytes": d.session.size,
                    "modTime": d.session.mod_time.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                    "archive": d.archive,
                    "reason": d.reason,
                }));
            }
        }
        json!({
            "enabled": self.settings.session_archive_enabled,
            "coldRoot": Self::archive_cold_root().to_string_lossy(),
            "retention": g,
            "perAgent": per_agent,
            "decisions": decisions,
            "archivedCount": archived_cnt,
        })
    }

    fn archive_sessions(&self, args: &[Value]) -> Value {
        use cachepal_core::archive;
        let paths: Vec<String> = args
            .first()
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let mut res = json!({"archived": [], "skipped": [], "errors": []});
        if !self.settings.session_archive_enabled {
            res["errors"] = json!(["session archive is disabled in settings"]);
            return res;
        }
        let root = Self::archive_cold_root();
        let (g, pa) = self.archive_retention();
        for p in paths {
            let agent = if std::path::Path::new(&p)
                .components()
                .any(|c| c.as_os_str() == ".claude")
            {
                "claude"
            } else if std::path::Path::new(&p)
                .components()
                .any(|c| c.as_os_str() == ".codex")
            {
                "codex"
            } else {
                "unknown"
            };
            let Ok(meta) = std::fs::metadata(&p) else {
                res["errors"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(format!("{p}: stat failed")));
                continue;
            };
            let mod_time = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .and_then(|d| {
                    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(d.as_millis() as i64)
                })
                .unwrap_or_else(chrono::Utc::now);
            let sess = archive::ArchiveSession {
                path: p.clone(),
                agent: agent.into(),
                created_at: None,
                mod_time,
                size: meta.len() as i64,
            };
            let dec = archive::select(std::slice::from_ref(&sess), g, &pa, chrono::Utc::now());
            if !dec.first().map(|d| d.archive).unwrap_or(false) {
                let reason = dec
                    .first()
                    .map(|d| d.reason.clone())
                    .unwrap_or_else(|| "not eligible".into());
                res["skipped"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(format!("{p} ({reason})")));
                continue;
            }
            let dst = archive::archive_path(&root, agent, mod_time, std::path::Path::new(&p));
            if dst.exists() {
                res["skipped"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(format!("{p} (already archived)")));
                continue;
            }
            match archive::archive(std::path::Path::new(&p), &dst) {
                Ok(_) => match archive::verify(&dst) {
                    Ok(_) => res["archived"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!(dst.to_string_lossy())),
                    Err(e) => res["errors"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!(format!("{}: verify failed: {e}", dst.display()))),
                },
                Err(e) => res["errors"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(format!("{p}: {e}"))),
            }
        }
        res
    }

    fn file_archive_policy(&self) -> cachepal_core::archive::GenericPolicy {
        let p = cachepal_core::archive::GenericPolicy::default();
        if self.settings.file_archive_min_age_days > 0 {
            cachepal_core::archive::GenericPolicy::new(
                self.settings.file_archive_min_age_days,
                p.min_mb,
                p.max_mb,
            )
        } else {
            p
        }
    }

    fn file_archive_candidates(&self) -> Vec<cachepal_core::archive::GenericFile> {
        let p = self.file_archive_policy();
        cachepal_core::archive::select_generic(
            &Self::file_archive_roots(),
            &Self::file_archive_deny(),
            p,
            chrono::Utc::now(),
            50,
        )
    }

    fn file_archive_preview(&self) -> Value {
        let p = self.file_archive_policy();
        let files: Vec<Value> = self
            .file_archive_candidates()
            .iter()
            .map(|f| {
                json!({
                    "path": f.path,
                    "name": std::path::Path::new(&f.path).file_name().map(|n| n.to_string_lossy()).unwrap_or_default(),
                    "sizeBytes": f.size,
                    "modTime": f.mod_time,
                })
            })
            .collect();
        json!({
            "enabled": self.settings.file_archive_enabled,
            "coldRoot": Self::file_archive_cold_root().to_string_lossy(),
            "minAgeDays": p.min_age_days,
            "files": files,
            "note": "归档只压缩生成副本，原文件仍保留；归档目录受保护，不会被扫描清理。",
        })
    }

    fn file_archive(&self, args: &[Value]) -> Value {
        use cachepal_core::archive;
        let paths: Vec<String> = args
            .first()
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let mut res = json!({"archived": [], "skipped": [], "errors": []});
        if !self.settings.file_archive_enabled {
            res["errors"] = json!(["file archive is disabled in settings"]);
            return res;
        }
        let root = Self::file_archive_cold_root();
        let allowed: std::collections::HashSet<String> = self
            .file_archive_candidates()
            .into_iter()
            .map(|f| f.path)
            .collect();
        for p in paths {
            if !allowed.contains(&p) {
                res["skipped"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(format!("{p} (not eligible)")));
                continue;
            }
            let path = std::path::Path::new(&p);
            let Ok(meta) = std::fs::metadata(path) else {
                res["errors"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(format!("{p} (stat failed or is a directory)")));
                continue;
            };
            if meta.is_dir() {
                res["errors"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(format!("{p} (stat failed or is a directory)")));
                continue;
            }
            let mod_time = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .and_then(|d| {
                    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(d.as_millis() as i64)
                })
                .unwrap_or_else(chrono::Utc::now);
            let dst = archive::generic_archive_path(&root, path, mod_time);
            if dst.exists() {
                res["skipped"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(format!("{p} (already archived)")));
                continue;
            }
            match archive::archive(path, &dst) {
                Ok(_) => match archive::verify(&dst) {
                    Ok(_) => res["archived"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!(dst.to_string_lossy())),
                    Err(e) => res["errors"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!(format!("{}: verify failed: {e}", dst.display()))),
                },
                Err(e) => res["errors"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(format!("{p}: {e}"))),
            }
        }
        res
    }

    fn clear_space_history(&mut self) -> Value {
        self.history.clear();
        self.scan_history.clear();
        // 持久化文件：与 Go 一致清空 clean-history.json（0600 原子写）。
        let path = dirs::config_dir()
            .unwrap_or_else(home)
            .join("app.cachepal.desktop")
            .join("clean-history.json");
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(&path, "[]") {
            log::warn!("clear_space_history_failed error={e}");
        }
        // 其它模块的历史通过各自清空入口处理（无副作用失败只记日志）。
        let _ = crate::fileanalysis::dispatch("LargeFilesService.ClearHistory", vec![]);
        let _ = crate::fileanalysis::dispatch("DuplicatesService.ClearHistory", vec![]);
        let _ = crate::disk::dispatch("DiskAnalysisService.ClearHistory", vec![]);
        let _ = crate::uninstall_services::uninstall_service().clear_history();
        json!(null)
    }

    // -----------------------------------------------------------------------
    // 崩溃恢复台账（对齐 Go services/clean_journal.go）
    // -----------------------------------------------------------------------

    fn journal_dir() -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("~"))
            .join(".cachepal/journals")
    }

    fn pending_journals(&self) -> Vec<cachepal_core::clean::Journal> {
        let dir = Self::journal_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return vec![];
        };
        let mut out: Vec<_> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if !p.is_file() || p.extension().and_then(|x| x.to_str()) != Some("json") {
                    return None;
                }
                let j = cachepal_core::clean::load_journal(&p)?;
                if j.status != cachepal_core::clean::JournalStatus::Running {
                    return None;
                }
                Some(j)
            })
            .collect();
        out.sort_by(|a, b| a.started_at.cmp(&b.started_at));
        out
    }

    fn pending_cleans(&self) -> Value {
        let list: Vec<Value> = self
            .pending_journals()
            .iter()
            .map(|j| {
                json!({
                    "taskId": j.task_id,
                    "startedAt": j.started_at,
                    "movedCount": j.moved_entries().count(),
                    "uncertainCount": j.entries.iter().filter(|e| e.moved.is_empty() && !e.paths.is_empty()).count(),
                    "totalCount": j.entries.len(),
                })
            })
            .collect();
        json!(list)
    }

    fn recover_pending(&mut self) -> Value {
        use cachepal_core::clean;
        let mut rep = json!({"restored": 0, "missing": 0, "failed": 0, "uncertainCount": 0});
        for j in self.pending_journals() {
            rep["uncertainCount"] = json!(
                rep["uncertainCount"].as_i64().unwrap_or(0)
                    + j.entries
                        .iter()
                        .filter(|e| e.moved.is_empty() && !e.paths.is_empty())
                        .count() as i64
            );
            let moved: Vec<_> = j.moved_entries().cloned().collect();
            if !moved.is_empty() {
                let results = vec![clean::CleanOutcome {
                    rule_id: j.task_id.clone(),
                    action: clean::Action::Delete,
                    dry_run: false,
                    paths: vec![],
                    freed_bytes: 0,
                    moved,
                    skipped: vec![],
                }];
                let skips = clean::undo(&results, self.bins.as_ref());
                rep["restored"] = json!(
                    rep["restored"].as_i64().unwrap_or(0) + (results.len() - skips.len()) as i64
                );
                rep["failed"] = json!(rep["failed"].as_i64().unwrap_or(0) + skips.len() as i64);
                if !skips.is_empty() {
                    continue;
                }
            }
            let path = Self::journal_dir().join(format!("{}.json", j.task_id));
            if let Err(e) = clean::discard_journal(&path) {
                log::warn!("recover_pending_discard_failed error={e}");
            }
        }
        rep
    }

    // -----------------------------------------------------------------------
    // 会话跨端同步（对齐 Go services/session_sync.go）
    // -----------------------------------------------------------------------

    fn session_sync_config(&self) -> Value {
        match cachepal_core::sessionsync::load_config() {
            Ok(c) => json!({
                "configured": true, "target": c.target, "passphraseSet": !c.passphrase.is_empty(),
            }),
            Err(_) => json!({"configured": false, "target": "", "passphraseSet": false}),
        }
    }

    fn session_sync_status(&self) -> Value {
        use cachepal_core::sessionsync;
        let local = sessionsync::read_local_summary(&home());
        let mut base = self.session_sync_config();
        base["local"] = serde_json::to_value(&local).unwrap_or(json!({}));
        base["remote"] = json!({});
        if let Ok(c) = sessionsync::load_config() {
            base["remote"] = serde_json::to_value(sessionsync::read_remote_summary(
                std::path::Path::new(&c.target),
            ))
            .unwrap_or(json!({}));
            base["configured"] = json!(true);
            base["target"] = json!(c.target);
            base["passphraseSet"] = json!(true);
        }
        base
    }

    fn session_sync_save(&self, args: &[Value]) -> Value {
        let target = args
            .first()
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let passphrase = args
            .get(1)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let old = cachepal_core::sessionsync::load_config().ok();
        let pass = if passphrase.is_empty() {
            match old.as_ref().filter(|c| !c.passphrase.is_empty()) {
                Some(c) => c.passphrase.clone(),
                None => return json!("passphrase is required on first setup"),
            }
        } else {
            passphrase
        };
        match cachepal_core::sessionsync::save_config(&cachepal_core::sessionsync::SyncConfig {
            schema_version: cachepal_core::sessionsync::SCHEMA_VERSION,
            target,
            passphrase: pass,
        }) {
            Ok(()) => json!(null),
            Err(e) => json!(e),
        }
    }

    fn session_sync_push(&self) -> Value {
        let c = match cachepal_core::sessionsync::load_config() {
            Ok(c) => c,
            Err(e) => return json!({"pushed": [], "skipped": [], "conflicts": [], "errors": [e]}),
        };
        match cachepal_core::sessionsync::push(
            std::path::Path::new(&c.target),
            &c.passphrase,
            &home(),
            chrono::Utc::now(),
        ) {
            Ok(r) => serde_json::to_value(r).unwrap_or_default(),
            Err(e) => json!({"pushed": [], "skipped": [], "conflicts": [], "errors": [e]}),
        }
    }

    fn session_sync_pull(&self) -> Value {
        let c = match cachepal_core::sessionsync::load_config() {
            Ok(c) => c,
            Err(e) => return json!({"restored": [], "skipped": [], "errors": [e]}),
        };
        match cachepal_core::sessionsync::pull(
            std::path::Path::new(&c.target),
            &c.passphrase,
            &home(),
        ) {
            Ok(r) => serde_json::to_value(r).unwrap_or_default(),
            Err(e) => json!({"restored": [], "skipped": [], "errors": [e]}),
        }
    }

    // -----------------------------------------------------------------------
    // 规则覆盖（对齐 Go services/rule_overrides.go）
    // -----------------------------------------------------------------------

    fn expand_rule_dir(dir: &str) -> PathBuf {
        if dir == "~" {
            home()
        } else if let Some(rest) = dir.strip_prefix("~/") {
            home().join(rest)
        } else {
            PathBuf::from(dir)
        }
    }

    fn override_path(dir: &str, id: &str) -> Option<PathBuf> {
        use sha2::{Digest, Sha256};
        let dir = Self::expand_rule_dir(dir.trim());
        if dir.as_os_str().is_empty() || id.trim().is_empty() {
            return None;
        }
        let mut h = Sha256::digest(id.as_bytes());
        let hex: String = h.iter_mut().take(6).map(|b| format!("{b:02x}")).collect();
        Some(dir.join(format!("override-{hex}.toml")))
    }

    fn save_builtin_rule_edit(&self, args: &[Value]) -> Value {
        if !self.settings.allow_builtin_rule_edit {
            return json!("请先在设置中开启「允许修改内置规则」");
        }
        let input = args.first().cloned().unwrap_or(json!({}));
        let id = input
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let Some(original) = cachepal_core::rule::builtin_registry()
            .rules
            .into_iter()
            .find(|r| r.id == id)
        else {
            return json!("只能修改内置规则");
        };
        let name = input
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let category = input
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let risk = input
            .get("risk")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() || category.is_empty() {
            return json!("规则名称或分类不能为空");
        }
        let Ok(parsed_risk) = serde_json::from_value::<cachepal_core::rule::Risk>(json!(risk))
        else {
            return json!("风险等级无效");
        };
        let mut updated = original;
        updated.name = name;
        updated.impact = input
            .get("impact")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        updated.category = category;
        updated.risk = parsed_risk;
        updated.paths = input
            .get("paths")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let Some(path) = Self::override_path(&self.settings.custom_rules_dir, &id) else {
            return json!("自定义规则目录为空");
        };
        let doc = json!({"version": 1, "rules": [updated]});
        let text = toml::to_string_pretty(&doc).unwrap_or_default();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = path.with_extension("toml.tmp");
        if let Err(e) = std::fs::write(&tmp, &text) {
            return json!(e.to_string());
        }
        match std::fs::rename(&tmp, &path) {
            Ok(()) => json!(""),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                json!(e.to_string())
            }
        }
    }

    fn reset_builtin_rule_edit(&self, args: &[Value]) -> Value {
        let id = args.first().and_then(Value::as_str).unwrap_or("");
        let Some(path) = Self::override_path(&self.settings.custom_rules_dir, id) else {
            return json!("");
        };
        match std::fs::remove_file(&path) {
            Ok(()) => json!(""),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!(""),
            Err(e) => json!(e.to_string()),
        }
    }

    fn create_custom_rule(&self, args: &[Value]) -> Value {
        let input = args.first().cloned().unwrap_or(json!({}));
        let dir = Self::expand_rule_dir(&self.settings.custom_rules_dir);
        if dir.as_os_str().is_empty() {
            return json!("自定义规则目录为空");
        }
        let name = input
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let category = input
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let risk = input
            .get("risk")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let mode = input
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() || category.is_empty() {
            return json!("规则名称或分类不能为空");
        }
        let Ok(parsed_risk) = serde_json::from_value::<cachepal_core::rule::Risk>(json!(risk))
        else {
            return json!("风险等级无效");
        };
        if !matches!(mode.as_str(), "contents" | "whole" | "glob") {
            return json!("清理方式无效");
        }
        let paths: Vec<String> = input
            .get("paths")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if paths.is_empty() {
            return json!("请至少填写一条路径");
        }
        let id = format!(
            "custom-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        );
        let rule = json!({
            "id": id,
            "name": name,
            "risk": parsed_risk,
            "regenerable": true,
            "kind": "other",
            "impact": input.get("impact").and_then(Value::as_str).unwrap_or("").trim(),
            "category": category,
            "mode": mode,
            "paths": paths,
        });
        let path = dir.join("custom.toml");
        let mut reg = if path.exists() {
            let raw = std::fs::read_to_string(&path).unwrap_or_default();
            serde_json::from_str::<Value>(&raw).unwrap_or(json!({"version": 1, "rules": []}))
        } else {
            json!({"version": 1, "rules": []})
        };
        let rules = reg["rules"].as_array_mut().unwrap();
        if rules.iter().any(|r| r["id"] == id) {
            return json!(format!("规则 ID 已存在: {id}"));
        }
        rules.push(rule);
        let text = toml::to_string_pretty(&reg).unwrap_or_default();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return json!(e.to_string());
        }
        let tmp = path.with_extension("toml.tmp");
        if let Err(e) = std::fs::write(&tmp, &text) {
            return json!(e.to_string());
        }
        match std::fs::rename(&tmp, &path) {
            Ok(()) => json!(""),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                json!(e.to_string())
            }
        }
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

/// 从选择键生成实际清理候选：整条规则 ID 直接用原候选；子项键只接受
/// 落在候选根内的路径，并替换执行集合，保留原候选的风险与确认语义。
fn select_candidates(
    plan: Plan,
    ids: Option<Vec<String>>,
    policy: &Policy,
) -> Vec<cachepal_core::scan::Candidate> {
    let Some(ids) = ids else {
        return plan.candidates.into_iter().filter(|c| c.selected).collect();
    };
    let mut whole = HashSet::new();
    let mut children: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for id in ids {
        if let Some((rule_id, path)) = id.split_once(CHILD_KEY_SEP) {
            if !path.is_empty() {
                children
                    .entry(rule_id.to_string())
                    .or_default()
                    .push(PathBuf::from(path));
            }
        } else {
            whole.insert(id);
        }
    }
    plan.candidates
        .into_iter()
        .filter_map(|c| {
            if whole.contains(&c.rule_id) {
                return Some(c);
            }
            let paths = children.get(&c.rule_id)?;
            let valid: Vec<String> = paths
                .iter()
                .filter(|p| {
                    c.paths.iter().any(|root| {
                        let root = Path::new(root);
                        p.as_path() == root || p.starts_with(root)
                    }) && policy.check(p).is_ok()
                })
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            if valid.is_empty() {
                return None;
            }
            let mut child = c;
            child.execute_paths = valid;
            child.execution_paths_authoritative = true;
            // 身份校验按 execute_paths 下标配对，替换集合后必须清空。
            child.identities.clear();
            child.size_bytes = child
                .execute_paths
                .iter()
                .filter_map(|p| std::fs::symlink_metadata(Path::new(p)).ok())
                .filter(|m| m.is_file())
                .map(|m| m.len() as i64)
                .sum();
            Some(child)
        })
        .collect()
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

    fn fixture_candidate(root: &Path) -> cachepal_core::scan::Candidate {
        let root_s = root.to_string_lossy().into_owned();
        cachepal_core::scan::Candidate {
            rule_id: "test-child".into(),
            name: "测试子项".into(),
            risk: Risk::Safe,
            kind: cachepal_core::rule::Kind::Cache,
            category: "test".into(),
            vendor: "test".into(),
            paths: vec![root_s.clone()],
            execute_paths: vec![root_s],
            execution_paths_authoritative: true,
            path_mode: cachepal_core::rule::PathMode::Whole,
            command: vec![],
            size_bytes: 8,
            item_count: 2,
            regenerable: true,
            impact: String::new(),
            impact_warning: String::new(),
            selectable: true,
            selected: false,
            needs_review: false,
            path_sizes: vec![],
            guide: vec![],
            no_path_delete: false,
            min_age_days: 0,
            hook: String::new(),
            identities: vec![],
        }
    }

    #[test]
    fn child_roots_come_from_scan_discovery_and_keys_use_front_end_separator() {
        let root =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cp-child-list-test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("nested")).unwrap();
        std::fs::write(root.join("a.bin"), vec![1u8; 8]).unwrap();
        std::fs::write(root.join("nested/b.bin"), vec![2u8; 4]).unwrap();

        let mut e = Engine::new();
        // last_plan 已迁到共享快照（见 ScanSnapshot），测试直接写快照注入夹具。
        write_snapshot().plan = Some(Arc::new(Plan {
            candidates: vec![fixture_candidate(&root)],
            ..Default::default()
        }));
        let value = e.list_children(&[json!("test-child"), json!(""), json!(0), json!(200)]);
        let list = value.as_array().unwrap();
        assert_eq!(list.len(), 2);
        let keys: Vec<&str> = list.iter().map(|v| v["key"].as_str().unwrap()).collect();
        assert!(keys.iter().all(|k| k.starts_with("test-child\u{001f}")));
        assert!(keys.iter().any(|k| k.ends_with("/a.bin")));

        // 快照是进程级共享的，测试结束必须清空，否则会污染并行运行的其它测试。
        write_snapshot().plan = None;
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn child_selection_only_keeps_paths_inside_scanned_root() {
        let root =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cp-child-select-test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("nested")).unwrap();
        let keep = root.join("nested/keep.bin");
        std::fs::write(&keep, vec![1u8; 8]).unwrap();
        let outside = root.with_file_name("cp-child-select-outside.bin");
        std::fs::write(&outside, vec![2u8; 8]).unwrap();

        let e = Engine::new();
        let policy = e.policy();
        let plan = Plan {
            candidates: vec![fixture_candidate(&root)],
            ..Default::default()
        };
        let selected = select_candidates(
            plan,
            Some(vec![
                format!("test-child\u{001f}{}", keep.display()),
                format!("test-child\u{001f}{}", outside.display()),
            ]),
            &policy,
        );
        assert_eq!(selected.len(), 1);
        assert_eq!(
            selected[0].execute_paths,
            vec![keep.to_string_lossy().into_owned()]
        );
        assert!(selected[0].identities.is_empty());

        std::fs::remove_dir_all(&root).unwrap();
        std::fs::remove_file(&outside).unwrap();
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use std::time::SystemTime;

    /// 无缓存时 LastScan 只返回空值，不能触发全量扫描占住引擎锁。
    #[test]
    fn last_scan_without_cache_does_not_scan() {
        let mut e = Engine::new();
        // 快照是进程级共享的，先清空以免其它测试的扫描结果污染断言。
        {
            let mut snapshot = write_snapshot();
            snapshot.plan = None;
            snapshot.summary = None;
        }
        assert_eq!(
            e.dispatch("TaskService.LastScan", vec![]),
            Some(Value::Null)
        );
        assert!(last_scan_summary().is_none());
    }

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

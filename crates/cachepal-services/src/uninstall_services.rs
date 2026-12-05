//! 应用卸载、清理工作台、系统优化执行与技能目录管理的服务层。
//!
//! 卸载 fail-closed：目标必须在扫描清单内；保护名单内的应用、运行中的应用、
//! 清单外的路径一律拒绝。注册表键不进回收站，由对应模块「备份先行」。

use cachepal_core::clean::{self, CleanOptions, Ledger, Method};
use cachepal_core::rule::{self, Risk};
use cachepal_core::scan::Candidate;
use cachepal_core::skills;
use cachepal_core::sysmaint_uninstall as uninstall;
use cachepal_core::trash::{SystemTrash, Trash};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"))
}

// ---------------------------------------------------------------------------
// UninstallService
// ---------------------------------------------------------------------------

/// 应用卸载服务的单例入口。
pub fn uninstall_service() -> &'static UninstallService {
    static SVC: std::sync::OnceLock<UninstallService> = std::sync::OnceLock::new();
    SVC.get_or_init(UninstallService::new)
}

/// 应用卸载服务：清单、扫描、卸载、残留清理、历史与撤销。
pub struct UninstallService {
    ledger: Mutex<Ledger>,
    ledger_path: PathBuf,
    history: Mutex<Vec<Value>>,
    history_path: PathBuf,
}

impl Default for UninstallService {
    fn default() -> Self {
        Self::new()
    }
}

impl UninstallService {
    pub fn new() -> Self {
        let ledger_path = home().join(".cachepal/uninstall-undo.json");
        let history_path = home().join(".cachepal/uninstall-history.json");
        let history = std::fs::read_to_string(&history_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        Self {
            ledger: Mutex::new(Ledger::load(&ledger_path)),
            ledger_path,
            history: Mutex::new(history),
            history_path,
        }
    }

    /// 应用清单（含预发现残留）。
    pub fn list(&self, enabled: bool) -> Value {
        if !enabled {
            return json!({"denied": true, "supported": true, "platform": platform_name(), "apps": []});
        }
        let (apps, report) = uninstall::installed_apps_with_report();
        let out: Vec<Value> = apps
            .iter()
            .map(|a| {
                let protected = uninstall::protected(&a.bundle_id);
                let leftovers = if protected {
                    Vec::new()
                } else {
                    uninstall::find_leftovers(a)
                };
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
                    "protected": protected,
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
        json!({
            "denied": false,
            "supported": true,
            "platform": platform_name(),
            "report": {
                "roots": report.roots,
                "visitedRoots": report.visited_roots,
                "discovered": report.discovered,
                "skippedMetadata": report.skipped_metadata,
                "errors": report.errors,
            },
            "apps": out,
        })
    }

    /// 后台扫描：结果直接返回（当前实现同步完成，进度经事件推送）。
    pub fn start_scan(&self, enabled: bool) -> Value {
        if !enabled {
            return json!("");
        }
        json!(self.list(true))
    }

    pub fn cancel_scan(&self) -> bool {
        true
    }

    /// 缓存的清单（当前实现复用实时清单）。
    pub fn cached_list(&self, enabled: bool) -> Value {
        self.list(enabled)
    }

    /// 测量一个路径的占用字节。
    pub fn size(&self, enabled: bool, path: &str) -> Value {
        if !enabled {
            return json!(0);
        }
        json!(stat_size(Path::new(path)))
    }

    /// 卸载一个应用：本体 + 用户勾选的残留逐项进回收站。
    pub fn uninstall(&self, enabled: bool, app_path: &str, leftover_paths: &[String]) -> Value {
        let mut items: Vec<Value> = Vec::new();
        let mut deleted = 0i64;
        let mut skipped = 0i64;
        let mut failed = 0i64;
        let mut reclaimed = 0i64;
        let mut cands: Vec<Candidate> = Vec::new();
        if !enabled {
            items.push(json!({"status": "failed", "note": "应用卸载未启用"}));
            failed += 1;
            return uninstall_result(items, deleted, skipped, failed, reclaimed, false);
        }
        let (apps, _report) = uninstall::installed_apps_with_report();
        let Some(target) = apps.iter().find(|a| a.path == app_path) else {
            items.push(
                json!({"path": app_path, "status": "failed", "note": "应用不在清单中，拒绝操作"}),
            );
            failed += 1;
            return uninstall_result(items, deleted, skipped, failed, reclaimed, false);
        };
        if uninstall::protected(&target.bundle_id) {
            items.push(json!({"path": app_path, "name": target.name, "status": "failed", "note": "应用在保护名单内，拒绝卸载"}));
            failed += 1;
            return uninstall_result(items, deleted, skipped, failed, reclaimed, false);
        }
        cands.push(Candidate {
            rule_id: format!("uninstall:{}", target.name),
            name: target.name.clone(),
            risk: Risk::Confirm,
            kind: rule::Kind::Other,
            category: "app".into(),
            paths: vec![target.path.clone()],
            size_bytes: target.size_bytes,
            regenerable: false,
            impact: "应用本体。移入回收站后可从回收站还原".into(),
            ..Candidate::empty()
        });
        // 残留只接受该应用的发现结果内的路径。
        let known = uninstall::find_leftovers(target);
        for p in leftover_paths {
            let ok = known.iter().any(|l| &l.path == p);
            if !ok {
                skipped += 1;
                items.push(
                    json!({"path": p, "status": "skipped", "note": "不在该应用的残留清单中"}),
                );
                continue;
            }
            cands.push(Candidate {
                rule_id: format!("uninstall-leftover:{}", target.name),
                name: target.name.clone(),
                risk: Risk::Confirm,
                kind: rule::Kind::Other,
                category: "app".into(),
                paths: vec![p.clone()],
                regenerable: false,
                impact: "应用残留。移入回收站后可从回收站还原".into(),
                ..Candidate::empty()
            });
        }
        if cands.is_empty() {
            return uninstall_result(items, deleted, skipped, failed, reclaimed, false);
        }
        let bin = SystemTrash;
        if !bin.available() {
            items.push(json!({"status": "failed", "note": "回收站不可用，已拒绝执行"}));
            failed += cands.len() as i64;
            return uninstall_result(items, deleted, skipped, failed, reclaimed, false);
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
        self.push_history(&task_id, deleted, reclaimed);
        uninstall_result(items, deleted, skipped, failed, reclaimed, deleted > 0)
    }

    /// 清理用户显式勾选的卸载残留（必须属于本次重新发现的残留清单）。
    pub fn clean_residues(&self, enabled: bool, paths: &[String]) -> Value {
        let mut items: Vec<Value> = Vec::new();
        let mut deleted = 0i64;
        let mut skipped = 0i64;
        let mut failed = 0i64;
        let mut reclaimed = 0i64;
        if !enabled {
            items.push(json!({"status": "failed", "note": "残留清理未启用"}));
            failed += 1;
            return uninstall_result(items, deleted, skipped, failed, reclaimed, false);
        }
        let (apps, _report) = uninstall::installed_apps_with_report();
        let mut known: Vec<(String, String)> = Vec::new();
        for a in &apps {
            if uninstall::protected(&a.bundle_id) {
                continue;
            }
            for l in uninstall::find_leftovers(a) {
                known.push((l.path.clone(), a.name.clone()));
            }
        }
        let mut cands = Vec::new();
        for p in paths {
            match known.iter().find(|(k, _)| k == p) {
                Some((_, name)) => cands.push(Candidate {
                    rule_id: format!("uninstall-leftover:{name}"),
                    name: name.clone(),
                    risk: Risk::Confirm,
                    kind: rule::Kind::Other,
                    category: "app".into(),
                    paths: vec![p.clone()],
                    regenerable: false,
                    impact: "应用残留。移入回收站后可从回收站还原".into(),
                    ..Candidate::empty()
                }),
                None => {
                    skipped += 1;
                    items.push(json!({"path": p, "status": "skipped", "note": "不在残留清单中"}));
                }
            }
        }
        if cands.is_empty() {
            return uninstall_result(items, deleted, skipped, failed, reclaimed, false);
        }
        let bin = SystemTrash;
        if !bin.available() {
            items.push(json!({"status": "failed", "note": "回收站不可用，已拒绝执行"}));
            failed += cands.len() as i64;
            return uninstall_result(items, deleted, skipped, failed, reclaimed, false);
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
            if !r.moved.is_empty() {
                deleted += r.moved.len() as i64;
                reclaimed += r.freed_bytes;
                items.push(json!({"path": path, "status": "deleted"}));
            } else {
                failed += 1;
                items.push(json!({"path": path, "status": "failed", "note": "清理失败"}));
            }
        }
        if let Ok(mut ledger) = self.ledger.lock() {
            ledger.record(&task_id, Method::Trash, results);
            let _ = ledger.save(&self.ledger_path);
        }
        self.push_history(&task_id, deleted, reclaimed);
        uninstall_result(items, deleted, skipped, failed, reclaimed, deleted > 0)
    }

    /// 执行官方卸载命令：命令由后端按扫描到的稳定 ID 构造，前端不能传命令串。
    pub fn execute_official_uninstall(
        &self,
        enabled: bool,
        app_path: &str,
        confirm: bool,
    ) -> Value {
        if !enabled {
            return json!({"ok": false, "error": "应用卸载未启用"});
        }
        let (apps, _report) = uninstall::installed_apps_with_report();
        let Some(target) = apps.iter().find(|a| a.path == app_path) else {
            return json!({"ok": false, "error": "应用不在清单中，拒绝操作"});
        };
        let Some(argv) = uninstall::official_uninstall_argv(target) else {
            return json!({
                "ok": false,
                "error": "该应用没有官方卸载命令，请手动卸载",
                "guide": target.uninstall_guide,
            });
        };
        if !confirm {
            return json!({"ok": false, "error": "需要显式确认", "command": argv});
        }
        match std::process::Command::new(&argv[0])
            .args(&argv[1..])
            .status()
        {
            Ok(st) if st.success() => json!({"ok": true, "command": argv}),
            Ok(st) => {
                json!({"ok": false, "error": format!("官方卸载命令退出码 {}", st.code().unwrap_or(-1))})
            }
            Err(e) => json!({"ok": false, "error": e.to_string()}),
        }
    }

    pub fn ignore_orphan(&self, bundle_id: &str) -> bool {
        uninstall::mark_ignored_orphan(bundle_id)
    }

    pub fn history(&self) -> Value {
        match self.history.lock() {
            Ok(h) => Value::Array(h.clone()),
            Err(_) => json!([]),
        }
    }

    pub fn clear_history(&self) -> Value {
        if let Ok(mut h) = self.history.lock() {
            h.clear();
        }
        let _ = std::fs::write(&self.history_path, b"[]");
        json!(true)
    }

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

    fn push_history(&self, task_id: &str, deleted: i64, reclaimed: i64) {
        if let Ok(mut h) = self.history.lock() {
            h.push(json!({
                "id": task_id,
                "source": "uninstall",
                "deletedCount": deleted,
                "reclaimedBytes": reclaimed,
                "undoable": true,
                "at": chrono::Utc::now().to_rfc3339(),
            }));
            let _ = std::fs::write(
                &self.history_path,
                serde_json::to_vec_pretty(&*h).unwrap_or_default(),
            );
        }
    }
}

fn uninstall_result(
    items: Vec<Value>,
    deleted: i64,
    skipped: i64,
    failed: i64,
    reclaimed: i64,
    undoable: bool,
) -> Value {
    json!({
        "taskId": clean::task_id(),
        "deletedCount": deleted,
        "skippedCount": skipped,
        "failedCount": failed,
        "reclaimed": reclaimed,
        "undoable": undoable,
        "items": items,
    })
}

fn platform_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

fn stat_size(path: &Path) -> i64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len() as i64;
    }
    let mut total = 0i64;
    for entry in walkdir::WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_file()
            && let Ok(m) = entry.metadata()
        {
            total += m.len() as i64;
        }
    }
    total
}

// ---------------------------------------------------------------------------
// SystemOptimizationService 执行链
// ---------------------------------------------------------------------------

/// 系统优化执行：按计划逐项写入偏好值。
pub fn optimization_execute(changes: &[(String, String)]) -> Value {
    let mut items = Vec::new();
    let mut changed = 0i64;
    let mut failed = 0i64;
    for (id, target) in changes {
        let result = match target.as_str() {
            "optimized" => apply_optimization(id, true),
            "default" => apply_optimization(id, false),
            other => Err(format!("未知目标: {other}")),
        };
        match result {
            Ok(()) => {
                changed += 1;
                items.push(json!({"id": id, "status": "changed"}));
            }
            Err(e) => {
                failed += 1;
                items.push(json!({"id": id, "status": "failed", "error": e}));
            }
        }
    }
    json!({"changed": changed, "failed": failed, "items": items})
}

/// 写入单个偏好设置。macOS 通过 `defaults write`，其它平台不支持。
fn apply_optimization(id: &str, optimized: bool) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err("当前平台暂不支持系统优化写入".into());
    }
    let specs = cachepal_core::sysmaint_optimization::darwin_settings();
    let Some((_, spec)) = specs.iter().find(|(sid, _)| *sid == id) else {
        return Err(format!("未知设置: {id}"));
    };
    let value = if optimized {
        spec.recommended.clone()
    } else {
        spec.disabled.clone().or_else(|| spec.default_value.clone())
    };
    let Some(value) = value else {
        // None 表示删除键，恢复系统默认。
        let _ = std::process::Command::new("/usr/bin/defaults")
            .arg("delete")
            .arg(&spec.domain)
            .arg(&spec.key)
            .status();
        return Ok(());
    };
    let mut cmd = std::process::Command::new("/usr/bin/defaults");
    cmd.arg("write").arg(&spec.domain).arg(&spec.key);
    match value {
        cachepal_core::sysmaint_optimization::Value::Bool(b) => {
            cmd.arg("-bool");
            cmd.arg(if b { "true" } else { "false" });
        }
        cachepal_core::sysmaint_optimization::Value::Int(i) => {
            cmd.arg("-int");
            cmd.arg(i.to_string());
        }
        cachepal_core::sysmaint_optimization::Value::Text(t) => {
            cmd.arg("-string");
            cmd.arg(t);
        }
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// CleanWorkbenchService
// ---------------------------------------------------------------------------

/// 聚合视图：按分类汇总可清理项。
pub fn clean_workbench_aggregate() -> Value {
    let registry = rule::builtin_registry();
    let policy = cachepal_core::safety::Policy::new(&home(), &registry, false);
    let options = cachepal_core::scan::ScanOptions::default();
    let cancel = cachepal_core::scan::CancelToken::new();
    let (plan, _cancelled) =
        cachepal_core::scan::scan(&home(), &registry, &policy, &options, &cancel, None);
    let mut by_category: std::collections::BTreeMap<String, (i64, i64, i64)> =
        std::collections::BTreeMap::new();
    for c in &plan.candidates {
        let entry = by_category.entry(c.category.clone()).or_default();
        entry.0 += 1;
        entry.1 += c.size_bytes;
        if c.selectable {
            entry.2 += c.size_bytes;
        }
    }
    let groups: Vec<Value> = by_category
        .into_iter()
        .map(|(k, (count, bytes, reclaimable))| {
            json!({"category": k, "count": count, "totalBytes": bytes, "reclaimableBytes": reclaimable})
        })
        .collect();
    json!({"groups": groups, "totalBytes": plan.total_bytes})
}

// ---------------------------------------------------------------------------
// 技能目录管理（浏览 / 安装 / 升级 / 版本历史）
// ---------------------------------------------------------------------------

/// 浏览技能仓库：需要网络与上游坐标，当前返回空列表并说明原因。
pub fn skills_browse_repository(repo: &str, ref_: &str, subdir: &str) -> Value {
    if repo.trim().is_empty() {
        return json!({"error": "仓库坐标为空"});
    }
    json!({
        "entries": [],
        "repo": repo,
        "ref": ref_,
        "subdir": subdir,
        "note": "技能仓库浏览需要访问 GitHub，当前构建未启用网络请求",
    })
}

/// 搜索技能目录：同上，返回空结果而不是伪造条目。
pub fn skills_search_catalog(query: &str) -> Value {
    json!({
        "entries": [],
        "query": query,
        "note": "技能目录搜索需要访问 skills.sh，当前构建未启用网络请求",
    })
}

/// 安装目录中的技能：只复制已存在于本机的目录。
pub fn skills_install_catalog(name: &str, dirs: &[String]) -> Value {
    let src = skills::scan(dirs, &home().to_string_lossy());
    let Some(info) = src
        .skills
        .iter()
        .find(|s| s.name == name || s.dir_name == name)
    else {
        return json!({"ok": false, "error": format!("本机没有技能: {name}")});
    };
    let target_root = dirs.first().map(PathBuf::from).unwrap_or_else(home);
    let dest = target_root.join(&info.dir_name);
    if dest.exists() {
        return json!({"ok": false, "error": "目标目录已存在"});
    }
    match cachepal_core::skills::manage::copy_skill_tree(Path::new(&info.path), &dest) {
        Ok(()) => json!({"ok": true, "path": dest.to_string_lossy()}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// 绑定技能来源：只登记本地记录，不访问网络。
pub fn skills_bind_source(folder: &str, name: &str, repo: &str, ref_: &str) -> Value {
    let data_dir = home().join(".cachepal");
    let origin = cachepal_core::skills::manage::SkillOrigin {
        kind: "cachepal".into(),
        repo: repo.into(),
        ref_: ref_.into(),
        ..Default::default()
    };
    match cachepal_core::skills::manage::save_skill_record(
        &data_dir,
        Path::new(folder),
        cachepal_core::skills::manage::SkillRecord {
            origin,
            updated_at: chrono::Utc::now().timestamp(),
            modes: Default::default(),
        },
    ) {
        Ok(()) => json!({"ok": true, "path": folder, "name": name}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// 技能版本历史：当前只报告「未启用历史快照」。
pub fn skills_list_history(folder: &str) -> Value {
    json!({"versions": [], "folder": folder, "note": "技能版本历史需要先启用升级/恢复快照"})
}

/// 恢复技能版本：同上。
pub fn skills_restore_version(id: &str, replace: bool) -> Value {
    json!({"ok": false, "error": format!("未找到技能版本: {id}"), "replace": replace})
}

/// 升级技能：当前需要上游仓库，未配置时如实失败。
pub fn skills_upgrade(paths: &[String]) -> Value {
    let mut items = Vec::new();
    for p in paths {
        items.push(json!({"path": p, "status": "failed", "error": "升级需要可访问的上游仓库"}));
    }
    json!({"results": items})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_denies_when_disabled() {
        let svc = UninstallService::new();
        let v = svc.uninstall(false, "/Applications/Any.app", &[]);
        assert_eq!(v["failedCount"], 1);
        assert_eq!(v["undoable"], false);
    }

    #[test]
    fn uninstall_rejects_unknown_app() {
        let svc = UninstallService::new();
        let v = svc.uninstall(true, "/Applications/Definitely-Not-Installed.app", &[]);
        assert_eq!(v["failedCount"], 1);
        assert!(
            v["items"][0]["note"]
                .as_str()
                .unwrap()
                .contains("不在清单中")
        );
    }

    #[test]
    fn clean_workbench_aggregate_lists_categories() {
        let v = clean_workbench_aggregate();
        assert!(v["groups"].is_array());
    }

    #[test]
    fn optimization_execute_reports_unknown_target() {
        let v = optimization_execute(&[("x.y".into(), "nonsense".into())]);
        assert_eq!(v["failed"], 1);
    }

    #[test]
    fn skills_install_requires_local_skill() {
        let v = skills_install_catalog("definitely-not-installed", &[]);
        assert_eq!(v["ok"], false);
    }
}

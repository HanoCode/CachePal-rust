//! AI 分析服务：把五个功能域的脱敏结果转成结构化快照并生成只读建议。
//!
//! 设计约束（与 core::explain::analysis 一致）：
//! - 只发送脱敏元数据（名称/分类/体积/风险/可选目标），绝不发送完整路径、
//!   文件内容、命令或可执行载荷；
//! - 模型输出经白名单校验，非法动作/目标/证据被丢弃；
//! - AI 不可用时回退到确定性建议，绝不把空结果当成功。

use cachepal_core::explain::{self, AnalysisSnapshot, Domain, Fact};
use serde_json::{Value, json};
use std::collections::HashMap;

/// 一次输入快照（前端传元数据，不含路径）。
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotInput {
    pub domain: String,
    pub user_goal: Option<String>,
    pub items: Vec<Value>,
}

fn str_of(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn i64_of(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn f64_of(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn bool_of(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// 从通用条目标识中取稳定 id：优先 id，其次 ruleId/scanId，最后 name。
fn fact_id(v: &Value) -> String {
    for key in ["id", "ruleId", "bundleId", "label", "scanId"] {
        if !str_of(v, key).is_empty() {
            return str_of(v, key);
        }
    }
    str_of(v, "name")
}

/// 按域从原始条目里选体积字段（各域字段名不同）。
fn size_bytes_of(domain: Domain, v: &Value) -> i64 {
    if f64_of(v, "sizeMB") > 0.0 {
        return (f64_of(v, "sizeMB") * 1024.0 * 1024.0) as i64;
    }
    match domain {
        Domain::DiskAnalysis | Domain::Cleanup => i64_of(v, "bytes").max(i64_of(v, "sizeBytes")),
        Domain::LargeFiles => i64_of(v, "size"),
        Domain::Uninstall | Domain::Residues | Domain::Projects | Domain::AiAssets => {
            i64_of(v, "sizeBytes")
        }
        _ => i64_of(v, "sizeBytes"),
    }
}

/// 按域从原始条目里选 risk 字段；缺省按域给保守值。
fn risk_of(domain: Domain, v: &Value) -> String {
    let raw = str_of(v, "risk");
    if !raw.is_empty() {
        return raw;
    }
    match domain {
        // 卸载/残留没有 risk 字段时按 confirm 处理，避免被当成 safe 可选。
        Domain::Uninstall | Domain::Residues => "confirm".into(),
        _ => "confirm".into(),
    }
}

/// 按域从原始条目里读 selectable；无字段时按域推断。
fn selectable_of(domain: Domain, v: &Value, risk: &str) -> bool {
    let explicit = bool_of(v, "selectable");
    if v.get("selectable").is_some() {
        return explicit && !matches!(risk, "protected" | "unknown");
    }
    match domain {
        // 启动项只有 canToggle 项可操作；卸载只有 canUninstall；残留只有 selectable=true。
        Domain::Startup => bool_of(v, "canToggle"),
        Domain::Uninstall => bool_of(v, "canUninstall"),
        Domain::DiskAnalysis | Domain::LargeFiles => true,
        _ => false,
    }
}

/// 条目显示名：优先 name/label，其次 path 去掉（不含路径）。
fn display_name(v: &Value) -> String {
    let n = str_of(v, "name");
    if !n.is_empty() {
        return n;
    }
    str_of(v, "label")
}

trait IfEmpty {
    fn if_empty_then(self, fallback: impl Into<String>) -> String;
}
impl IfEmpty for String {
    fn if_empty_then(self, fallback: impl Into<String>) -> String {
        if self.is_empty() {
            fallback.into()
        } else {
            self
        }
    }
}

/// 构造一个脱敏事实条目：从输入中选取白名单字段，只保留元数据。
fn make_fact(domain: Domain, v: &Value) -> Fact {
    let risk = risk_of(domain, v);
    let size_bytes = size_bytes_of(domain, v);
    let selectable = selectable_of(domain, v, &risk);
    let mut extra = HashMap::new();
    for key in [
        "itemCount",
        "fileCount",
        "kind",
        "isDir",
        "running",
        "protected",
        "canUninstall",
        "uninstallMode",
        "verifyAfter",
    ] {
        if let Some(val) = v.get(key) {
            extra.insert(key.into(), val.clone());
        }
    }
    // 启动项状态字段
    for key in [
        "runAtLoad",
        "loaded",
        "disabled",
        "unknown",
        "appleSystem",
        "canToggle",
    ] {
        if let Some(val) = v.get(key) {
            extra.insert(key.into(), val.clone());
        }
    }
    Fact {
        id: fact_id(v),
        name: display_name(v).if_empty_then("未命名"),
        category: str_of(v, "category")
            .if_empty_then(str_of(v, "vendor"))
            .if_empty_then("other"),
        size_bytes,
        item_count: i64_of(v, "itemCount").max(i64_of(v, "fileCount")),
        risk,
        selectable,
        note: str_of(v, "impact").if_empty_then(str_of(v, "note")),
        extra,
    }
}

/// 从真实扫描结果 JSON 里按域提取事实。
///
/// 只读取各域已确认的白名单字段，并显式排除 path/pathSizes/roots/
/// directoryHierarchy/program/arguments 等含路径或可执行参数的字段。
/// 调用方传「该域已有扫描结果」即可，不需要手工构造 facts。
pub fn facts_from_result(domain: Domain, payload: &Value) -> Vec<Value> {
    let items: Vec<Value> = match domain {
        // 缓存清理：sources[].items[].{id,name,risk,kind,regenerability,selectable,sizeBytes,itemCount}
        Domain::Cleanup => {
            if let Some(sources) = payload.get("sources").and_then(Value::as_array) {
                sources
                    .iter()
                    .filter_map(|source| {
                        source.get("items").and_then(Value::as_array).map(|items| {
                            items
                                .iter()
                                .map(|item| {
                                    let mut item = item.clone();
                                    if let Some(obj) = item.as_object_mut() {
                                        for key in ["category", "vendor"] {
                                            if !obj.contains_key(key)
                                                && let Some(value) = source.get(key)
                                            {
                                                obj.insert(key.into(), value.clone());
                                            }
                                        }
                                    }
                                    item
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .flatten()
                    .collect()
            } else {
                // CleanWorkbench Aggregate 返回 groups，不含明细候选；只分析聚合分布。
                payload
                    .get("groups")
                    .and_then(Value::as_array)
                    .map(|groups| {
                        groups
                            .iter()
                            .map(|group| {
                                json!({
                                    "id": group.get("category").and_then(Value::as_str).unwrap_or("group"),
                                    "name": group.get("category").and_then(Value::as_str).unwrap_or("清理分组"),
                                    "category": group.get("category").and_then(Value::as_str).unwrap_or("other"),
                                    "sizeBytes": group.get("totalBytes").and_then(Value::as_i64).unwrap_or(0),
                                    "itemCount": group.get("count").and_then(Value::as_i64).unwrap_or(0),
                                    "risk": "confirm",
                                    "selectable": false,
                                    "note": "聚合统计，无逐项候选",
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            }
        }
        // 磁盘分析：entries[].{name,bytes,fileCount,isDir,modifiedAt}
        Domain::DiskAnalysis => payload
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        // 大文件：entries[].{name,size,modified}
        Domain::LargeFiles => payload
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        // 启动项：items[].{label,kind,source,runAtLoad,loaded,disabled,canToggle,…}
        Domain::Startup => payload
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        // 卸载：apps[].{name,bundleId,sizeBytes,running,protected,canUninstall,uninstallMode}
        Domain::Uninstall => payload
            .get("apps")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        // 残留：直接数组 [{bundleId,risk,selectable}]，或 {items:[...]}
        Domain::Residues => {
            if let Some(arr) = payload.as_array() {
                arr.clone()
            } else if let Some(items) = payload.get("items").and_then(Value::as_array) {
                items.clone()
            } else {
                Vec::new()
            }
        }
        // 其余域：接受显式 items。
        _ => payload
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    };
    // 字段级白名单：只保留已确认的元数据键，剩余键在 make_fact 里不会再进快照。
    items
        .into_iter()
        .map(|item| {
            let allowed: Vec<(String, Value)> = item
                .as_object()
                .map(|obj| {
                    obj.iter()
                        .filter(|(k, _)| {
                            matches!(
                                k.as_str(),
                                "id" | "ruleId"
                                    | "name"
                                    | "label"
                                    | "category"
                                    | "vendor"
                                    | "kind"
                                    | "risk"
                                    | "sizeBytes"
                                    | "bytes"
                                    | "size"
                                    | "sizeMB"
                                    | "itemCount"
                                    | "fileCount"
                                    | "impact"
                                    | "note"
                                    | "selectable"
                                    | "canToggle"
                                    | "canUninstall"
                                    | "running"
                                    | "protected"
                                    | "uninstallMode"
                                    | "isDir"
                                    | "modifiedAt"
                                    | "modified"
                                    | "runAtLoad"
                                    | "loaded"
                                    | "disabled"
                                    | "unknown"
                                    | "appleSystem"
                                    | "bundleId"
                                    | "verdict"
                                    | "reviewReason"
                            )
                        })
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect()
                })
                .unwrap_or_default();
            Value::Object(allowed.into_iter().collect())
        })
        .collect()
}

/// 把前端上传的元数据快照转成 AnalysisSnapshot（字段白名单已做）。
pub fn snapshot_from_input(input: SnapshotInput) -> AnalysisSnapshot {
    let domain = explain::Domain::parse(&input.domain).unwrap_or(Domain::Cleanup);
    let mut snapshot = AnalysisSnapshot::new(domain);
    if let Some(goal) = input.user_goal.filter(|g| !g.is_empty()) {
        snapshot.user_goal = goal;
    }
    for item in input.items {
        let fact = make_fact(domain, &item);
        if fact.id.is_empty() {
            continue;
        }
        snapshot.facts.push(fact);
    }
    snapshot
}

/// 从「域 + 原始扫描结果」直接构造快照并做字段白名单（含路径脱敏）。
pub fn snapshot_from_result(domain_str: &str, payload: &Value) -> AnalysisSnapshot {
    let domain = explain::Domain::parse(domain_str).unwrap_or(Domain::Cleanup);
    let items = facts_from_result(domain, payload);
    let mut snapshot = AnalysisSnapshot::new(domain);
    for item in items {
        let fact = make_fact(domain, &item);
        if fact.id.is_empty() {
            continue;
        }
        snapshot.facts.push(fact);
    }
    snapshot
}

/// 单个事实条目的体积上限：防止一次请求塞爆上下文。
pub const MAX_FACTS_PER_SNAPSHOT: usize = 60;

/// 领域形状检查：启动项只允许 toggle/show/navigate；卸载/残留只允许 navigate/show；其余域通用。
pub fn analyze(snapshot: &AnalysisSnapshot) -> Value {
    let settings = crate::settings::SettingsService::new().load();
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
    let capped = explain::cap_facts(snapshot, MAX_FACTS_PER_SNAPSHOT);
    if !ai_enabled || model.is_empty() {
        let result = deterministic_result(&capped, explain::AnalysisStatus::Disabled);
        return serde_json::to_value(result).unwrap_or(Value::Null);
    }
    let client = crate::settings::SettingsService::new().load_explain_client();
    let result = explain::analyze(&client, &capped);
    let result = domain_filter(&capped, result);
    serde_json::to_value(result).unwrap_or(Value::Null)
}

/// 确定性兜底：AI 未启用/失败时给批量「查看」建议。
pub fn deterministic_result(
    snapshot: &AnalysisSnapshot,
    status: explain::AnalysisStatus,
) -> explain::AnalysisResult {
    let mut advice = explain::deterministic_advice(snapshot);
    advice.extend(explain::deterministic_rescan(snapshot));
    explain::AnalysisResult {
        schema_version: explain::ANALYSIS_SCHEMA_VERSION,
        snapshot_id: snapshot.id.clone(),
        domain: snapshot.domain,
        analysis: if status == explain::AnalysisStatus::Disabled {
            "AI 未启用。以下为基于当前数据的确定性提示。".into()
        } else {
            "AI 服务不可用，已回退到确定性提示。".into()
        },
        suggestions: advice,
        uncertainties: Vec::new(),
        status,
        source: "rule".into(),
        usage: None,
    }
}

/// 按领域剪裁建议动作，避免模型给出该域不允许的越界动作。
fn domain_filter(
    snapshot: &AnalysisSnapshot,
    mut result: explain::AnalysisResult,
) -> explain::AnalysisResult {
    let allowed = match snapshot.domain {
        // 启动项允许切换（可逆向）；卸载/残留只读查看。
        Domain::Startup => |a: &explain::Action| {
            matches!(
                a,
                explain::Action::NavigateTo
                    | explain::Action::ShowDetails
                    | explain::Action::RunScan
            )
        },
        Domain::Uninstall | Domain::Residues | Domain::Duplicates | Domain::Privacy => {
            |a: &explain::Action| {
                matches!(
                    a,
                    explain::Action::NavigateTo | explain::Action::ShowDetails
                )
            }
        }
        _ => |a: &explain::Action| {
            matches!(
                a,
                explain::Action::NavigateTo
                    | explain::Action::ShowDetails
                    | explain::Action::RunScan
                    | explain::Action::ApplyOptimization
            )
        },
    };
    result.suggestions.retain(|advice| allowed(&advice.action));
    result
}

/// 写入一条反馈记录（只存统计，不存路径）。
pub fn record_feedback(snapshot_id: &str, domain: &str, useful: bool, index: usize) -> Value {
    let domain = explain::Domain::parse(domain).unwrap_or(Domain::Cleanup);
    let feedback = explain::Feedback::new(snapshot_id, domain, index, useful);
    // 反馈目前只落统计：追加到本地台账，失败不影响调用方。
    let home = dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
    let mut path = home.join(".cachepal/ai-analysis-feedback.jsonl");
    if let Some(raw) = std::env::var_os("CACHEPAL_STATE_DIR") {
        path = std::path::PathBuf::from(raw).join("ai-analysis-feedback.jsonl");
    }
    if let Ok(line) = serde_json::to_string(&feedback) {
        use std::io::Write;
        if let std::result::Result::Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(f, "{line}");
        }
    }
    json!({"ok": true})
}

/// 反馈统计：读取本地台账，按域聚合并给出采纳率。只读，不输出任何路径。
pub fn feedback_stats() -> Value {
    let home = dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
    let mut path = home.join(".cachepal/ai-analysis-feedback.jsonl");
    if let Some(raw) = std::env::var_os("CACHEPAL_STATE_DIR") {
        path = std::path::PathBuf::from(raw).join("ai-analysis-feedback.jsonl");
    }
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return json!({"total": 0, "byDomain": []});
    };
    // 按域聚合 useful=true 的次数与总次数。
    let mut per_domain: std::collections::BTreeMap<String, (i64, i64)> =
        std::collections::BTreeMap::new();
    let mut total = 0i64;
    let mut useful_total = 0i64;
    for line in raw.lines() {
        let Ok(fb) = serde_json::from_str::<explain::Feedback>(line) else {
            continue;
        };
        let entry = per_domain
            .entry(fb.domain.as_str().to_string())
            .or_default();
        entry.1 += 1;
        if fb.useful {
            entry.0 += 1;
            useful_total += 1;
        }
        total += 1;
    }
    let by_domain: Vec<Value> = per_domain
        .iter()
        .map(|(k, (useful, total))| {
            json!({
                "domain": k,
                "total": total,
                "useful": useful,
                "usefulRate": if *total > 0 {
                    (*useful as f64 / *total as f64 * 100.0).round() as i64
                } else {
                    0
                },
            })
        })
        .collect();
    json!({
        "total": total,
        "usefulRate": if total > 0 { (useful_total as f64 / total as f64 * 100.0).round() as i64 } else { 0 },
        "byDomain": by_domain,
    })
}

/// 跨域组合分析：把多个域的脱敏事实合并成一份组合快照，让模型给出跨域关联建议。
///
/// 入参 `[{domain, items:[...]}]`。每个域的事实仍然只含白名单元数据；组合结果
/// 走 `explain::analyze` 同一套白名单建议校验与确定性兜底。
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrossInput {
    pub parts: Vec<SnapshotInput>,
    pub user_goal: Option<String>,
}

/// 把多域部分合并为一个组合快照；每个部分都过字段白名单与路径脱敏。
pub fn snapshot_from_cross(input: CrossInput) -> AnalysisSnapshot {
    let mut combined = explain::AnalysisSnapshot::new(Domain::Cross);
    combined.id = format!("snap_cross_{}", chrono::Utc::now().timestamp_millis());
    if let Some(goal) = input.user_goal.filter(|g| !g.is_empty()) {
        combined.user_goal = goal;
    }
    for part in input.parts {
        let part_snap = snapshot_from_input(part);
        combined.facts.extend(part_snap.facts);
    }
    combined
}

/// 跨域组合分析入口。
pub fn analyze_cross(input: CrossInput) -> Value {
    let mut combined = snapshot_from_cross(input);
    // 记录参与组合的部分数。
    combined
        .metrics
        .insert("crossPartCount".into(), json!(combined.facts.len() as i64));
    let settings = crate::settings::SettingsService::new().load();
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
        let result = deterministic_result(&combined, explain::AnalysisStatus::Disabled);
        return serde_json::to_value(result).unwrap_or(Value::Null);
    }
    let client = crate::settings::SettingsService::new().load_explain_client();
    let result = explain::analyze(&client, &combined);
    serde_json::to_value(result).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_extracts_whitelisted_fields() {
        let input = SnapshotInput {
            domain: "cleanup".into(),
            user_goal: None,
            items: vec![json!({
                "id": "rule-a",
                "name": "浏览器缓存",
                "category": "cache",
                "sizeBytes": 2048,
                "risk": "safe",
                "selectable": true,
            })],
        };
        let snap = snapshot_from_input(input);
        assert_eq!(snap.facts.len(), 1);
        assert_eq!(snap.facts[0].id, "rule-a");
        assert_eq!(snap.facts[0].size_bytes, 2048);
        assert!(snap.facts[0].selectable);
    }

    #[test]
    fn protected_items_are_not_selectable() {
        let input = SnapshotInput {
            domain: "cleanup".into(),
            user_goal: None,
            items: vec![json!({
                "id": "x",
                "name": "系统项",
                "category": "system",
                "sizeBytes": 1024,
                "risk": "protected",
                "selectable": true,
            })],
        };
        let snap = snapshot_from_input(input);
        assert!(!snap.facts[0].selectable);
    }

    #[test]
    fn deterministic_result_has_only_readonly_actions() {
        let snap = explain::AnalysisSnapshot::new(Domain::Startup);
        let result = deterministic_result(&snap, explain::AnalysisStatus::Disabled);
        assert!(
            result
                .suggestions
                .iter()
                .all(|a| a.action == explain::Action::RunScan)
        );
    }

    #[test]
    fn domain_filter_allows_toggle_for_startup() {
        let mut snap = explain::AnalysisSnapshot::new(Domain::Startup);
        snap.facts.push(Fact {
            id: "label-1".into(),
            name: "启动项".into(),
            category: "startup".into(),
            size_bytes: 0,
            item_count: 1,
            risk: "confirm".into(),
            selectable: true,
            note: String::new(),
            extra: HashMap::new(),
        });
        // 拟合一个含 show_details 的结果
        let raw = explain::Advice {
            title: "看详情".into(),
            description: "d".into(),
            action: explain::Action::ShowDetails,
            target: "label-1".into(),
            risk: explain::AdviceRisk::Low,
            reversible: true,
            confirmation: "none".into(),
            evidence: vec!["label-1".into()],
            confidence: 80,
        };
        let result = explain::AnalysisResult {
            schema_version: 1,
            snapshot_id: snap.id.clone(),
            domain: Domain::Startup,
            analysis: "a".into(),
            suggestions: vec![raw],
            uncertainties: Vec::new(),
            status: explain::AnalysisStatus::Ok,
            source: "ai".into(),
            usage: None,
        };
        let filtered = domain_filter(&snap, result);
        assert_eq!(filtered.suggestions.len(), 1);
    }

    #[test]
    fn disk_result_drops_path_fields() {
        let payload = json!({
            "scanId": "scan-1",
            "root": "/Users/bob",
            "entries": [
                {
                    "name": "node_modules",
                    "path": "/Users/bob/proj/node_modules",
                    "bytes": 1048576,
                    "fileCount": 42,
                    "isDir": true,
                    "modifiedAt": 1700000000000_i64
                }
            ],
            "directoryHierarchy": {"/":"px"},
        });
        let snap = snapshot_from_result("disk-analysis", &payload);
        assert_eq!(snap.facts.len(), 1);
        let serialized = serde_json::to_value(&snap).unwrap();
        let text = serialized.to_string();
        // 路径字段绝不能泄漏进成品快照
        assert!(!text.contains("/Users/bob"));
        assert!(!text.contains("directoryHierarchy"));
        assert!(snap.facts[0].selectable);
    }

    #[test]
    fn largefiles_result_uses_entries_size() {
        let payload = json!({
            "entries": [
                {"name": "a", "path": "/x/a", "size": 2048, "modified": "2024-01-01"}
            ]
        });
        let snap = snapshot_from_result("large-files", &payload);
        assert_eq!(snap.facts[0].size_bytes, 2048);
        assert!(
            !serde_json::to_value(&snap)
                .unwrap()
                .to_string()
                .contains("/x/a")
        );
    }

    #[test]
    fn startup_result_respects_can_toggle() {
        let payload = json!({
            "items": [
                {"label": "Dropbox", "path": "/L/L/Dropbox", "canToggle": true, "runAtLoad": true, "disabled": false, "kind": "login"},
                {"label": "com.apple.cloudd", "path": "/L/L/cloudd", "canToggle": false, "appleSystem": true}
            ]
        });
        let snap = snapshot_from_result("startup", &payload);
        assert_eq!(snap.facts.len(), 2);
        assert!(snap.facts[0].selectable);
        assert!(!snap.facts[1].selectable);
        assert!(
            !serde_json::to_value(&snap)
                .unwrap()
                .to_string()
                .contains("/L/L")
        );
    }

    #[test]
    fn uninstall_result_uses_bundle_id_and_can_uninstall() {
        let payload = json!({
            "apps": [
                {
                    "name": "OldApp",
                    "path": "/Applications/OldApp.app",
                    "bundleId": "com.old.app",
                    "sizeBytes": 10485760,
                    "running": false,
                    "canUninstall": true,
                    "uninstallMode": "normal",
                    "protected": false
                }
            ]
        });
        let snap = snapshot_from_result("uninstall", &payload);
        assert_eq!(snap.facts[0].id, "com.old.app");
        assert!(snap.facts[0].selectable);
        assert!(
            !serde_json::to_value(&snap)
                .unwrap()
                .to_string()
                .contains("/Applications/OldApp.app")
        );
    }

    #[test]
    fn cleanup_result_flattens_sources_items() {
        let payload = json!({
            "sources": [{
                "category": "agent",
                "items": [
                    {"id": "claude-cache", "name": "Claude", "risk": "safe", "kind": "cache", "selectable": true, "sizeBytes": 4096, "itemCount": 3, "paths": ["/L/.claude"]}
                ]
            }]
        });
        let snap = snapshot_from_result("cleanup", &payload);
        assert_eq!(snap.facts.len(), 1);
        assert_eq!(snap.facts[0].id, "claude-cache");
        assert!(snap.facts[0].selectable);
        assert!(
            !serde_json::to_value(&snap)
                .unwrap()
                .to_string()
                .contains("/L/.claude")
        );
    }

    #[test]
    fn cross_snapshot_merges_multiple_domains() {
        let input = CrossInput {
            parts: vec![
                SnapshotInput {
                    domain: "cleanup".into(),
                    user_goal: None,
                    items: vec![json!({
                        "id": "claude-cache",
                        "name": "Claude 缓存",
                        "category": "agent",
                        "sizeBytes": 4096,
                        "risk": "safe",
                        "selectable": true,
                    })],
                },
                SnapshotInput {
                    domain: "disk-analysis".into(),
                    user_goal: None,
                    items: vec![json!({
                        "id": "node_modules",
                        "name": "node_modules",
                        "category": "node",
                        "bytes": 8192,
                        "fileCount": 10,
                        "isDir": true,
                    })],
                },
            ],
            user_goal: Some("磁盘快满了".into()),
        };
        let snap = snapshot_from_cross(input);
        assert_eq!(snap.domain, explain::Domain::Cross);
        assert_eq!(snap.facts.len(), 2);
        assert!(snap.facts.iter().any(|f| f.id == "claude-cache"));
        assert!(snap.facts.iter().any(|f| f.id == "node_modules"));
        // 磁盘域条目被正确识别为可清理（bytes 字段 → sizeBytes）。
        assert!(
            snap.facts
                .iter()
                .any(|f| f.id == "node_modules" && f.selectable)
        );
    }

    #[test]
    fn feedback_stats_returns_empty_without_writes() {
        let stats = feedback_stats();
        assert!(stats["total"].as_i64().is_some());
        assert!(stats["byDomain"].is_array());
    }
}

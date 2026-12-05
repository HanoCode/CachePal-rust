//! MCP server（stdio 传输）。
//!
//! 设计约束：只暴露「读」和「受闸门约束的写」两类能力，agent 无法凭空
//! 构造删除路径；所有删除仍然走 core 的 policy → risk → veto → identity →
//! trash 链路。协议只覆盖客户端真正会用到的子集：initialize / ping /
//! tools/list / tools/call / notifications。

use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use cachepal_core::clean::{self, CleanOptions, Method};
use cachepal_core::rule::{self, Registry, Risk};
use cachepal_core::safety::Policy;
use cachepal_core::scan::{self, CancelToken, ScanOptions};
use cachepal_core::trash::SystemTrash;
use cachepal_core::mcp_grant;

/// 服务端最高支持的 MCP 版本；客户端请求较旧版本时按请求回显。
const PROTOCOL_VERSION: &str = "2025-06-18";
const SUPPORTED_VERSIONS: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18"];
/// 一次 clean 调用允许的规则数上限，防止 agent 用一次调用塞爆上下文。
const MAX_CLEAN_RULES: usize = 40;
/// 单次返回的候选上限。
const MAX_SCAN_CANDIDATES: usize = 200;
/// 每次调用返回的路径条数上限（agent 只需要判断位置）。
const MAX_PATHS_PER_CANDIDATE: usize = 3;
/// plan token 有效期。
const PLAN_TTL: Duration = Duration::from_secs(600);

const CODE_PARSE_ERROR: i64 = -32700;
const CODE_METHOD_NOT_FOUND: i64 = -32601;

/// 入口：`cachepal mcp`。未知子命令返回用法错误。
pub fn run(args: &[String]) -> i32 {
    if let Some(sub) = args.first() {
        match sub.as_str() {
            "config" => return print_client_config(args[1..].first().map(|s| s.as_str())),
            other => {
                eprintln!("cachepal mcp: unknown subcommand {other:?}");
                return 3;
            }
        }
    }
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut server = Server::new(stdin.lock(), stdout.lock());
    server.serve()
}

/// 打印 MCP 客户端接入配置（不写文件）。
fn print_client_config(client: Option<&str>) -> i32 {
    let client = client.unwrap_or("all");
    let block = |name: &str| {
        json!({
            "mcpServers": {
                name: {
                    "command": "cachepal",
                    "args": ["mcp"],
                }
            }
        })
    };
    let out = match client {
        "claude" => block("cachepal"),
        "codex" => block("cachepal"),
        "cursor" => block("cachepal"),
        _ => {
            json!({"claude": block("cachepal"), "codex": block("cachepal"), "cursor": block("cachepal")})
        }
    };
    match serde_json::to_string_pretty(&out) {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(e) => {
            eprintln!("cachepal mcp config: {e}");
            4
        }
    }
}

struct PlanItem {
    rule_id: String,
    /// 候选的全部执行路径（token 必须覆盖它们全部）。
    paths: Vec<String>,
    size: i64,
}

struct PlanRecord {
    items: HashMap<String, PlanItem>,
    expires: Instant,
}

#[derive(Default)]
struct PlanStore {
    records: HashMap<String, PlanRecord>,
}

impl PlanStore {
    /// 为一次计划签发 token，并顺带清理过期记录。
    fn issue(&mut self, items: Vec<PlanItem>) -> String {
        let now = Instant::now();
        self.records.retain(|_, v| now < v.expires);
        let mut map = HashMap::new();
        for it in items {
            map.insert(it.rule_id.clone(), it);
        }
        let token = new_token();
        self.records.insert(
            token.clone(),
            PlanRecord {
                items: map,
                expires: now + PLAN_TTL,
            },
        );
        token
    }

    fn lookup(&self, token: &str) -> Option<&PlanRecord> {
        self.records.get(token)
    }
}

fn new_token() -> String {
    use std::io::Read as _;
    let mut b = [0u8; 12];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut b);
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub struct Server<R: BufRead, W: Write> {
    input: R,
    output: W,
    plans: Mutex<PlanStore>,
    write_lock: Mutex<()>,
}

impl<R: BufRead, W: Write> Server<R, W> {
    pub fn new(input: R, output: W) -> Self {
        Self {
            input,
            output,
            plans: Mutex::new(PlanStore::default()),
            write_lock: Mutex::new(()),
        }
    }

    /// 读取 JSON-RPC 消息直到 EOF；通知（无 id）不产生响应。
    pub fn serve(&mut self) -> i32 {
        let mut line = String::new();
        loop {
            line.clear();
            match self.input.read_line(&mut line) {
                Ok(0) | Err(_) => return 0,
                Ok(_) => {}
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
                self.write_error(Value::Null, CODE_PARSE_ERROR, "parse error");
                continue;
            };
            let id = msg.get("id").cloned();
            let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
            let params = msg.get("params").cloned().unwrap_or(Value::Null);
            if id.is_none() {
                // 通知：无需响应。
                continue;
            }
            let id = id.unwrap();
            match method {
                "initialize" => {
                    let requested = params
                        .get("protocolVersion")
                        .and_then(Value::as_str)
                        .unwrap_or(PROTOCOL_VERSION);
                    let version = if SUPPORTED_VERSIONS.contains(&requested) {
                        requested
                    } else {
                        PROTOCOL_VERSION
                    };
                    self.write_result(
                        id,
                        json!({
                            "protocolVersion": version,
                            "capabilities": {"tools": {"listChanged": false}},
                            "serverInfo": {"name": "cachepal", "version": env!("CARGO_PKG_VERSION")},
                        }),
                    );
                }
                "ping" => self.write_result(id, json!({})),
                "tools/list" => self.write_result(id, json!({"tools": tool_defs()})),
                "tools/call" => {
                    let name = params
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
                    match self.call_tool(&name, &arguments) {
                        Ok(value) => {
                            // 工具级错误用 isError=true 交给模型，而不是协议层错误。
                            self.write_result(
                                id,
                                json!({
                                    "content": [{"type": "text", "text": serde_json::to_string_pretty(&value).unwrap_or_default()}],
                                    "isError": false,
                                }),
                            );
                        }
                        Err(msg) => {
                            self.write_result(
                                id,
                                json!({
                                    "content": [{"type": "text", "text": msg}],
                                    "isError": true,
                                }),
                            );
                        }
                    }
                }
                "resources/list" => self.write_result(id, json!({"resources": []})),
                "prompts/list" => self.write_result(id, json!({"prompts": []})),
                other => {
                    self.write_error(
                        id,
                        CODE_METHOD_NOT_FOUND,
                        &format!("method not found: {other}"),
                    );
                }
            }
        }
    }

    fn write_result(&mut self, id: Value, result: Value) {
        let msg = json!({"jsonrpc": "2.0", "id": id, "result": result});
        self.write_message(&msg);
    }

    fn write_error(&mut self, id: Value, code: i64, message: &str) {
        let msg = json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}});
        self.write_message(&msg);
    }

    fn write_message(&mut self, msg: &Value) {
        let _g = self.write_lock.lock();
        let text = serde_json::to_string(msg).unwrap_or_default();
        let _ = writeln!(self.output, "{text}");
        let _ = self.output.flush();
    }

    fn call_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "cachepal_scan" => self.tool_scan(args),
            "cachepal_plan" => self.tool_plan(args),
            "cachepal_explain" => self.tool_explain(args),
            "cachepal_clean" => self.tool_clean(args),
            "cachepal_rules" => self.tool_rules(args),
            "cachepal_history" => self.tool_history(args),
            "cachepal_projects" => self.tool_projects(args),
            "cachepal_attribution" => self.tool_attribution(args),
            "cachepal_permissions" => Ok(json!(cachepal_core::audit::permission_matrix())),
            "cachepal_audit" => Ok(
                json!({"records": cachepal_core::audit::read(&cachepal_core::audit::default_path(&self.home()))}),
            ),
            other => Err(format!("unknown tool: {other}")),
        }
    }

    fn home(&self) -> std::path::PathBuf {
        dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("~"))
    }

    fn engine_parts(&self) -> (Registry, Policy) {
        let registry = rule::builtin_registry();
        // MCP 与 GUI 使用同一套默认策略：用户目录（Downloads/Desktop/Documents）
        // 是红线。放宽用户目录只用于安装包清理这类明确场景，不适用于 agent 通道。
        let policy = Policy::new(&self.home(), &registry, false);
        (registry, policy)
    }

    fn run_scan(&self, scope: &[String], min_mb: i64) -> scan::Plan {
        let home = self.home();
        let (registry, policy) = self.engine_parts();
        let options = ScanOptions {
            scope: scope.iter().map(std::path::PathBuf::from).collect(),
            min_mb,
            ..ScanOptions::default()
        };
        let cancel = CancelToken::new();
        let (plan, _cancelled) = scan::scan(&home, &registry, &policy, &options, &cancel, None);
        plan
    }

    fn tool_scan(&self, args: &Value) -> Result<Value, String> {
        let scope = string_list(args.get("scope"));
        let min_mb = args.get("minMB").and_then(Value::as_f64).unwrap_or(0.0) as i64;
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(40)
            .clamp(1, MAX_SCAN_CANDIDATES as u64) as usize;
        let plan = self.run_scan(&scope, min_mb);
        let mut candidates: Vec<&scan::Candidate> = plan.candidates.iter().collect();
        candidates.sort_by_key(|c| std::cmp::Reverse(c.size_bytes));
        let total: i64 = plan.candidates.iter().map(|c| c.size_bytes).sum();
        let views: Vec<Value> = candidates
            .iter()
            .take(limit)
            .map(|c| candidate_view(c))
            .collect();
        Ok(json!({
            "scannedAt": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            "totalBytes": total,
            "candidateCount": plan.candidates.len(),
            "candidates": views,
        }))
    }

    fn tool_plan(&self, args: &Value) -> Result<Value, String> {
        let scope = string_list(args.get("scope"));
        let min_mb = args.get("minMB").and_then(Value::as_f64).unwrap_or(0.0) as i64;
        let goal_gb = args.get("goalGB").and_then(Value::as_f64).unwrap_or(0.0);
        let risks = string_list(args.get("risks"));
        let plan = self.run_scan(&scope, min_mb);
        let mut items: Vec<&scan::Candidate> = plan
            .candidates
            .iter()
            .filter(|c| risks.is_empty() || risks.iter().any(|r| r == risk_name(c.risk)))
            .collect();
        items.sort_by_key(|c| std::cmp::Reverse(c.size_bytes));
        if goal_gb > 0.0 {
            let budget = (goal_gb * 1024.0 * 1024.0 * 1024.0) as i64;
            let mut acc = 0i64;
            items.retain(|c| {
                if acc >= budget {
                    return false;
                }
                acc += c.size_bytes;
                true
            });
        }
        let limit = items.len().min(MAX_SCAN_CANDIDATES);
        let plan_items: Vec<PlanItem> = items
            .iter()
            .take(limit)
            .map(|c| PlanItem {
                rule_id: c.rule_id.clone(),
                paths: c
                    .execution_paths()
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
                size: c.size_bytes,
            })
            .collect();
        let token = self
            .plans
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .issue(plan_items);
        let views: Vec<Value> = items
            .iter()
            .take(limit)
            .map(|c| {
                json!({
                    "ruleId": c.rule_id,
                    "name": c.name,
                    "risk": risk_name(c.risk),
                    "sizeBytes": c.size_bytes,
                    "selectable": c.selectable,
                    "verdict": if c.selectable { "clean" } else { "review" },
                    "impact": c.impact,
                })
            })
            .collect();
        Ok(json!({
            "planToken": token,
            "expiresInSeconds": PLAN_TTL.as_secs(),
            "items": views,
        }))
    }

    fn tool_explain(&self, args: &Value) -> Result<Value, String> {
        let rule_id = args
            .get("ruleId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if rule_id.is_empty() {
            return Err("ruleId is required".into());
        }
        let (registry, _) = self.engine_parts();
        let Some(r) = registry.rules.iter().find(|r| r.id == rule_id) else {
            return Err(format!("unknown rule: {rule_id}"));
        };
        let meta = cachepal_core::explain::AiExplainContext {
            name: r.name.clone(),
            kind: format!("{:?}", r.kind).to_lowercase(),
            risk: risk_name(r.risk).to_string(),
            category: r.category.clone(),
            size_mb: 0,
            item_count: 0,
            impact: r.impact.clone(),
            rebuild_cost: r.rebuild_cost.clone(),
            rebuild_cost_note: r.rebuild_cost_note.clone(),
            requires_network: r.requires_network,
            shared: r.shared,
            affects_login_state: r.affects_login_state,
            post_clean_hint: r.post_clean_hint.clone(),
            ..cachepal_core::explain::AiExplainContext::default()
        };
        let explanation = cachepal_core::explain::from_rule(&meta);
        Ok(json!({
            "ruleId": r.id,
            "what": explanation.what,
            "purpose": explanation.purpose,
            "risk": explanation.risk,
            "keepImpact": explanation.keep_impact,
            "source": explanation.source,
        }))
    }

    fn tool_clean(&self, args: &Value) -> Result<Value, String> {
        let rule_ids = string_list(args.get("ruleIds"));
        if rule_ids.is_empty() {
            return Err(
                "ruleIds is required; use ids returned by cachepal_scan or cachepal_plan".into(),
            );
        }
        if rule_ids.len() > MAX_CLEAN_RULES {
            return Err(format!(
                "too many rules in one call ({} > {MAX_CLEAN_RULES}); split the work",
                rule_ids.len()
            ));
        }
        let confirm = args
            .get("confirm")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let confirm_measure = args
            .get("confirmMeasure")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let plan_token = args
            .get("planToken")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let scope = string_list(args.get("scope"));
        let plan = self.run_scan(&scope, 0);
        let want: Vec<String> = rule_ids
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut picked = Vec::new();
        let mut current: HashMap<String, i64> = HashMap::new();
        let mut unknown: Vec<String> = Vec::new();
        for c in &plan.candidates {
            if !want.iter().any(|w| w == &c.rule_id) {
                continue;
            }
            picked.push(c.clone());
            current.insert(c.rule_id.clone(), c.size_bytes);
        }
        for w in &want {
            if !picked.iter().any(|c| &c.rule_id == w) {
                unknown.push(w.clone());
            }
        }
        if picked.is_empty() {
            return Err(format!(
                "no candidate matched the given rule ids on this scan; unknown or not present: {}",
                unknown.join(", ")
            ));
        }
        if confirm {
            // 两道独立闸门：
            // 1. 用户授权（GUI 写入的 grant），agent 无法自行获得；
            // 2. plan token，证明「先计划、再删除」且计划后磁盘状态未变。
            let home = self.home();
            let (grant, ok, reason) = mcp_grant::load_grant(&home);
            if !ok {
                return Err(reason);
            }
            // 检查每个候选是否在授权范围内。
            let mut total_bytes = 0i64;
            for c in &picked {
                total_bytes += c.size_bytes;
                let risk = match c.risk {
                    Risk::Protected => "protected",
                    Risk::Sensitive => "sensitive",
                    Risk::Regret => "regret",
                    Risk::Confirm => "confirm",
                    Risk::Safe => "safe",
                    Risk::Unknown => "unknown",
                    Risk::MeasureOnly => "measure_only",
                };
                // 逐条校验规则白名单、风险等级与累计体积。
                mcp_grant::check_allowance(&grant, &c.rule_id, risk, total_bytes)?;
            }
            // plan token 闸门：token 必须存在、未过期、覆盖全部执行路径。
            self.clean_gate(&picked, &plan_token, &current)?;
        }
        let home = self.home();
        let policy = Policy::new(&home, &rule::builtin_registry(), false);
        let options = CleanOptions {
            confirm_measure_only: confirm_measure,
            ..CleanOptions::default()
        };
        let bin = SystemTrash;
        let results = clean::execute(&picked, &options, Method::Trash, !confirm, &policy, &bin);
        let mut reclaimed = 0i64;
        for r in &results {
            for m in &r.moved {
                reclaimed += m.size;
            }
        }
        if confirm {
            self.plans
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .records
                .remove(&plan_token);
        }
        let _ = home;
        Ok(json!({
            "dryRun": !confirm,
            "reclaimed": reclaimed,
            "results": results,
        }))
    }

    /// plan token 闸门：token 必须存在、未过期、覆盖候选的全部执行路径，
    /// 且计划后磁盘状态未变。
    fn clean_gate(
        &self,
        picked: &[scan::Candidate],
        token: &str,
        current: &HashMap<String, i64>,
    ) -> Result<(), String> {
        if picked.is_empty() {
            return Err("nothing selected".into());
        }
        if token.is_empty() {
            return Err(
                "planToken required: call cachepal_plan first and pass the token it returns".into(),
            );
        }
        let plans = self.plans.lock().unwrap_or_else(|e| e.into_inner());
        let Some(rec) = plans.lookup(token) else {
            return Err("planToken is unknown or expired; call cachepal_plan again".into());
        };
        let mut stale = Vec::new();
        for c in picked {
            let Some(item) = rec.items.get(&c.rule_id) else {
                stale.push(c.rule_id.clone());
                continue;
            };
            if item.size != current.get(&c.rule_id).copied().unwrap_or(0) {
                stale.push(c.rule_id.clone());
            }
        }
        if !stale.is_empty() {
            return Err(format!(
                "stateChanged: {} changed since the plan was made; call cachepal_plan again",
                stale.join(", ")
            ));
        }
        for c in picked {
            for p in c.execution_paths() {
                let p = p.to_string_lossy().into_owned();
                let allowed = rec
                    .items
                    .get(&c.rule_id)
                    .map(|i| i.paths.iter().any(|x| x == &p))
                    .unwrap_or(false);
                if !allowed {
                    return Err(format!(
                        "planToken does not authorize {} ({}); call cachepal_plan again",
                        c.rule_id, p
                    ));
                }
            }
        }
        Ok(())
    }

    fn tool_rules(&self, args: &Value) -> Result<Value, String> {
        let (registry, _) = self.engine_parts();
        let risk = args.get("risk").and_then(Value::as_str);
        let category = args.get("category").and_then(Value::as_str);
        let platform = std::env::consts::OS;
        let items: Vec<Value> = registry
            .rules
            .iter()
            .filter(|r| risk.map(|v| risk_name(r.risk) == v).unwrap_or(true))
            .filter(|r| category.map(|v| r.category == v).unwrap_or(true))
            .filter(|r| r.applies_to(platform))
            .map(|r| {
                json!({
                    "id": r.id,
                    "name": r.name,
                    "risk": risk_name(r.risk),
                    "category": r.category,
                    "impact": r.impact,
                })
            })
            .collect();
        Ok(json!({"rules": items, "count": items.len()}))
    }

    fn tool_history(&self, _args: &Value) -> Result<Value, String> {
        let home = self.home();
        let ledger = cachepal_core::clean::Ledger::load(&home.join(".cachepal/undo.json"));
        let runs: Vec<Value> = ledger
            .runs
            .values()
            .map(|e| {
                json!({
                    "taskId": e.task_id,
                    "startedAt": e.started_at,
                    "method": e.method,
                    "results": e.results,
                })
            })
            .collect();
        Ok(json!({"runs": runs, "count": runs.len()}))
    }

    fn tool_projects(&self, args: &Value) -> Result<Value, String> {
        let roots = string_list(args.get("roots"));
        let min_mb = args.get("minMB").and_then(Value::as_f64).unwrap_or(50.0) as i64;
        let registry = rule::builtin_registry();
        let report = cachepal_core::projects::discover(&registry, &roots, min_mb);
        serde_json::to_value(report).map_err(|e| e.to_string())
    }

    fn tool_attribution(&self, args: &Value) -> Result<Value, String> {
        let scope = string_list(args.get("scope"));
        let plan = self.run_scan(&scope, 0);
        let (vol, vol_ok) = match cachepal_core::space::read("/") {
            Ok(v) => (v, true),
            Err(_) => (cachepal_core::space::Usage::default(), false),
        };
        let report = cachepal_core::attribution::build(vol, vol_ok, &plan.candidates);
        serde_json::to_value(report).map_err(|e| e.to_string())
    }
}

fn string_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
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

fn candidate_view(c: &scan::Candidate) -> Value {
    let paths: Vec<String> = c
        .paths
        .iter()
        .take(MAX_PATHS_PER_CANDIDATE)
        .cloned()
        .collect();
    json!({
        "ruleId": c.rule_id,
        "name": c.name,
        "risk": risk_name(c.risk),
        "kind": format!("{:?}", c.kind).to_lowercase(),
        "category": c.category,
        "vendor": c.vendor,
        "sizeBytes": c.size_bytes,
        "itemCount": c.item_count,
        "regenerable": c.regenerable,
        "impact": c.impact,
        "impactWarning": c.impact_warning,
        "selectable": c.selectable,
        "selected": c.selected,
        "pathCount": c.paths.len(),
        "paths": paths,
    })
}

fn tool_defs() -> Vec<Value> {
    vec![
        json!({
            "name": "cachepal_scan",
            "title": "Scan reclaimable cache",
            "description": "Read-only scan of AI-tool and developer caches. Returns every candidate with its size, risk level, regeneration cost and why it exists. Never deletes anything.",
            "annotations": {"readOnlyHint": true, "idempotentHint": true},
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scope": {"type": "array", "items": {"type": "string"}, "description": "Directories or drive roots to scan. Omit to use the user's configured scan roots; empty means whole disk."},
                    "minMB": {"type": "number", "description": "Only report candidates at least this large, in MB."},
                    "limit": {"type": "integer", "description": "Maximum candidates to return, largest first. Default 40, max 200."},
                },
            },
        }),
        json!({
            "name": "cachepal_plan",
            "title": "Build a cleanup plan",
            "description": "Read-only. Turns scan results into an ordered plan with a safety verdict per item, and issues a planToken. cachepal_clean requires that token for any item that is not risk \"safe\".",
            "annotations": {"readOnlyHint": true, "idempotentHint": true},
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scope": {"type": "array", "items": {"type": "string"}, "description": "Directories or drive roots to scan. Omit to use configured roots."},
                    "goalGB": {"type": "number", "description": "Target free space in GB. When set, the plan selects largest-first until the goal is met."},
                    "risks": {"type": "array", "items": {"type": "string"}, "description": "Only include these risk levels."},
                },
            },
        }),
        json!({
            "name": "cachepal_explain",
            "title": "Explain a rule",
            "description": "Read-only. Explains what a rule targets, why it exists, what it risks and what keeping it costs. Never changes risk or selection.",
            "annotations": {"readOnlyHint": true, "idempotentHint": true},
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ruleId": {"type": "string", "description": "Rule id as returned by cachepal_scan."},
                },
                "required": ["ruleId"],
            },
        }),
        json!({
            "name": "cachepal_clean",
            "title": "Clean selected caches",
            "description": "Moves the given rules' caches into the system trash. Requires the user's grant in the GUI plus a planToken from cachepal_plan. Without confirm=true this is a dry run.",
            "annotations": {"readOnlyHint": false, "destructiveHint": true, "idempotentHint": false},
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ruleIds": {"type": "array", "items": {"type": "string"}, "description": "Rule ids to clean, from cachepal_scan or cachepal_plan."},
                    "confirm": {"type": "boolean", "description": "Actually delete. Omit for a dry run."},
                    "planToken": {"type": "string", "description": "Token issued by cachepal_plan; required for real deletions."},
                    "confirmMeasure": {"type": "boolean", "description": "Confirm cleaning model weights / shared caches (measure_only)."},
                    "scope": {"type": "array", "items": {"type": "string"}, "description": "Directories or drive roots to scan."},
                },
                "required": ["ruleIds"],
            },
        }),
        json!({
            "name": "cachepal_rules",
            "title": "List cleanup rules",
            "description": "Read-only list of built-in cleanup rules with risk levels and explanations.",
            "annotations": {"readOnlyHint": true, "idempotentHint": true},
            "inputSchema": {
                "type": "object",
                "properties": {
                    "risk": {"type": "string", "description": "Only list rules of this risk level."},
                    "category": {"type": "string", "description": "Only list rules of this category."},
                },
            },
        }),
        json!({
            "name": "cachepal_history",
            "title": "Read cleanup history",
            "description": "Read-only list of previous cleanup runs with their results and undo information.",
            "annotations": {"readOnlyHint": true, "idempotentHint": true},
            "inputSchema": {"type": "object", "properties": {}},
        }),
        json!({
            "name": "cachepal_projects",
            "title": "Inspect project caches",
            "description": "Read-only. Groups build caches by project and reports the git working-tree state so the agent can judge whether a project is in use.",
            "annotations": {"readOnlyHint": true, "idempotentHint": true},
            "inputSchema": {
                "type": "object",
                "properties": {
                    "roots": {"type": "array", "items": {"type": "string"}, "description": "Roots to scan for projects."},
                    "minMB": {"type": "number", "description": "Only report projects at least this large, in MB."},
                },
            },
        }),
        json!({
            "name": "cachepal_attribution",
            "title": "Explain disk usage attribution",
            "description": "Read-only. Reconciles used space with what CachePal can explain: reclaimable, locked and unattributed bytes.",
            "annotations": {"readOnlyHint": true, "idempotentHint": true},
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scope": {"type": "array", "items": {"type": "string"}, "description": "Directories or drive roots to scan."},
                },
            },
        }),
        json!({
            "name": "cachepal_permissions",
            "title": "Read operation permissions",
            "description": "Read-only declaration of CachePal permission gates. It cannot grant permissions or execute operations.",
            "annotations": {"readOnlyHint": true, "idempotentHint": true},
            "inputSchema": {"type": "object", "properties": {}},
        }),
        json!({
            "name": "cachepal_audit",
            "title": "Read operation audit log",
            "description": "Read-only operation ledger. Corrupt records are skipped; this tool never clears the ledger.",
            "annotations": {"readOnlyHint": true, "idempotentHint": true},
            "inputSchema": {"type": "object", "properties": {}},
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeIn(String);
    impl std::io::Read for FakeIn {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let bytes = self.0.as_bytes();
            let n = bytes.len().min(buf.len());
            buf[..n].copy_from_slice(&bytes[..n]);
            self.0 = String::from_utf8_lossy(&bytes[n..]).into_owned();
            Ok(n)
        }
    }
    impl BufRead for FakeIn {
        fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
            Ok(self.0.as_bytes())
        }
        fn consume(&mut self, amt: usize) {
            self.0 = self.0[amt..].to_string();
        }
    }

    #[test]
    fn initialize_and_ping_answer() {
        let input = FakeIn(
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\"}}\n\
             {\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n"
                .into(),
        );
        let mut out: Vec<u8> = Vec::new();
        let mut server = Server::new(input, &mut out);
        server.serve();
        let text = String::from_utf8_lossy(&out);
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines.len(), 2);
        let first: Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["result"]["protocolVersion"], "2025-06-18");
        let second: Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(second["id"], 2);
    }

    #[test]
    fn unknown_method_returns_protocol_error() {
        let input = FakeIn("{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"nope\"}\n".into());
        let mut out: Vec<u8> = Vec::new();
        let mut server = Server::new(input, &mut out);
        server.serve();
        let text = String::from_utf8_lossy(&out);
        let v: Value = serde_json::from_str(text.trim()).unwrap();
        assert_eq!(v["error"]["code"], CODE_METHOD_NOT_FOUND);
    }

    #[test]
    fn notifications_get_no_response() {
        let input =
            FakeIn("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n".into());
        let mut out: Vec<u8> = Vec::new();
        let mut server = Server::new(input, &mut out);
        server.serve();
        assert!(out.is_empty());
    }

    #[test]
    fn tools_list_exposes_all_tools() {
        let defs = tool_defs();
        assert_eq!(defs.len(), 10);
        let names: Vec<&str> = defs.iter().filter_map(|d| d["name"].as_str()).collect();
        assert!(names.contains(&"cachepal_scan"));
        assert!(names.contains(&"cachepal_clean"));
        assert!(names.contains(&"cachepal_attribution"));
        assert!(names.contains(&"cachepal_permissions"));
        assert!(names.contains(&"cachepal_audit"));
    }

    #[test]
    fn clean_requires_rule_ids() {
        let input = FakeIn(
            "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"cachepal_clean\",\"arguments\":{}}}\n"
                .into(),
        );
        let mut out: Vec<u8> = Vec::new();
        let mut server = Server::new(input, &mut out);
        server.serve();
        let text = String::from_utf8_lossy(&out);
        let v: Value = serde_json::from_str(text.trim()).unwrap();
        assert_eq!(v["result"]["isError"], true);
        assert!(
            v["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("ruleIds is required")
        );
    }
}

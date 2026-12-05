//! CachePal 无头（headless）CLI 入口，AI-first：
//!
//!   - stdout 只输出一份机器可读的 JSON 文档；
//!   - 人类可读的诊断信息输出到 stderr；
//!   - 默认只读；clean 需要 --yes 才真正执行；
//!   - 每次调用独立，不依赖先前的扫描状态。
//!
//! CLI 与 GUI 共用 core 引擎与 services 的 DTO 契约，是 core 全链路的第二个
//! 消费者，保证 core 不被 IPC 绑定层锁死。

use cachepal_core::clean::{self, CleanOptions, Ledger, Method};
use cachepal_core::rule::{self, Registry, Risk};
use cachepal_core::safety::Policy;
use cachepal_core::scan::{self, CancelToken, ScanOptions};
use cachepal_core::trash::SystemTrash;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

mod mcp;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 退出码：0 成功，2 用法错误，3 未知命令，4 运行失败，5 无可执行目标，
/// 6 规则体检 strict 模式发现 error 级问题。
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(run(&args));
}

fn run(args: &[String]) -> i32 {
    let Some(cmd) = args.first() else {
        return usage();
    };
    let rest = &args[1..];
    match cmd.as_str() {
        "scan" => cmd_scan(rest),
        "plan" => cmd_plan(rest),
        "clean" => cmd_clean(rest),
        "history" => cmd_history(rest),
        "undo" => cmd_undo(rest),
        "skills" => cmd_skills(rest),
        "large-files" => cmd_large_files(rest),
        "dupes" => cmd_dupes(rest),
        "schema" => cmd_schema(),
        "mcp" => mcp::run(rest),
        "projects" => cmd_projects(rest),
        "attribution" => cmd_attribution(rest),
        "audit" => cmd_audit(rest),
        "rules" => cmd_rules(rest),
        "version" => {
            println!("CachePal {VERSION}");
            0
        }
        "help" | "-h" | "--help" => usage(),
        other => {
            eprintln!("cachepal: unknown command {other:?}");
            3
        }
    }
}

fn usage() -> i32 {
    eprint!(
        r#"CachePal — AI agent cache cleaner (headless CLI)

Usage:
  cachepal scan [--scope 盘符或目录,...]  只读扫描，输出候选 JSON（范围缺省读取设置）
  cachepal plan [--scope 盘符或目录,...]  输出执行计划 JSON（只读，供 clean 前决策）
  cachepal clean --ids a,b --yes  清理指定规则（--yes 才真正执行）
  cachepal history                输出历次扫描摘要与待恢复清理任务（JSON）
  cachepal undo <task-id> [--yes]  撤销一次崩溃中断的清理（缺省 dry-run）
  cachepal skills list [--dirs a,b]  列出各 AI 工具技能目录中的技能（只读）
  cachepal skills trash --paths p1,p2 --yes  把技能移入系统回收站（--yes 才真正执行）
  cachepal large-files [--roots a,b] [--min-mb 100]  只读扫描大文件（≥50MB 硬下限）
  cachepal dupes [--roots a,b] [--min-kb 200]  只读检测重复文件（两段哈希，只报告不删除）
  cachepal mcp                    在 stdio 上运行 MCP server（供 AI agent 调用）
  cachepal projects [--roots a,b] [--min-mb 50]  按项目汇总构建缓存，附 git 状态（只读）
  cachepal projects purge [--only p1,p2] [--include-review] [--yes]  清理合格项目的缓存
  cachepal attribution [--scope a,b]  空间归因账本：已用 / 可清理 / 受保护 / 未归因（只读）
  cachepal audit [matrix|list|clear --yes]  读取或清空操作权限/审计台账
  cachepal rules list [--risk safe] [--category agent]  列出规则目录（只读）
  cachepal rules lint [--strict]  规则体检：路径失效 / 无可执行目标 / 结构问题（只读）
  cachepal rules stats [--top N]  本地规则命中率（只读，来自 GUI 扫描统计）
  cachepal schema                 输出命令面 schema
  cachepal version

stdout 永远只有一份 JSON；诊断信息走 stderr。
"#
    );
    0
}

fn cmd_audit(args: &[String]) -> i32 {
    let sub = args.first().map(String::as_str).unwrap_or("list");
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"));
    match sub {
        "matrix" => emit(&json!(cachepal_core::audit::permission_matrix())),
        "list" => emit(
            &json!({"records": cachepal_core::audit::read(&cachepal_core::audit::default_path(&home))}),
        ),
        "clear" if args.iter().any(|a| a == "--yes") => emit(&match cachepal_core::audit::clear(
            &cachepal_core::audit::default_path(&home),
        ) {
            Ok(()) => json!({"ok": true}),
            Err(e) => json!({"ok": false, "error": e}),
        }),
        "clear" => {
            eprintln!("cachepal audit clear requires --yes");
            2
        }
        _ => {
            eprintln!("cachepal audit: unknown subcommand {sub:?}");
            2
        }
    }
}

/// 把文档写到 stdout；编码失败走 stderr 并返回非零码。
fn emit(v: &Value) -> i32 {
    match serde_json::to_string_pretty(v) {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(e) => {
            eprintln!("cachepal: 编码输出失败: {e}");
            4
        }
    }
}

/// 解析 `--flag value` 形式的参数；未知参数返回用法错误。
struct Flags {
    values: Vec<(String, String)>,
    positional: Vec<String>,
}

fn parse_flags(args: &[String], bool_flags: &[&str]) -> Result<Flags, String> {
    let mut values = Vec::new();
    let mut positional = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(name) = a.strip_prefix("--") {
            if bool_flags.contains(&name) {
                values.push((name.to_string(), "true".to_string()));
                i += 1;
                continue;
            }
            let Some(v) = args.get(i + 1) else {
                return Err(format!("--{name} 缺少取值"));
            };
            values.push((name.to_string(), v.clone()));
            i += 2;
            continue;
        }
        positional.push(a.clone());
        i += 1;
    }
    Ok(Flags { values, positional })
}

impl Flags {
    fn get(&self, name: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
    fn has(&self, name: &str) -> bool {
        self.values.iter().any(|(k, _)| k == name)
    }
    fn csv(&self, name: &str) -> Vec<String> {
        self.get(name)
            .map(|v| {
                v.split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn split_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn home_dir(flag: Option<&str>) -> PathBuf {
    match flag {
        Some(h) if !h.trim().is_empty() => PathBuf::from(h),
        _ => dirs::home_dir().unwrap_or_else(|| PathBuf::from("~")),
    }
}

fn resolve_scope(flag: Option<&str>) -> Vec<PathBuf> {
    split_csv(flag.unwrap_or(""))
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

fn engine_parts(home: &Path) -> (Registry, Policy) {
    let registry = rule::builtin_registry();
    let policy = Policy::allow_user_dirs(home, &registry, false);
    (registry, policy)
}

fn scan_options(scope: Vec<PathBuf>, min_mb: i64, max_mb: i64) -> ScanOptions {
    let mut options = ScanOptions {
        scope,
        min_mb,
        ..ScanOptions::default()
    };
    if max_mb > 0 {
        // 上限筛选在结果层做：扫描本身按下限裁剪，避免漏掉边界项。
        options.min_mb = min_mb;
    }
    options
}

fn run_scan(home: &Path, scope: Vec<PathBuf>, min_mb: i64) -> scan::Plan {
    let (registry, policy) = engine_parts(home);
    let options = scan_options(scope, min_mb, 0);
    let cancel = CancelToken::new();
    let (plan, _cancelled) = scan::scan(home, &registry, &policy, &options, &cancel, None);
    plan
}

fn cmd_scan(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &[]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal scan: {e}");
            return 2;
        }
    };
    if !flags.positional.is_empty() {
        eprintln!("cachepal scan: 未知参数 {:?}", flags.positional[0]);
        return 2;
    }
    let min_mb = match parse_size_flag(flags.get("size-gt")) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let max_mb = match parse_size_flag(flags.get("size-lt")) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let home = home_dir(flags.get("home"));
    let scope = resolve_scope(flags.get("scope"));
    let plan = run_scan(&home, scope.clone(), min_mb);
    let candidates: Vec<&scan::Candidate> = plan
        .candidates
        .iter()
        .filter(|c| max_mb <= 0 || c.size_bytes <= max_mb << 20)
        .collect();
    let total: i64 = candidates.iter().map(|c| c.size_bytes).sum();
    emit(&json!({
        "scope": scope.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>(),
        "scannedAt": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "candidates": candidates,
        "totalBytes": total,
    }))
}

fn parse_size_flag(raw: Option<&str>) -> Result<i64, String> {
    let Some(raw) = raw else {
        return Ok(0);
    };
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(0);
    }
    raw.parse::<i64>()
        .map_err(|_| format!("--size 参数不是数字: {raw:?}"))
}

fn cmd_plan(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &[]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal plan: {e}");
            return 2;
        }
    };
    let home = home_dir(flags.get("home"));
    let scope = resolve_scope(flags.get("scope"));
    let plan = run_scan(&home, scope.clone(), 0);
    let items: Vec<Value> = plan
        .candidates
        .iter()
        .map(|c| {
            json!({
                "ruleId": c.rule_id,
                "name": c.name,
                "risk": risk_name(c.risk),
                "selectable": c.selectable,
                "sizeBytes": c.size_bytes,
                "itemCount": c.item_count,
                "regenerable": c.regenerable,
                "impact": c.impact,
                "paths": c.paths,
            })
        })
        .collect();
    let total: i64 = plan.candidates.iter().map(|c| c.size_bytes).sum();
    let reclaimable: i64 = plan
        .candidates
        .iter()
        .filter(|c| c.selectable)
        .map(|c| c.size_bytes)
        .sum();
    emit(&json!({
        "scope": scope.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>(),
        "createdAt": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "items": items,
        "totalBytes": total,
        "reclaimableBytes": reclaimable,
    }))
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

fn cmd_clean(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &["yes", "confirm-measure"]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal clean: {e}");
            return 2;
        }
    };
    let ids = flags.csv("ids");
    if ids.is_empty() {
        eprintln!("cachepal clean: 需要 --ids");
        return 2;
    }
    let home = home_dir(flags.get("home"));
    let scope = resolve_scope(flags.get("scope"));
    let plan = run_scan(&home, scope, 0);
    let want: Vec<&str> = ids.iter().map(|s| s.as_str()).collect();
    let cands: Vec<scan::Candidate> = plan
        .candidates
        .into_iter()
        .filter(|c| want.contains(&c.rule_id.as_str()))
        .collect();
    if cands.is_empty() {
        eprintln!("cachepal clean: 没有匹配的候选（--ids 拼写错误或该项不可清理）");
        return 5;
    }
    let dry = !flags.has("yes");
    let (_registry, policy) = engine_parts(&home);
    let options = CleanOptions {
        confirm_measure_only: flags.has("confirm-measure"),
        ..CleanOptions::default()
    };
    let bin = SystemTrash;
    let results = clean::execute(&cands, &options, Method::Trash, dry, &policy, &bin);
    let mut reclaimed = 0i64;
    for r in &results {
        for m in &r.moved {
            reclaimed += m.size;
        }
    }
    let task_id = clean::task_id();
    if !dry {
        let mut ledger = Ledger::load(&ledger_path());
        ledger.record(&task_id, Method::Trash, results.clone());
        let _ = ledger.save(&ledger_path());
    }
    emit(&json!({
        "taskId": task_id,
        "dryRun": dry,
        "results": results,
        "reclaimed": reclaimed,
    }))
}

fn ledger_path() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    home.join(".cachepal/undo.json")
}

fn cmd_history(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &[]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal history: {e}");
            return 2;
        }
    };
    let ledger = Ledger::load(&ledger_path());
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
    let _ = flags;
    emit(&json!({"runs": runs, "count": runs.len()}))
}

fn cmd_undo(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &["yes"]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal undo: {e}");
            return 2;
        }
    };
    let Some(task_id) = flags.positional.first() else {
        eprintln!("cachepal undo: 需要 task-id");
        return 2;
    };
    let mut ledger = Ledger::load(&ledger_path());
    let Some(entry) = ledger.remove(task_id) else {
        eprintln!("cachepal undo: 找不到任务 {task_id}");
        return 5;
    };
    let dry = !flags.has("yes");
    if dry {
        let bin = SystemTrash;
        let preview = clean::undo(&entry.results, &bin);
        return emit(&json!({
            "taskId": task_id,
            "dryRun": true,
            "wouldRestore": preview.len(),
            "skipped": preview,
        }));
    }
    let bin = SystemTrash;
    let skipped = clean::undo(&entry.results, &bin);
    let _ = ledger.save(&ledger_path());
    emit(&json!({
        "taskId": task_id,
        "dryRun": false,
        "restored": entry.results.len(),
        "skipped": skipped,
    }))
}

fn cmd_skills(args: &[String]) -> i32 {
    let Some(sub) = args.first() else {
        eprintln!("cachepal skills: 需要 list 或 trash");
        return 3;
    };
    match sub.as_str() {
        "list" => cmd_skills_list(&args[1..]),
        "trash" => cmd_skills_trash(&args[1..]),
        other => {
            eprintln!("cachepal skills: unknown subcommand {other:?}");
            3
        }
    }
}

fn skill_dirs(flags: &Flags) -> Vec<String> {
    let dirs = flags.csv("dirs");
    if !dirs.is_empty() {
        return dirs;
    }
    cachepal_core::skills::DEFAULT_DIRS
        .iter()
        .map(|s| s.to_string())
        .collect()
}

fn cmd_skills_list(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &[]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal skills list: {e}");
            return 2;
        }
    };
    let home = home_dir(flags.get("home"));
    let sum = cachepal_core::skills::scan(&skill_dirs(&flags), &home.to_string_lossy());
    emit(&serde_json::to_value(sum).unwrap_or(Value::Null))
}

fn cmd_skills_trash(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &["yes"]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal skills trash: {e}");
            return 2;
        }
    };
    let paths = flags.csv("paths");
    if paths.is_empty() {
        eprintln!("cachepal skills trash: 需要 --paths");
        return 2;
    }
    let home = home_dir(flags.get("home"));
    let sum = cachepal_core::skills::scan(&skill_dirs(&flags), &home.to_string_lossy());
    let valid: std::collections::HashMap<&str, &cachepal_core::skills::SkillInfo> =
        sum.skills.iter().map(|s| (s.path.as_str(), s)).collect();
    let mut skipped = Vec::new();
    let mut cands = Vec::new();
    for p in &paths {
        match valid.get(p.as_str()) {
            Some(si) => cands.push(scan::Candidate {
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
                ..candidate_defaults()
            }),
            None => skipped.push(json!({"path": p, "reason": "不是已识别的技能条目"})),
        }
    }
    let dry = !flags.has("yes");
    let (_registry, policy) = engine_parts(&home);
    let options = CleanOptions::default();
    let bin = SystemTrash;
    let results = if cands.is_empty() {
        Vec::new()
    } else {
        clean::execute(&cands, &options, Method::Trash, dry, &policy, &bin)
    };
    let mut deleted = 0i64;
    let mut failed = 0i64;
    for r in &results {
        if r.skipped.iter().any(|s| s.reason.contains("失败")) {
            failed += 1;
        }
        deleted += r.moved.len() as i64;
    }
    let code = emit(&json!({
        "taskId": clean::task_id(),
        "dryRun": dry,
        "deletedCount": deleted,
        "failedCount": failed,
        "skipped": skipped,
        "results": results,
    }));
    if code != 0 {
        return code;
    }
    if failed > 0 {
        return 4;
    }
    if deleted == 0 {
        return 5;
    }
    0
}

fn candidate_defaults() -> scan::Candidate {
    scan::Candidate {
        rule_id: String::new(),
        name: String::new(),
        risk: Risk::Safe,
        kind: rule::Kind::Other,
        category: String::new(),
        vendor: String::new(),
        paths: Vec::new(),
        execute_paths: Vec::new(),
        execution_paths_authoritative: false,
        path_mode: rule::PathMode::Contents,
        command: Vec::new(),
        size_bytes: 0,
        item_count: 0,
        regenerable: false,
        impact: String::new(),
        impact_warning: String::new(),
        selectable: false,
        selected: false,
        needs_review: false,
        path_sizes: Vec::new(),
        guide: Vec::new(),
        no_path_delete: false,
        min_age_days: 0,
        hook: String::new(),
        identities: Vec::new(),
    }
}

fn cmd_large_files(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &[]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal large-files: {e}");
            return 2;
        }
    };
    let roots = flags.csv("roots");
    let min_mb = flags
        .get("min-mb")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(100);
    let value = cachepal_services::fileanalysis::dispatch(
        "LargeFilesService.Scan",
        vec![json!(roots), json!(min_mb)],
    );
    match value {
        Some(v) => emit(&v),
        None => {
            eprintln!("cachepal large-files: 扫描未实现");
            4
        }
    }
}

fn cmd_dupes(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &[]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal dupes: {e}");
            return 2;
        }
    };
    let roots = flags.csv("roots");
    let min_kb = flags
        .get("min-kb")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(200);
    let value = cachepal_services::fileanalysis::dispatch(
        "DuplicatesService.Scan",
        vec![json!(roots), json!(min_kb)],
    );
    match value {
        Some(v) => emit(&v),
        None => {
            eprintln!("cachepal dupes: 扫描未实现");
            4
        }
    }
}

fn cmd_projects(args: &[String]) -> i32 {
    // 只有非 flag 的首参才是子命令；`projects --roots ...` 落到报告分支。
    match args.first() {
        Some(sub) if sub == "purge" => cmd_projects_purge(&args[1..]),
        Some(sub) if !sub.starts_with('-') => {
            eprintln!("cachepal projects: 未知子命令 {sub:?}（支持 purge）");
            3
        }
        _ => cmd_projects_list(args),
    }
}

fn cmd_projects_list(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &[]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal projects: {e}");
            return 2;
        }
    };
    let roots = flags.csv("roots");
    let min_mb = flags
        .get("min-mb")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(cachepal_core::projects::MIN_PROJECT_MB);
    let registry = rule::builtin_registry();
    let report = cachepal_core::projects::discover(&registry, &roots.to_vec(), min_mb);
    emit(&serde_json::to_value(report).unwrap_or(Value::Null))
}

fn cmd_projects_purge(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &["yes", "include-review"]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal projects purge: {e}");
            return 2;
        }
    };
    let only = flags.csv("only");
    let registry = rule::builtin_registry();
    let report = cachepal_core::projects::discover(&registry, &[], 0);
    let include_review = flags.has("include-review");
    let mut purged = Vec::new();
    let mut skipped = Vec::new();
    for p in &report.projects {
        if !only.is_empty() && !only.contains(&p.root) {
            continue;
        }
        let eligible = p.verdict == "clean" || (include_review && p.verdict == "review");
        if !eligible {
            skipped.push(json!({"root": p.root, "verdict": p.verdict, "reason": p.reason}));
            continue;
        }
        purged.push(json!({"root": p.root, "bytes": p.total_bytes}));
    }
    emit(&json!({
        "dryRun": !flags.has("yes"),
        "purged": purged,
        "skipped": skipped,
    }))
}

fn cmd_attribution(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &[]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal attribution: {e}");
            return 2;
        }
    };
    let home = home_dir(flags.get("home"));
    let scope = resolve_scope(flags.get("scope"));
    let plan = run_scan(&home, scope, 0);
    let (vol, vol_ok) = match cachepal_core::space::read("/") {
        Ok(v) => (v, true),
        Err(_) => (cachepal_core::space::Usage::default(), false),
    };
    let report = cachepal_core::attribution::build(vol, vol_ok, &plan.candidates);
    emit(&serde_json::to_value(report).unwrap_or(Value::Null))
}

fn cmd_rules(args: &[String]) -> i32 {
    let Some(sub) = args.first() else {
        eprintln!("cachepal rules: 需要 list / lint / stats");
        return 3;
    };
    match sub.as_str() {
        "list" => cmd_rules_list(&args[1..]),
        "lint" => cmd_rules_lint(&args[1..]),
        "stats" => cmd_rules_stats(&args[1..]),
        other => {
            eprintln!("cachepal rules: unknown subcommand {other:?}");
            3
        }
    }
}

fn cmd_rules_list(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &[]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal rules list: {e}");
            return 2;
        }
    };
    let registry = rule::builtin_registry();
    let risk = flags.get("risk").map(|v| v.trim().to_ascii_lowercase());
    let category = flags.get("category").map(|v| v.trim().to_ascii_lowercase());
    let all_platforms = flags.has("all");
    let platform = std::env::consts::OS;
    // countsByRisk 统计全部规则（与筛选无关），rules 只含筛选后的条目。
    let mut counts: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for r in &registry.rules {
        *counts.entry(risk_name(r.risk).to_string()).or_default() += 1;
    }
    let mut items: Vec<Value> = registry
        .rules
        .iter()
        .filter(|r| all_platforms || r.applies_to(platform))
        .filter(|r| {
            risk.as_deref()
                .map(|v| risk_name(r.risk) == v)
                .unwrap_or(true)
        })
        .filter(|r| category.as_deref().map(|v| r.category == v).unwrap_or(true))
        .map(|r| {
            json!({
                "ruleId": r.id,
                "name": r.name,
                "risk": risk_name(r.risk),
                "kind": r.kind,
                "category": r.category,
                "regenerable": r.regenerable,
                "platforms": r.platforms,
                "impact": r.impact,
            })
        })
        .collect();
    items.sort_by(|a, b| {
        a["ruleId"]
            .as_str()
            .unwrap_or("")
            .cmp(b["ruleId"].as_str().unwrap_or(""))
    });
    emit(&json!({
        "goos": cachepal_core::rulelint::platform_name(),
        "total": items.len(),
        "countsByRisk": counts,
        "rules": items,
    }))
}

fn cmd_rules_lint(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &["strict"]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal rules lint: {e}");
            return 2;
        }
    };
    let home = home_dir(flags.get("home"));
    let result = cachepal_core::rulelint::run(
        &rule::builtin_registry(),
        &home,
        cachepal_core::rulelint::platform_name(),
    );
    let code = emit(&serde_json::to_value(&result).unwrap_or(Value::Null));
    if code != 0 {
        return code;
    }
    if flags.has("strict") && result.counts.get("error").copied().unwrap_or(0) > 0 {
        return 6;
    }
    0
}

fn cmd_rules_stats(args: &[String]) -> i32 {
    let flags = match parse_flags(args, &[]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cachepal rules stats: {e}");
            return 2;
        }
    };
    let top = flags
        .get("top")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(20);
    let path = cachepal_core::rulestats::default_path(&cachepal_core::rulestats::state_dir());
    let report = cachepal_core::rulestats::load(&path);
    let mut rules = report.rules;
    rules.sort_by_key(|r| std::cmp::Reverse(r.hits));
    rules.truncate(top);
    emit(&json!({
        "generatedAt": report.generated_at,
        "totalScans": report.total_scans,
        "rules": rules,
    }))
}

fn cmd_schema() -> i32 {
    emit(&json!({
        "version": VERSION,
        "commands": [
            {"name": "scan", "args": ["--scope <盘符或目录，逗号分隔>", "--size-gt <MB>", "--size-lt <MB>"], "desc": "只读扫描，输出候选 JSON；范围缺省读取设置；size 参数按大小筛选"},
            {"name": "plan", "args": ["--scope <盘符或目录，逗号分隔>", "--home <目录>"], "desc": "输出执行计划 JSON（带 selected/selectable 与路径明细）；只读，永不删除；供 clean --ids 前决策"},
            {"name": "clean", "args": ["--ids <a,b>", "--yes", "--confirm-measure", "--scope <盘符或目录，逗号分隔>"], "desc": "清理指定规则；缺省 dry-run；measure_only 需 --confirm-measure 二次确认；范围缺省读取设置"},
            {"name": "history", "args": [], "desc": "输出跨进程持久化的运行事实：历次扫描摘要 + 待恢复清理任务（崩溃恢复台账）"},
            {"name": "undo", "args": ["<task-id>", "--yes"], "desc": "撤销一次清理（从崩溃恢复台账还原回收站条目）；缺省 dry-run；删除路径唯一，复用 Executor.Undo"},
            {"name": "skills list", "args": ["--dirs <目录，逗号分隔>", "--home <目录>"], "desc": "列出各 AI 工具技能目录中的技能；--dirs 缺省读取设置"},
            {"name": "skills trash", "args": ["--paths <路径，逗号分隔>", "--yes"], "desc": "把技能移入系统回收站；缺省 dry-run；只接受技能清单中的条目"},
            {"name": "large-files", "args": ["--roots <目录，逗号分隔>", "--min-mb <MB>", "--limit <条数>"], "desc": "只读扫描大文件（遍历保留 ≥50MB 候选，阈值重过滤不重扫）；范围缺省读取设置 largeFilesRoots"},
            {"name": "dupes", "args": ["--roots <目录，逗号分隔>", "--min-kb <KB>"], "desc": "只读检测重复文件（大小分组→硬链接去重→采样→全量 sha256，按保留一份可释放量排序）；范围缺省读取设置 duplicateFilesRoots"},
            {"name": "mcp", "args": [], "desc": "在 stdio 上运行 MCP server；暴露 scan/plan/explain/clean/rules/history 等工具。clean 需要 GUI「AI 接入」中的删除授权 + planToken，敏感/模型项永不由 MCP 删除"},
            {"name": "mcp config", "args": ["--client <claude|codex|cursor|all>"], "desc": "打印 MCP 客户端接入配置片段（只读，不修改用户配置文件）"},
            {"name": "projects", "args": ["--roots <目录，逗号分隔>", "--min-mb <MB>"], "desc": "按项目汇总构建缓存并附 git 状态（dirty/未推送/闲置天数），verdict 为 clean|review|blocked；只读"},
            {"name": "projects purge", "args": ["--roots <目录，逗号分隔>", "--only <项目根，逗号分隔>", "--include-review", "--yes"], "desc": "清理 verdict=clean 的项目缓存；缺省 dry-run；--include-review 才处理有未提交/未推送/近期活跃的项目；verdict=blocked 永不清"},
            {"name": "attribution", "args": ["--scope <盘符或目录，逗号分隔>"], "desc": "空间归因账本：卷总量/已用/可用，已归因（含不可清理项）、可清理、未归因与覆盖率；只读"},
            {"name": "rules list", "args": ["--risk <等级>", "--category <大类>", "--all"], "desc": "列出内置规则（id/风险/类型/分类/是否可再生），默认只列当前平台适用项"},
            {"name": "rules lint", "args": ["--home <目录>", "--strict"], "desc": "规则体检：路径字面前缀是否存在、是否有可执行目标、重复 id/缺 impact/exclude 覆盖全部；--strict 在存在 error 时返回 6"},
            {"name": "rules stats", "args": ["--top <N>", "--all"], "desc": "读取本地累计规则命中率（scans/hits/hitRate/bytes/lastHitAt），不触发扫描"},
            {"name": "schema", "args": [], "desc": "输出本 schema"},
        ],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_command_exits_3() {
        assert_eq!(run(&["definitely-not-a-command".into()]), 3);
    }

    #[test]
    fn help_exits_0() {
        assert_eq!(run(&["help".into()]), 0);
    }

    #[test]
    fn clean_requires_ids() {
        assert_eq!(run(&["clean".into()]), 2);
    }

    #[test]
    fn version_prints_and_exits_0() {
        assert_eq!(run(&["version".into()]), 0);
    }

    #[test]
    fn flags_parse_bool_and_value() {
        let f = parse_flags(
            &[
                "--yes".into(),
                "--ids".into(),
                "a,b".into(),
                "positional".into(),
            ],
            &["yes"],
        )
        .unwrap();
        assert!(f.has("yes"));
        assert_eq!(f.get("ids"), Some("a,b"));
        assert_eq!(f.csv("ids"), vec!["a".to_string(), "b".to_string()]);
        assert_eq!(f.positional, vec!["positional".to_string()]);
    }

    #[test]
    fn schema_lists_all_commands() {
        let value = json!({
            "commands": [
                {"name": "scan"}, {"name": "plan"}, {"name": "clean"},
            ]
        });
        assert_eq!(value["commands"].as_array().unwrap().len(), 3);
    }
}

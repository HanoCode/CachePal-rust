//! 发现本机 AI 会话，并把每个会话拥有的文件组织成隔离区 Session。
//!
//! 只读：本模块从不修改、移动或删除会话文件。「删除一个会话」只覆盖该会话
//! 独占的数据（transcript、同名附属目录、session-env、file-history、todos）；
//! 跨会话共享的存储只记入 IndexRefs 并在清单中标明「不移动」。

use crate::aicost::Tokens;
use crate::quarantine::{Artifact, Session};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;

pub const VIEW_SCHEMA_VERSION: u32 = 1;
/// 聚合只是按元数据分组的认知辅助，不判断内容是否重复。
pub const VIEW_DISCLAIMER: &str =
    "聚合视图按项目目录与会话 ID 前缀分组，是认知辅助，不等于内容去重或合并。删除仍针对单个会话。";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    #[serde(flatten)]
    pub session: Session,
    #[serde(rename = "totalBytes")]
    pub total_bytes: i64,
    #[serde(rename = "fileCount")]
    pub file_count: i64,
    #[serde(rename = "modTime")]
    pub mod_time: String,
    /// 对话记录文件的 atime；noatime 卷上可能早于 ModTime。
    #[serde(rename = "accessTime")]
    pub access_time: String,
    #[serde(rename = "lastUsed")]
    pub last_used: String,
    #[serde(default)]
    pub tokens: Tokens,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub tokens_by_model: HashMap<String, Tokens>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub tokens_by_day: HashMap<String, Tokens>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub tokens_by_model_day: HashMap<String, HashMap<String, Tokens>>,
}

static UUID_RE: OnceLock<regex::Regex> = OnceLock::new();

/// 会话 ID 是 UUID；找不到 regex 库时退化为「8+ 段十六进制连字符」判断。
fn uuid_like(s: &str) -> bool {
    let re = UUID_RE.get_or_init(|| {
        regex::Regex::new("^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$").unwrap()
    });
    re.is_match(s)
}

fn first_uuid(s: &str) -> Option<String> {
    // 提取第一个形如 UUID 的子串。
    let bytes = s.as_bytes();
    let mut i = 0;
    while i + 36 <= bytes.len() {
        let candidate = &s[i..i + 36];
        if uuid_like(candidate) {
            return Some(candidate.to_string());
        }
        i += 1;
    }
    None
}

fn fmt_time(t: std::time::SystemTime) -> String {
    let ms = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0);
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

fn access_time(meta: &std::fs::Metadata) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let secs = meta.atime();
        chrono::DateTime::<chrono::Utc>::from_timestamp(secs, 0)
            .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
            .unwrap_or_default()
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        String::new()
    }
}

/// 返回 home 下全部 CLI 会话，按 LastUsed 倒序；单会话解析失败只跳过。
pub fn discover(home: &str) -> Vec<Info> {
    let mut out = Vec::new();
    out.extend(discover_claude(home));
    out.extend(discover_codex(home));
    for (agent, env, dir) in [
        ("workbuddy", "WORKBUDDY_CONFIG_DIR", ".workbuddy"),
        ("qoder", "QODER_CONFIG_DIR", ".qoder"),
        ("workbuddy-ai", "", ".workbuddy-ai"),
        ("codebuddy", "CODEBUDDY_CONFIG_DIR", ".codebuddy"),
    ] {
        out.extend(discover_cli(&config_home(home, env, dir), agent));
    }
    out.sort_by(|a, b| b.last_used.cmp(&a.last_used));
    out
}

/// 遵循各 CLI 的配置目录环境变量；注入非真实 home 时忽略环境变量。
fn config_home(home: &str, env: &str, dir: &str) -> PathBuf {
    let real_home = std::env::var_os("HOME").map(|h| h.to_string_lossy().into_owned());
    if real_home.as_deref() == Some(home)
        && !env.is_empty()
        && let Ok(v) = std::env::var(env)
    {
        let v = v.trim();
        if !v.is_empty() {
            let p = Path::new(v);
            return if p.is_absolute() {
                p.to_path_buf()
            } else {
                Path::new(home).join(v)
            };
        }
    }
    Path::new(home).join(dir)
}

fn existing(paths: Vec<PathBuf>) -> Vec<String> {
    paths
        .into_iter()
        .filter(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

fn discover_claude(home: &str) -> Vec<Info> {
    let root = Path::new(home).join(".claude");
    let projects = root.join("projects");
    let mut transcripts: Vec<PathBuf> = Vec::new();
    if let Ok(dirs) = std::fs::read_dir(&projects) {
        for d in dirs.flatten() {
            if !d.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            if let Ok(files) = std::fs::read_dir(d.path()) {
                for f in files.flatten() {
                    let name = f.file_name().to_string_lossy().into_owned();
                    if name.ends_with(".jsonl") {
                        transcripts.push(f.path());
                    }
                }
            }
        }
    }
    transcripts.sort();
    let mut out = Vec::new();
    for t in transcripts {
        let id = t
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !uuid_like(&id) {
            continue;
        }
        let mut s = Session {
            id: id.clone(),
            agent: "claude".into(),
            project: t
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            ..Session::default()
        };
        s.artifacts.push(Artifact {
            path: t.to_string_lossy().into_owned(),
            role: "transcript".into(),
        });
        let dir = t.parent().unwrap_or(&projects).to_path_buf();
        for side in [
            dir.join(&id),
            root.join("session-env").join(&id),
            root.join("file-history").join(&id),
        ] {
            if side.exists() {
                s.artifacts.push(Artifact {
                    path: side.to_string_lossy().into_owned(),
                    role: "sidecar".into(),
                });
            }
        }
        let mut todos: Vec<PathBuf> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(root.join("todos")) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with(&format!("{id}-")) {
                    todos.push(e.path());
                }
            }
        }
        todos.sort();
        for td in todos {
            s.artifacts.push(Artifact {
                path: td.to_string_lossy().into_owned(),
                role: "sidecar".into(),
            });
        }
        let stats = scan_transcript(&t);
        s.message_count = stats.messages;
        s.attachment_refs = stats.attachments;
        if !stats.cwd.is_empty() {
            s.project = stats.cwd.clone();
        }
        let mut info = finish(s, &t);
        info.tokens = stats.tokens;
        info.tokens_by_model = stats.tokens_by_model;
        info.tokens_by_day = stats.tokens_by_day;
        info.tokens_by_model_day = stats.tokens_by_model_day;
        out.push(info);
    }
    out
}

fn discover_codex(home: &str) -> Vec<Info> {
    let root = Path::new(home).join(".codex");
    let mut refs = existing(vec![root.join("session_index.jsonl")]);
    let mut dbs: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&root) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("state_") && name.ends_with(".sqlite") {
                dbs.push(e.path());
            }
        }
    }
    dbs.sort();
    refs.extend(dbs.iter().map(|p| p.to_string_lossy().into_owned()));
    let mut out = Vec::new();
    for entry in walkdir::WalkDir::new(root.join("sessions"))
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        if !p.to_string_lossy().ends_with(".jsonl") {
            continue;
        }
        let Some(id) = first_uuid(
            &p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        ) else {
            continue;
        };
        let mut s = Session {
            id: id.clone(),
            agent: "codex".into(),
            index_refs: refs.clone(),
            ..Session::default()
        };
        s.artifacts.push(Artifact {
            path: p.to_string_lossy().into_owned(),
            role: "transcript".into(),
        });
        let stats = scan_transcript(p);
        s.message_count = stats.messages;
        s.attachment_refs = stats.attachments;
        s.project = stats.cwd.clone();
        let mut info = finish(s, p);
        info.tokens = stats.tokens;
        info.tokens_by_model = stats.tokens_by_model;
        info.tokens_by_day = stats.tokens_by_day;
        info.tokens_by_model_day = stats.tokens_by_model_day;
        out.push(info);
    }
    out
}

/// WorkBuddy / Qoder / CodeBuddy 类布局：`projects/<项目>/<会话 id>.jsonl`。
/// 消息数不做全文扫描（目录可达数十 GB），按显示约定给 -1。
fn discover_cli(base: &Path, agent: &str) -> Vec<Info> {
    let root = base.join("projects");
    let mut order: Vec<(String, PathBuf, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in walkdir::WalkDir::new(&root)
        .follow_links(false)
        .max_depth(2)
        .into_iter()
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        if !p.to_string_lossy().ends_with(".jsonl") {
            continue;
        }
        let rel = match p.strip_prefix(&root) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let mut comps = rel.components();
        let proj = comps
            .next()
            .map(|c| c.as_os_str().to_string_lossy().into_owned());
        let file = comps
            .next()
            .map(|c| c.as_os_str().to_string_lossy().into_owned());
        let (Some(proj), Some(file)) = (proj, file) else {
            continue; // 子代理/工作流文件由父会话 sidecar 覆盖
        };
        let Some(id) = file.strip_suffix(".jsonl") else {
            continue;
        };
        let id = id.to_string();
        if !uuid_like(&id) || !seen.insert(id.clone()) {
            continue;
        }
        order.push((id, p.to_path_buf(), proj));
    }
    let mut out = Vec::new();
    for (id, t, proj) in order {
        let mut s = Session {
            id: id.clone(),
            agent: agent.into(),
            project: proj.clone(),
            message_count: -1,
            ..Session::default()
        };
        s.artifacts.push(Artifact {
            path: t.to_string_lossy().into_owned(),
            role: "transcript".into(),
        });
        let dir = t
            .parent()
            .map(|d| d.to_path_buf())
            .unwrap_or_else(|| root.clone());
        let (title, project) = peek_cli_head(&t, &proj);
        for side in [
            dir.join(&id),
            dir.join(format!("{id}.meta.json")),
            base.join("file-history").join(&id),
        ] {
            if side.exists() {
                s.artifacts.push(Artifact {
                    path: side.to_string_lossy().into_owned(),
                    role: "sidecar".into(),
                });
            }
        }
        if !title.is_empty() {
            s.title = title;
        }
        if !project.is_empty() {
            s.project = project;
        }
        out.push(finish_light(s, &t));
    }
    out
}

/// 只读头部取标题与项目，不做全文扫描。
fn peek_cli_head(path: &Path, fallback_project: &str) -> (String, String) {
    let Ok(f) = std::fs::File::open(path) else {
        return (String::new(), fallback_project.to_string());
    };
    let mut head = String::new();
    let mut limited = f.take(16 * 1024);
    let _ = limited.read_to_string(&mut head);
    let mut title = String::new();
    if let Some(v) = extract_json_string(&head, "customTitle") {
        title = v;
    }
    if title.is_empty()
        && let Some(v) = extract_json_string(&head, "aiTitle")
    {
        title = v;
    }
    if title.is_empty()
        && let Some(v) = extract_json_string(&head, "title")
    {
        title = v;
    }
    let mut project = fallback_project.to_string();
    if let Some(v) = extract_json_string(&head, "cwd") {
        project = v;
    }
    (title, project)
}

/// 在截断的 JSON 文本里提取 "key":"value" 形式的第一个值。
fn extract_json_string(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":\"");
    let i = text.find(&needle)? + needle.len();
    let rest = &text[i..];
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(e) = chars.next() {
                    match e {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        other => out.push(other),
                    }
                }
            }
            '"' => break,
            other => out.push(other),
        }
        if out.chars().count() >= 120 {
            break;
        }
    }
    Some(out)
}

/// 完整统计：递归测量全部 artifact、取 transcript 的时间。
fn finish(s: Session, transcript: &Path) -> Info {
    let mut info = Info {
        session: s,
        ..Info::default()
    };
    for a in &info.session.artifacts {
        let p = Path::new(&a.path);
        if let Ok(meta) = std::fs::symlink_metadata(p) {
            if meta.file_type().is_file() {
                info.total_bytes += meta.len() as i64;
                info.file_count += 1;
            }
        } else {
            for entry in walkdir::WalkDir::new(p)
                .follow_links(false)
                .into_iter()
                .flatten()
            {
                if entry.file_type().is_file()
                    && let Ok(meta) = entry.metadata()
                {
                    info.total_bytes += meta.len() as i64;
                    info.file_count += 1;
                }
            }
        }
    }
    if let Ok(meta) = std::fs::symlink_metadata(transcript) {
        info.mod_time = meta.modified().ok().map(fmt_time).unwrap_or_default();
        info.access_time = access_time(&meta);
    }
    info.last_used = info.mod_time.clone();
    if info.access_time > info.last_used {
        info.last_used = info.access_time.clone();
    }
    info.session.last_active = chrono::DateTime::parse_from_rfc3339(&info.last_used)
        .map(|d| d.with_timezone(&chrono::Utc))
        .unwrap_or_else(|_| chrono::Utc::now());
    info
}

/// 首屏友好 sizes：只 stat 顶层路径，不递归（确认清单阶段会精确 measure）。
fn finish_light(s: Session, transcript: &Path) -> Info {
    let mut info = Info {
        session: s,
        ..Info::default()
    };
    for a in &info.session.artifacts {
        if let Ok(meta) = std::fs::symlink_metadata(&a.path) {
            if meta.file_type().is_file() {
                info.total_bytes += meta.len() as i64;
                info.file_count += 1;
            } else if meta.is_dir()
                && let Ok(entries) = std::fs::read_dir(&a.path)
            {
                for e in entries.flatten() {
                    if let Ok(m) = e.metadata()
                        && m.file_type().is_file()
                    {
                        info.total_bytes += m.len() as i64;
                        info.file_count += 1;
                    }
                }
            }
        }
    }
    if let Ok(meta) = std::fs::symlink_metadata(transcript) {
        info.mod_time = meta.modified().ok().map(fmt_time).unwrap_or_default();
        info.access_time = access_time(&meta);
    }
    info.last_used = info.mod_time.clone();
    if info.access_time > info.last_used {
        info.last_used = info.access_time.clone();
    }
    info.session.last_active = chrono::DateTime::parse_from_rfc3339(&info.last_used)
        .map(|d| d.with_timezone(&chrono::Utc))
        .unwrap_or_else(|_| chrono::Utc::now());
    info
}

#[derive(Debug, Default, Clone)]
struct TranscriptStats {
    messages: i64,
    attachments: i64,
    cwd: String,
    tokens: Tokens,
    tokens_by_model: HashMap<String, Tokens>,
    tokens_by_day: HashMap<String, Tokens>,
    tokens_by_model_day: HashMap<String, HashMap<String, Tokens>>,
}

fn day_of(ts: &str) -> String {
    if ts.len() < 10 {
        return String::new();
    }
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(ts) {
        return t.format("%Y-%m-%d").to_string();
    }
    ts[..10].to_string()
}

fn add_model_tokens(st: &mut TranscriptStats, model: &str, t: Tokens, day: &str) {
    let entry = st.tokens_by_model.entry(model.to_string()).or_default();
    entry.add(t);
    if !day.is_empty() {
        let d = st.tokens_by_day.entry(day.to_string()).or_default();
        d.add(t);
        let md = st
            .tokens_by_model_day
            .entry(model.to_string())
            .or_default()
            .entry(day.to_string())
            .or_default();
        md.add(t);
    }
    st.tokens.add(t);
}

/// 逐行统计消息条数、附件引用与可用 token 用量；只解析最外层元数据。
fn scan_transcript(path: &Path) -> TranscriptStats {
    let mut st = TranscriptStats::default();
    let Ok(f) = std::fs::File::open(path) else {
        return st;
    };
    let mut reader = BufReader::new(f);
    let mut line = String::new();
    let mut codex_model = String::new();
    let mut codex_prev: HashMap<String, Tokens> = HashMap::new();
    let mut claude_usage: HashMap<String, (String, String, Tokens)> = HashMap::new();
    let mut line_no = 0usize;
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        line_no += 1;
        let Ok(head) = serde_json::from_str::<serde_json::Value>(line.trim()) else {
            continue;
        };
        let ty = head
            .get("type")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let cwd = head
            .get("cwd")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let timestamp = head
            .get("timestamp")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let payload = head.get("payload");
        let payload_type = payload
            .and_then(|p| p.get("type"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let payload_cwd = payload
            .and_then(|p| p.get("cwd"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let day = day_of(timestamp);
        match ty {
            "user" | "assistant" => st.messages += 1,
            "response_item" if payload_type == "message" => st.messages += 1,
            "turn_context" | "session_meta" => {
                let m = payload
                    .and_then(|p| p.get("model"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                let m = if m.is_empty() {
                    payload
                        .and_then(|p| p.get("model_name"))
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                } else {
                    m
                };
                if !m.is_empty() {
                    codex_model = m.to_string();
                }
            }
            _ => {}
        }
        if st.cwd.is_empty() && (!cwd.is_empty() || !payload_cwd.is_empty()) {
            st.cwd = if cwd.is_empty() {
                payload_cwd.to_string()
            } else {
                cwd.to_string()
            };
        }
        st.attachments += (line.matches("\"type\":\"image\"").count()
            + line.matches("\"type\":\"document\"").count()
            + line.matches("\"type\":\"input_image\"").count()) as i64;
        // Claude Code：assistant 行的 message.usage；同 id 只保留最后一次。
        if line.contains("\"usage\"")
            && let Some(usage) = head.get("message").and_then(|m| m.get("usage"))
        {
            let input = usage
                .get("input_tokens")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            let output = usage
                .get("output_tokens")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            let cache_read = usage
                .get("cache_read_input_tokens")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            let cache_write = usage
                .get("cache_creation_input_tokens")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            let model = head
                .get("message")
                .and_then(|m| m.get("model"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string();
            let id = head
                .get("message")
                .and_then(|m| m.get("id"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let key = if id.is_empty() {
                format!("line-{line_no}")
            } else {
                id.to_string()
            };
            claude_usage.insert(
                key,
                (
                    model,
                    day.clone(),
                    Tokens {
                        input,
                        output,
                        cache_read,
                        cache_write,
                    },
                ),
            );
        }
        // Codex：token_count 事件携带累计用量，取相邻差值。
        if line.contains("\"token_count\"")
            && ty == "token_count"
            && let Some(total) = payload
                .and_then(|p| p.get("info"))
                .and_then(|i| i.get("total_token_usage"))
        {
            let input = total
                .get("input_tokens")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            let cached = total
                .get("cached_input_tokens")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            let cache_write = total
                .get("cache_write_input_tokens")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            let output = total
                .get("output_tokens")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            let input = (input - cached - cache_write).max(0);
            let candidate = Tokens {
                input,
                output,
                cache_read: cached,
                cache_write,
            };
            let prev = codex_prev.get(&codex_model).copied().unwrap_or_default();
            let delta = Tokens {
                input: (candidate.input - prev.input).max(0),
                output: (candidate.output - prev.output).max(0),
                cache_read: (candidate.cache_read - prev.cache_read).max(0),
                cache_write: (candidate.cache_write - prev.cache_write).max(0),
            };
            codex_prev.insert(codex_model.clone(), candidate);
            if delta.total() > 0 {
                add_model_tokens(&mut st, &codex_model, delta, &day);
            }
        }
    }
    for (model, day, tokens) in claude_usage.values() {
        if tokens.total() == 0 {
            continue;
        }
        let model = if model.is_empty() { "unknown" } else { model };
        add_model_tokens(&mut st, model, *tokens, day);
    }
    st
}

// ---------------------------------------------------------------------------
// 聚合视图
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgeBuckets {
    pub within7d: i64,
    pub d7to30: i64,
    pub over30d: i64,
    pub bytes_within7d: i64,
    pub bytes7to30: i64,
    pub bytes_over30d: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub key: String,
    pub agent: String,
    pub project: String,
    #[serde(rename = "idPrefix")]
    pub id_prefix: String,
    #[serde(rename = "sessionCount")]
    pub session_count: i64,
    #[serde(rename = "fileCount")]
    pub file_count: i64,
    #[serde(rename = "totalBytes")]
    pub total_bytes: i64,
    pub ages: AgeBuckets,
    pub newest: String,
    pub oldest: String,
    #[serde(rename = "sessionIds")]
    pub session_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u32,
    #[serde(rename = "generatedAt")]
    pub generated_at: String,
    #[serde(rename = "prefixLen")]
    pub prefix_len: i64,
    pub disclaimer: String,
    pub boundary: String,
    pub groups: Vec<Group>,
}

/// 按 agent + 项目目录 + 会话 ID 前 prefixLen 个字符分组；prefixLen=0 只按项目。
pub fn aggregate(infos: &[Info], prefix_len: usize, now: chrono::DateTime<chrono::Utc>) -> View {
    let mut v = View {
        schema_version: VIEW_SCHEMA_VERSION,
        generated_at: now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        prefix_len: prefix_len as i64,
        disclaimer: VIEW_DISCLAIMER.into(),
        boundary: crate::quarantine::BOUNDARY_NOTICE.into(),
        groups: Vec::new(),
    };
    let mut by_key: HashMap<String, Group> = HashMap::new();
    for info in infos {
        let prefix = if prefix_len > 0 && info.session.id.len() >= prefix_len {
            info.session.id[..prefix_len].to_string()
        } else {
            String::new()
        };
        let key = format!("{}|{}|{}", info.session.agent, info.session.project, prefix);
        let g = by_key.entry(key.clone()).or_insert_with(|| Group {
            key: key.clone(),
            agent: info.session.agent.clone(),
            project: info.session.project.clone(),
            id_prefix: prefix,
            ..Group::default()
        });
        g.session_count += 1;
        g.file_count += info.file_count;
        g.total_bytes += info.total_bytes;
        g.session_ids.push(info.session.id.clone());
        let hours = (now - info.session.last_active).num_hours();
        if hours <= 24 * 7 {
            g.ages.within7d += 1;
            g.ages.bytes_within7d += info.total_bytes;
        } else if hours <= 24 * 30 {
            g.ages.d7to30 += 1;
            g.ages.bytes7to30 += info.total_bytes;
        } else {
            g.ages.over30d += 1;
            g.ages.bytes_over30d += info.total_bytes;
        }
        if g.newest.is_empty() || info.last_used > g.newest {
            g.newest = info.last_used.clone();
        }
        if g.oldest.is_empty() || info.last_used < g.oldest {
            g.oldest = info.last_used.clone();
        }
    }
    let mut groups: Vec<Group> = by_key.into_values().collect();
    for g in &mut groups {
        g.session_ids.sort();
    }
    groups.sort_by_key(|g| std::cmp::Reverse(g.total_bytes));
    v.groups = groups;
    v
}

/// 把用户选中的组展开为会话列表，交给隔离区 build_plan。
pub fn select_for_quarantine(
    v: &View,
    group_keys: &[String],
    infos: &[Info],
) -> Result<Vec<Info>, String> {
    let want: std::collections::HashSet<&str> = group_keys.iter().map(|s| s.as_str()).collect();
    let mut ids = std::collections::HashSet::new();
    let mut found = 0;
    for g in &v.groups {
        if want.contains(g.key.as_str()) {
            found += 1;
            for id in &g.session_ids {
                ids.insert(id.clone());
            }
        }
    }
    if found != want.len() {
        return Err(format!(
            "有 {} 个分组不在当前视图中，请刷新后重试",
            want.len() - found
        ));
    }
    Ok(infos
        .iter()
        .filter(|i| {
            ids.contains(&format!("{}|{}", i.session.agent, i.session.id))
                || ids.contains(&i.session.id)
        })
        .cloned()
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-sessions-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    const SID: &str = "11111111-2222-3333-4444-555555555555";

    fn claude_fixture(home: &Path) {
        let proj = home.join(format!(".claude/projects/-home-proj/{SID}.jsonl"));
        std::fs::create_dir_all(proj.parent().unwrap()).unwrap();
        std::fs::write(
            &proj,
            concat!(
                r#"{"type":"user","cwd":"/home/proj","timestamp":"2026-12-01T10:00:00Z"}"#, "\n",
                r#"{"type":"assistant","message":{"id":"m1","model":"claude-sonnet-5-5","usage":{"input_tokens":10,"output_tokens":20}},"timestamp":"2026-12-01T10:01:00Z"}"#, "\n",
                r#"{"type":"assistant","message":{"id":"m1","model":"claude-sonnet-5-5","usage":{"input_tokens":10,"output_tokens":20}},"timestamp":"2026-12-01T10:02:00Z"}"#, "\n",
            ),
        )
        .unwrap();
        std::fs::create_dir_all(home.join(format!(".claude/file-history/{SID}"))).unwrap();
    }

    fn codex_fixture(home: &Path) {
        let dir = home.join(".codex/sessions/2026/12/01");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("rollout-{SID}.jsonl")),
            concat!(
                r#"{"timestamp":"2026-12-01T09:00:00Z","type":"session_meta","payload":{"model":"gpt-6"}}"#, "\n",
                r#"{"timestamp":"2026-12-01T09:01:00Z","type":"token_count","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":40,"cache_write_input_tokens":10,"output_tokens":50}}}}"#, "\n",
                r#"{"timestamp":"2026-12-01T09:02:00Z","type":"response_item","payload":{"type":"message"}}"#, "\n",
            ),
        )
        .unwrap();
        std::fs::write(home.join(".codex/session_index.jsonl"), b"{}\n").unwrap();
    }

    #[test]
    fn discovers_claude_and_codex_with_tokens() {
        let home = temp_home("disc");
        claude_fixture(&home);
        codex_fixture(&home);
        let infos = discover(&home.to_string_lossy());
        let claude = infos
            .iter()
            .find(|i| i.session.agent == "claude")
            .expect("claude session");
        assert_eq!(claude.session.id, SID);
        assert_eq!(claude.session.message_count, 3);
        assert_eq!(claude.session.project, "/home/proj");
        // 同一 message.id 的重复流式行只计一次。
        assert_eq!(claude.tokens.input, 10);
        assert_eq!(claude.tokens.output, 20);
        assert!(claude.session.artifacts.len() >= 2); // transcript + sidecar
        let codex = infos
            .iter()
            .find(|i| i.session.agent == "codex")
            .expect("codex session");
        assert_eq!(codex.session.message_count, 1);
        assert_eq!(codex.tokens.input, 50); // 100 - 40 - 10
        assert_eq!(codex.tokens.cache_read, 40);
        assert_eq!(codex.tokens_by_model.get("gpt-6").unwrap().output, 50);
        assert!(!codex.session.index_refs.is_empty());
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn aggregate_groups_and_select_expands() {
        let infos = vec![Info {
            session: Session {
                id: SID.into(),
                agent: "claude".into(),
                project: "proj".into(),
                last_active: chrono::Utc::now(),
                ..Session::default()
            },
            total_bytes: 1024,
            file_count: 1,
            ..Info::default()
        }];
        let v = aggregate(&infos, 8, chrono::Utc::now());
        assert_eq!(v.groups.len(), 1);
        assert_eq!(v.groups[0].id_prefix, "11111111");
        let selected = select_for_quarantine(&v, &[v.groups[0].key.clone()], &infos).unwrap();
        assert_eq!(selected.len(), 1);
        assert!(select_for_quarantine(&v, &["missing".into()], &infos).is_err());
    }

    #[test]
    fn non_uuid_files_are_ignored() {
        let home = temp_home("nuuid");
        let p = home.join(".claude/projects/x/not-a-uuid.jsonl");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"{}").unwrap();
        assert!(discover(&home.to_string_lossy()).is_empty());
        std::fs::remove_dir_all(home).unwrap();
    }
}

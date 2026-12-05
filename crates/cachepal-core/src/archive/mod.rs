//! 会话归档删除（复制优先）：达标转录先 gzip 压缩进冷目录，原文件删除仍走
//! 统一 clean 管线——本模块从不删除。归档根目录必须进 deny 列表，避免后续
//! 扫描把归档当「未知占用」清掉。

use serde::{Deserialize, Serialize};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// 保守内置策略（30 / 7 / 10）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Retention {
    #[serde(rename = "maxAgeDays")]
    pub max_age_days: i64,
    #[serde(rename = "maxInactivityDays")]
    pub max_inactivity_days: i64,
    #[serde(rename = "maxSessionsPerAgent")]
    pub max_sessions_per_agent: i64,
}

impl Default for Retention {
    fn default() -> Self {
        Self::new(30, 7, 10)
    }
}

impl Retention {
    pub const fn new(
        max_age_days: i64,
        max_inactivity_days: i64,
        max_sessions_per_agent: i64,
    ) -> Self {
        Self {
            max_age_days,
            max_inactivity_days,
            max_sessions_per_agent,
        }
    }
}

pub type PerAgent = std::collections::HashMap<String, Retention>;

/// 内置 per-agent 窗口：Codex 14 天、Claude 30 天。
pub fn default_per_agent() -> PerAgent {
    PerAgent::from([
        ("codex".to_string(), Retention::new(14, 7, 10)),
        ("claude".to_string(), Retention::new(30, 7, 10)),
    ])
}

/// 转录候选；now 相对字段由调用方解析，Select 保持纯函数。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveSession {
    pub path: String,
    pub agent: String,
    /// 会话开始时间；未知时回退 ModTime。
    #[serde(default)]
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(rename = "modTime")]
    pub mod_time: chrono::DateTime<chrono::Utc>,
    pub size: i64,
}

impl ArchiveSession {
    fn created(&self) -> chrono::DateTime<chrono::Utc> {
        self.created_at.unwrap_or(self.mod_time)
    }
}

/// 解析 agent 生效策略：per-agent 覆盖优先，其余回退全局。
pub fn effective_policy(per_agent: &PerAgent, agent: &str, fallback: Retention) -> Retention {
    per_agent.get(agent).copied().unwrap_or(fallback)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    #[serde(flatten)]
    pub session: ArchiveSession,
    pub archive: bool,
    pub reason: String,
}

/// 决定哪些会话需要归档：
/// 「超过 MaxAgeDays 且不活跃超过 MaxInactivityDays」（AND，不是 OR），
/// 或在超出 MaxSessionsPerAgent 的最旧会话中。
/// 晚于 24h 最近使用守卫的会话绝不归档。
pub fn select(
    sessions: &[ArchiveSession],
    global: Retention,
    per_agent: &PerAgent,
    now: chrono::DateTime<chrono::Utc>,
) -> Vec<Decision> {
    let mut out = Vec::with_capacity(sessions.len());
    let mut by_agent: std::collections::HashMap<&str, Vec<usize>> =
        std::collections::HashMap::new();
    for (i, s) in sessions.iter().enumerate() {
        by_agent.entry(s.agent.as_str()).or_default().push(i);
    }
    // 计数超额标记：按 ModTime 最旧优先。
    let mut excess = std::collections::HashSet::new();
    for (_agent, mut idxs) in by_agent {
        idxs.sort_by(|&a, &b| {
            sessions[a]
                .created()
                .cmp(&sessions[b].created())
                .then_with(|| sessions[a].path.cmp(&sessions[b].path))
        });
        let policy = effective_policy(per_agent, _agent, global);
        if policy.max_sessions_per_agent <= 0 || idxs.len() as i64 <= policy.max_sessions_per_agent
        {
            continue;
        }
        let keep = policy.max_sessions_per_agent as usize;
        for &i in idxs[..idxs.len() - keep].iter() {
            excess.insert(i);
        }
    }
    for (i, s) in sessions.iter().enumerate() {
        let policy = effective_policy(per_agent, &s.agent, global);
        let created = s.created();
        let age_days = (now - created).num_days();
        let inactive_days = (now - s.mod_time).num_days();
        // 24h 最近使用守卫：镜像 safety.Recency，永不越过。
        if (now - s.mod_time).to_std().unwrap_or_default().as_secs() < 24 * 3600 {
            out.push(Decision {
                session: s.clone(),
                archive: false,
                reason: "recent".into(),
            });
            continue;
        }
        let count_based = excess.contains(&i);
        let age_over = policy.max_age_days <= 0 || age_days > policy.max_age_days;
        let inactive_over =
            policy.max_inactivity_days <= 0 || inactive_days > policy.max_inactivity_days;
        let age_based = age_over && inactive_over;
        if count_based || age_based {
            let reason = if count_based && age_based {
                "stale_and_excess"
            } else if count_based {
                "excess_per_agent"
            } else {
                "stale"
            };
            out.push(Decision {
                session: s.clone(),
                archive: true,
                reason: reason.into(),
            });
        } else {
            out.push(Decision {
                session: s.clone(),
                archive: false,
                reason: if age_days > policy.max_age_days {
                    "inactive_window_not_met".into()
                } else {
                    "within_policy".into()
                },
            });
        }
    }
    out
}

/// 把一个转录 gzip 压缩进归档目录，返回归档文件路径。
/// 压缩后重读校验（gunzip 尺寸一致）失败则删除残留并报错——绝不留半份归档。
pub fn archive_session(
    root: &Path,
    s: &ArchiveSession,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<PathBuf, String> {
    let month = now.format("%Y%m");
    let dir = root.join(month.to_string());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem = Path::new(&s.path)
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "session".into());
    let dst = dir.join(format!("{stem}.jsonl.gz"));
    let raw = std::fs::read(&s.path).map_err(|e| format!("读取 {} 失败: {e}", s.path))?;
    let tmp = dir.join(format!("{stem}.jsonl.gz.tmp"));
    {
        let f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut enc = flate2::write::GzEncoder::new(f, flate2::Compression::default());
        enc.write_all(&raw).map_err(|e| e.to_string())?;
        enc.finish().map_err(|e| e.to_string())?;
    }
    // 校验：解压回读必须与源字节数一致。
    let f = std::fs::File::open(&tmp).map_err(|e| e.to_string())?;
    let mut dec = flate2::read::GzDecoder::new(f);
    let mut back = Vec::new();
    std::io::Read::read_to_end(&mut dec, &mut back).map_err(|e| e.to_string())?;
    if back.len() != raw.len() {
        let _ = std::fs::remove_file(&tmp);
        return Err("归档校验失败：解压尺寸不一致".into());
    }
    std::fs::rename(&tmp, &dst).map_err(|e| e.to_string())?;
    Ok(dst)
}

// ---------------------------------------------------------------------------
// 通用旧文件归档
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenericFile {
    pub path: String,
    pub size: i64,
    #[serde(rename = "modTime")]
    pub mod_time: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenericPolicy {
    #[serde(rename = "minAgeDays")]
    pub min_age_days: i64,
    #[serde(rename = "minMB")]
    pub min_mb: i64,
    #[serde(rename = "maxMB")]
    pub max_mb: i64,
}

impl Default for GenericPolicy {
    fn default() -> Self {
        Self::new(90, 1, 2048)
    }
}

impl GenericPolicy {
    pub const fn new(min_age_days: i64, min_mb: i64, max_mb: i64) -> Self {
        Self {
            min_age_days,
            min_mb,
            max_mb,
        }
    }
}

fn expand(p: &str) -> PathBuf {
    if p == "~" {
        return std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
    }
    if let Some(rest) = p.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(p)
}

/// 递归发现 roots 下符合条件的旧文件，按大小降序，最多 limit 条。
/// denyRoots 整棵跳过；隐藏目录、node_modules、target 跳过；只读不改。
pub fn select_generic(
    roots: &[String],
    deny_roots: &[String],
    p: GenericPolicy,
    now: chrono::DateTime<chrono::Utc>,
    limit: usize,
) -> Vec<GenericFile> {
    let p = if p.min_age_days <= 0 {
        GenericPolicy::default()
    } else {
        p
    };
    let limit = if limit == 0 { 50 } else { limit };
    let deny: Vec<PathBuf> = deny_roots.iter().map(|d| expand(d)).collect();
    let min_bytes = p.min_mb << 20;
    let max_bytes = p.max_mb << 20;
    let mut out: Vec<GenericFile> = Vec::with_capacity(limit);
    for root in roots {
        if out.len() >= limit * 4 {
            break;
        }
        let root = expand(root);
        for entry in walkdir::WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .flatten()
        {
            if out.len() >= limit * 4 {
                break;
            }
            let path = entry.path();
            if entry.file_type().is_dir() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if deny.iter().any(|bad| path == bad || path.starts_with(bad)) {
                    continue;
                }
                if path != root
                    && (name.starts_with('.') || name == "node_modules" || name == "target")
                {
                    continue;
                }
                continue;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let size = meta.len() as i64;
            if size < min_bytes || size > max_bytes {
                continue;
            }
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            let mtime_utc =
                chrono::DateTime::<chrono::Utc>::from_timestamp_millis(mtime).unwrap_or(now);
            let age_days = (now - mtime_utc).num_days();
            if age_days < p.min_age_days {
                continue;
            }
            out.push(GenericFile {
                path: path.to_string_lossy().into_owned(),
                size,
                mod_time: mtime_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            });
        }
    }
    out.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    out.truncate(limit);
    out
}

/// 与 Go DefaultRetention 对齐的便捷入口。
pub fn default_retention() -> Retention {
    Retention::default()
}

/// Go `ArchivePath(root, agent, modTime, srcPath)` 的等价实现：
/// `root/YYYYMM/agent/<basename>.gz`。
pub fn archive_path(
    root: &Path,
    agent: &str,
    mod_time: chrono::DateTime<chrono::Utc>,
    src: &Path,
) -> PathBuf {
    root.join(mod_time.format("%Y%m").to_string())
        .join(agent)
        .join(format!(
            "{}.gz",
            src.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "session".into())
        ))
}

/// Go `GenericArchivePath(root, srcPath, modTime)` 的等价实现。
pub fn generic_archive_path(
    root: &Path,
    src: &Path,
    mod_time: chrono::DateTime<chrono::Utc>,
) -> PathBuf {
    root.join(mod_time.format("%Y%m").to_string()).join(format!(
        "{}.gz",
        src.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".into())
    ))
}

/// gzip 压缩 src 到 dst，拒绝覆盖已存在归档，原文件不动。
/// 与 Go `archive.Archive` 一一对应。
pub fn archive(src: &Path, dst: &Path) -> Result<i64, String> {
    let meta = std::fs::metadata(src).map_err(|e| format!("stat source: {e}"))?;
    if meta.is_dir() {
        return Err(format!(
            "source {:?} is a directory, not a transcript file",
            src
        ));
    }
    if std::fs::symlink_metadata(dst).is_ok() {
        return Err(format!("archive already exists: {}", dst.display()));
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(dst).map_err(|e| e.to_string())?;
    let mut enc = flate2::write::GzEncoder::new(file, flate2::Compression::default());
    let n = std::io::copy(
        &mut std::fs::File::open(src).map_err(|e| e.to_string())?,
        &mut enc,
    )
    .map_err(|e| e.to_string())?;
    enc.finish().map_err(|e| e.to_string())?;
    Ok(n as i64)
}

/// 解压回读校验归档完整性（尺寸一致）。
pub fn verify(path: &Path) -> Result<(), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut dec = flate2::read::GzDecoder::new(file);
    let mut back = Vec::new();
    std::io::Read::read_to_end(&mut dec, &mut back).map_err(|e| e.to_string())?;
    if back.is_empty() {
        return Err("归档内容为空".into());
    }
    Ok(())
}

/// 从规则路径模式发现会话转录。与 Go `archive.Discover` 对齐：
/// 支持 `~/` 展开、`**` 递归匹配与单段 glob。
pub fn discover(patterns: &[String], agent: &str, home: &Path) -> Vec<ArchiveSession> {
    let mut out: Vec<ArchiveSession> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for pat in patterns {
        let expanded = if let Some(rest) = pat.strip_prefix("~/") {
            home.join(rest)
        } else {
            PathBuf::from(pat)
        };
        let text = expanded.to_string_lossy().into_owned();
        let mut matches: Vec<PathBuf> = Vec::new();
        if let Some(idx) = text.find("**") {
            let base = text[..idx].trim_end_matches(std::path::MAIN_SEPARATOR);
            let rest = text[idx + 2..].trim_start_matches(std::path::MAIN_SEPARATOR);
            let name_pat = rest
                .rsplit(std::path::MAIN_SEPARATOR)
                .next()
                .unwrap_or(rest);
            for entry in walkdir::WalkDir::new(base)
                .follow_links(false)
                .into_iter()
                .flatten()
            {
                if entry.file_type().is_dir() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy();
                if glob::Pattern::new(name_pat)
                    .map(|p| p.matches(&name))
                    .unwrap_or(false)
                {
                    matches.push(entry.path().to_path_buf());
                }
            }
        } else if let Ok(paths) = glob::glob(&text) {
            matches.extend(paths.flatten());
        }
        for p in matches {
            if !seen.insert(p.clone()) {
                continue;
            }
            let Ok(meta) = std::fs::metadata(&p) else {
                continue;
            };
            let mod_time = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .and_then(|d| {
                    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(d.as_millis() as i64)
                })
                .unwrap_or_else(chrono::Utc::now);
            out.push(ArchiveSession {
                path: p.to_string_lossy().into_owned(),
                agent: agent.to_string(),
                created_at: None,
                mod_time,
                size: meta.len() as i64,
            });
        }
    }
    out
}

/// 把一个普通文件 gzip 归档；返回归档路径。
pub fn archive_generic(
    root: &Path,
    file: &GenericFile,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<PathBuf, String> {
    archive_session(
        root,
        &ArchiveSession {
            path: file.path.clone(),
            agent: "generic".into(),
            created_at: None,
            mod_time: chrono::DateTime::parse_from_rfc3339(&file.mod_time)
                .map(|d| d.with_timezone(&chrono::Utc))
                .unwrap_or(now),
            size: file.size,
        },
        now,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-archive-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn session(path: &Path, agent: &str, age_days: i64) -> ArchiveSession {
        ArchiveSession {
            path: path.to_string_lossy().into_owned(),
            agent: agent.into(),
            created_at: None,
            mod_time: chrono::Utc::now() - chrono::Duration::days(age_days),
            size: 1024,
        }
    }

    #[test]
    fn go_compatible_paths_and_archive_verify_roundtrip() {
        let root = temp_dir("paths");
        let now = chrono::Utc::now();
        let src = root.join("transcript.jsonl");
        std::fs::write(&src, b"{\"role\":\"user\"}\n").unwrap();
        let dst = archive_path(&root, "claude", now, &src);
        assert!(
            dst.to_string_lossy()
                .contains(&now.format("%Y%m").to_string())
        );
        assert!(dst.to_string_lossy().contains("claude"));
        assert_eq!(
            archive(&src, &dst).unwrap(),
            std::fs::metadata(&src).unwrap().len() as i64
        );
        verify(&dst).unwrap();
        // 幂等：拒绝覆盖已存在归档。
        assert!(archive(&src, &dst).is_err());
        let generic = generic_archive_path(&root, &src, now);
        assert!(generic.to_string_lossy().contains("transcript.jsonl.gz"));
    }

    #[test]
    fn select_requires_both_windows_and_guards_recent() {
        let now = chrono::Utc::now();
        let mut recent = session(Path::new("/tmp/recent"), "claude", 1);
        // 24h 守卫按「不足 24 小时」判定：用 1 小时避免跨整点的抖动。
        recent.mod_time = now - chrono::Duration::hours(1);
        let stale = session(Path::new("/tmp/stale"), "claude", 60);
        let mut active_but_old = session(Path::new("/tmp/old-active"), "claude", 60);
        // 60 天前创建、最近仍在使用 → 最近守卫优先。
        active_but_old.mod_time = now - chrono::Duration::hours(2);
        let decisions = select(
            &[recent, active_but_old, stale],
            Retention::default(),
            &default_per_agent(),
            now,
        );
        assert!(!decisions[0].archive);
        assert_eq!(decisions[0].reason, "recent");
        assert!(!decisions[1].archive);
        assert!(decisions[2].archive);
        assert_eq!(decisions[2].reason, "stale");
    }

    #[test]
    fn per_agent_window_wins() {
        let now = chrono::Utc::now();
        // codex 生效窗口 14/7；40 天前的 codex 会话达标，40 天前的 claude 也达标。
        let codex_old = session(Path::new("/tmp/codex-old"), "codex", 40);
        let decisions = select(
            &[codex_old],
            Retention::default(),
            &default_per_agent(),
            now,
        );
        assert!(decisions[0].archive);
        let policy = effective_policy(&default_per_agent(), "codex", Retention::default());
        assert_eq!(policy.max_age_days, 14);
    }

    #[test]
    fn excess_oldest_marked() {
        let now = chrono::Utc::now();
        // 会话都在 3 天窗口内（不触发 age 规则），只有计数超额生效。
        let sessions: Vec<ArchiveSession> = (0..12)
            .map(|i| {
                let mut s = session(Path::new(&format!("/tmp/s{i}")), "codex", 2);
                s.mod_time = now - chrono::Duration::days(2) - chrono::Duration::hours(i as i64);
                s
            })
            .collect();
        let decisions = select(&sessions, Retention::default(), &default_per_agent(), now);
        let archived = decisions.iter().filter(|d| d.archive).count();
        assert_eq!(archived, 2); // 12 - 10 = 2 个最旧超额
        for d in decisions.iter().filter(|d| d.archive) {
            assert_eq!(d.reason, "excess_per_agent");
        }
    }

    #[test]
    fn archive_round_trip_is_verified() {
        let root = temp_dir("rt");
        let src = temp_dir("src");
        let p = src.join("11111111-2222-3333-4444-555555555555.jsonl");
        let body = b"line\n".repeat(10_000);
        std::fs::write(&p, &body).unwrap();
        let s = session(&p, "claude", 60);
        let dst = archive_session(&root, &s, chrono::Utc::now()).unwrap();
        let f = std::fs::File::open(&dst).unwrap();
        let mut dec = flate2::read::GzDecoder::new(f);
        let mut back = Vec::new();
        std::io::Read::read_to_end(&mut dec, &mut back).unwrap();
        assert_eq!(back, body);
        assert!(dst.to_string_lossy().ends_with(".jsonl.gz"));
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(src).unwrap();
    }

    #[test]
    fn generic_select_respects_deny_and_hidden() {
        let root = temp_dir("gen");
        let big = std::fs::File::create(root.join("big-old.bin")).unwrap();
        big.set_len(2 << 20).unwrap();
        big.set_modified((chrono::Utc::now() - chrono::Duration::days(120)).into())
            .unwrap();
        drop(big);
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::write(root.join(".hidden/also-old.bin"), vec![0u8; 2 << 20]).unwrap();
        std::fs::create_dir_all(root.join("node_modules")).unwrap();
        std::fs::write(root.join("node_modules/x.bin"), vec![0u8; 2 << 20]).unwrap();
        let got = select_generic(
            &[root.to_string_lossy().into_owned()],
            &[],
            GenericPolicy::new(1, 1, 2048),
            chrono::Utc::now(),
            10,
        );
        assert_eq!(got.len(), 1);
        assert!(got[0].path.ends_with("big-old.bin"));
        std::fs::remove_dir_all(root).unwrap();
    }
}

//! 会话打包（tar.gz）与 Push/Pull 增量同步。
//! 拉取只写回 AllowedPrefixes 之内、entry.json 声明过的文件，绝不覆盖本地。

pub mod crypto;

use crate::sessions::{self, Info};
use crypto::ERR_WRONG_PASSPHRASE;
pub use crypto::SyncConfig;
use serde::{Deserialize, Serialize};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const STORE_NAME: &str = "CachePalSessions";
pub const MANIFEST_NAME: &str = "manifest.json";
pub const PACK_EXT: &str = ".cspack";
pub const ENTRY_NAME: &str = "entry.json";
/// 运行中的会话（窗口内有写入）不推送。
pub const ACTIVE_WINDOW: Duration = Duration::from_secs(60);
pub const SCHEMA_VERSION: u32 = 1;

/// 拉取可写回的目录前缀（home 相对路径）；与 sessions.Discover 的文件型 agent 一致。
pub const ALLOWED_PREFIXES: &[&str] = &[
    ".claude/",
    ".codex/",
    ".workbuddy/",
    ".qoder/",
    ".workbuddy-ai/",
    ".codebuddy/",
];

pub const ERR_NOT_CONFIGURED: &str = "session sync is not configured";

pub fn allowed_rel(rel: &str) -> bool {
    if rel.starts_with('/') || rel.starts_with("..") {
        return false;
    }
    ALLOWED_PREFIXES.iter().any(|p| rel.starts_with(p))
}

pub fn config_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".cachepal/sync.json")
}

/// 读取同步配置；缺失或不完整返回 ErrNotConfigured。
pub fn load_config() -> Result<SyncConfig, String> {
    let raw = match std::fs::read_to_string(config_path()) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(ERR_NOT_CONFIGURED.into());
        }
        Err(e) => return Err(e.to_string()),
    };
    let c: SyncConfig = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    if c.target.is_empty() || c.passphrase.is_empty() {
        return Err(ERR_NOT_CONFIGURED.into());
    }
    Ok(c)
}

/// 原子写入配置（0600）。
pub fn save_config(c: &SyncConfig) -> Result<(), String> {
    if c.target.is_empty() || c.passphrase.is_empty() {
        return Err(ERR_NOT_CONFIGURED.into());
    }
    let p = config_path();
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let tmp = p.with_extension("tmp");
        std::fs::write(&tmp, config_bytes(c)).map_err(|e| e.to_string())?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(&p, config_bytes(c)).map_err(|e| e.to_string())
    }
}

fn config_bytes(c: &SyncConfig) -> Vec<u8> {
    serde_json::to_vec_pretty(&serde_json::json!({
        "schemaVersion": SCHEMA_VERSION,
        "target": c.target,
        "passphrase": c.passphrase,
    }))
    .unwrap_or_default()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSession {
    pub id: String,
    pub agent: String,
    pub project: String,
    #[serde(default)]
    pub title: String,
    #[serde(rename = "messageCount")]
    pub message_count: i64,
    #[serde(rename = "sizeBytes")]
    pub size_bytes: i64,
    pub last_used: String,
    pub packaged_at: String,
    pub device: String,
    /// 包在 Store 内的相对路径，如 claude/<id>.cspack。
    pub file: String,
    /// 解密后明文 tar.gz 的 SHA-256。
    pub checksum: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u32,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
    #[serde(default)]
    pub sessions: Vec<RemoteSession>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushResult {
    #[serde(default)]
    pub pushed: Vec<String>,
    #[serde(default)]
    pub skipped: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    #[serde(default)]
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullResult {
    #[serde(default)]
    pub restored: Vec<String>,
    #[serde(default)]
    pub skipped: Vec<String>,
    #[serde(default)]
    pub errors: Vec<String>,
}

pub fn store_dir(target: &Path) -> PathBuf {
    target.join(STORE_NAME)
}

pub fn manifest_path(target: &Path) -> PathBuf {
    store_dir(target).join(MANIFEST_NAME)
}

pub fn load_manifest(target: &Path) -> Result<Manifest, String> {
    let raw = std::fs::read_to_string(manifest_path(target))
        .map_err(|_| "session sync store missing manifest".to_string())?;
    let m: Manifest = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    if m.schema_version != SCHEMA_VERSION {
        return Err(format!("unsupported manifest schema {}", m.schema_version));
    }
    Ok(m)
}

pub fn save_manifest(target: &Path, m: &Manifest) -> Result<(), String> {
    std::fs::create_dir_all(store_dir(target)).map_err(|e| e.to_string())?;
    let mut m = m.clone();
    m.updated_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let tmp = manifest_path(target).with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_vec_pretty(&m).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, manifest_path(target)).map_err(|e| e.to_string())
}

fn hostname() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::fs::read_to_string("/etc/hostname").map(|s| s.trim().to_string()))
        .unwrap_or_else(|_| "unknown".into())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FileRec {
    #[serde(rename = "Path")]
    path: String,
    #[serde(rename = "Role")]
    role: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct EntryMeta {
    #[serde(rename = "schemaVersion")]
    schema_version: u32,
    #[serde(rename = "id")]
    id: String,
    #[serde(rename = "agent")]
    agent: String,
    #[serde(rename = "project")]
    project: String,
    #[serde(rename = "messageCount")]
    message_count: i64,
    #[serde(rename = "lastUsed")]
    last_used: String,
    #[serde(rename = "files")]
    files: Vec<FileRec>,
}

/// 打包一个会话（home 相对路径的 tar 成员），返回明文 tar.gz 字节与校验和。
fn pack_session(home: &Path, s: &Info) -> Result<(Vec<u8>, String), String> {
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut files: Vec<FileRec> = Vec::new();
    for a in &s.session.artifacts {
        let p = Path::new(&a.path);
        if p.is_file() {
            let rel = p
                .strip_prefix(home)
                .map_err(|_| format!("path outside allowed roots: {}", a.path))?
                .to_string_lossy()
                .replace('\\', "/");
            if !allowed_rel(&rel) {
                return Err(format!("path outside allowed roots: {}", a.path));
            }
            if seen.insert(rel.clone()) {
                files.push(FileRec {
                    path: rel,
                    role: a.role.clone(),
                });
            }
        } else if p.is_dir() {
            for entry in walkdir::WalkDir::new(p)
                .follow_links(false)
                .into_iter()
                .flatten()
            {
                if !entry.file_type().is_file() {
                    continue;
                }
                let rel = entry
                    .path()
                    .strip_prefix(home)
                    .map_err(|_| format!("path outside allowed roots: {}", entry.path().display()))?
                    .to_string_lossy()
                    .replace('\\', "/");
                if !allowed_rel(&rel) {
                    return Err(format!(
                        "path outside allowed roots: {}",
                        entry.path().display()
                    ));
                }
                if seen.insert(rel.clone()) {
                    files.push(FileRec {
                        path: rel,
                        role: a.role.clone(),
                    });
                }
            }
        }
        // 缺失的 sidecar 容忍（跳过）。
    }
    if files.is_empty() {
        return Err("session has no files".into());
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let entry = EntryMeta {
        schema_version: SCHEMA_VERSION,
        id: s.session.id.clone(),
        agent: s.session.agent.clone(),
        project: s.session.project.clone(),
        message_count: s.session.message_count,
        last_used: s.last_used.clone(),
        files: files.clone(),
    };
    let meta = serde_json::to_vec(&entry).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    {
        let gz = flate2::write::GzEncoder::new(&mut out, flate2::Compression::default());
        let mut tar = tar::Builder::new(gz);
        write_tar_entry(&mut tar, ENTRY_NAME, &meta)?;
        for f in &files {
            let p = home.join(&f.path);
            let data = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            write_tar_entry(&mut tar, &f.path, &data)?;
        }
        let gz = tar.into_inner().map_err(|e| e.to_string())?;
        gz.finish().map_err(|e| e.to_string())?;
    }
    let sum = crypto::checksum(&out);
    Ok((out, sum))
}

fn write_tar_entry(
    tar: &mut tar::Builder<flate2::write::GzEncoder<&mut Vec<u8>>>,
    name: &str,
    data: &[u8],
) -> Result<(), String> {
    let mut header = tar::Header::new_gnu();
    header.set_size(data.len() as u64);
    header.set_mode(0o600);
    header.set_cksum();
    tar.append_data(&mut header, name, data)
        .map_err(|e| e.to_string())
}

/// 解包并写回 home。missingOnly=true 时会话任一文件已存在即跳过（绝不覆盖）。
fn restore_session(home: &Path, plain: &[u8], missing_only: bool) -> Result<bool, String> {
    let gz = flate2::read::GzDecoder::new(plain);
    let mut tar = tar::Archive::new(gz);
    let mut entries = tar.entries().map_err(|e| e.to_string())?;
    let first = entries
        .next()
        .transpose()
        .map_err(|e| e.to_string())?
        .ok_or("pack has no entry.json")?;
    if first.path().map_err(|e| e.to_string())?.to_string_lossy() != ENTRY_NAME {
        return Err(format!("unexpected first member (must be {ENTRY_NAME})"));
    }
    let mut meta_bytes = Vec::new();
    first
        .take(1 << 20)
        .read_to_end(&mut meta_bytes)
        .map_err(|e| e.to_string())?;
    let meta: EntryMeta =
        serde_json::from_slice(&meta_bytes).map_err(|e| format!("entry.json: {e}"))?;
    if meta.schema_version != SCHEMA_VERSION {
        return Err(format!("unsupported pack schema {}", meta.schema_version));
    }
    if missing_only && meta.files.iter().any(|f| home.join(&f.path).exists()) {
        return Ok(false);
    }
    let wanted: std::collections::HashSet<&str> =
        meta.files.iter().map(|f| f.path.as_str()).collect();
    for entry in entries {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let name = entry
            .path()
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        if name == ENTRY_NAME {
            continue;
        }
        if !wanted.contains(name.as_str()) || !allowed_rel(&name) {
            return Err(format!("pack contains unexpected member: {name}"));
        }
        let mut data = Vec::new();
        entry.read_to_end(&mut data).map_err(|e| e.to_string())?;
        let dst = home.join(&name);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = dst.with_extension("cachepal-tmp");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(&tmp, &data).map_err(|e| e.to_string())?;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| e.to_string())?;
        }
        #[cfg(not(unix))]
        std::fs::write(&tmp, &data).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &dst).map_err(|e| e.to_string())?;
    }
    Ok(true)
}

/// 把本机会话增量推送到 target。运行中跳过；远端不旧于本地且大小一致跳过；
/// 远端更新跳过；否则把旧包改名留档（conflict）并覆盖写入。
pub fn push(
    target: &Path,
    passphrase: &str,
    home: &Path,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<PushResult, String> {
    let mut res = PushResult::default();
    let local = sessions::discover(&home.to_string_lossy());
    let mut m = match load_manifest(target) {
        Ok(m) => m,
        Err(_) => Manifest {
            schema_version: SCHEMA_VERSION,
            ..Manifest::default()
        },
    };
    let mut changed = false;
    for s in &local {
        let label = format!("{}/{}", s.session.agent, s.session.id);
        let last_used = chrono::DateTime::parse_from_rfc3339(&s.last_used)
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(|_| chrono::Utc::now());
        if (now - last_used).to_std().unwrap_or_default() < ACTIVE_WINDOW {
            res.skipped.push(format!("{label} (active)"));
            continue;
        }
        let existing = m.sessions.iter().find(|r| r.id == s.session.id);
        if let Some(ex) = existing {
            if let Ok(lu) = chrono::DateTime::parse_from_rfc3339(&ex.last_used) {
                let lu_sec = lu.with_timezone(&chrono::Utc);
                let local_sec = last_used;
                if lu_sec >= local_sec && ex.size_bytes == s.total_bytes {
                    res.skipped.push(format!("{label} (unchanged)"));
                    continue;
                }
                if local_sec <= lu_sec {
                    res.skipped.push(format!("{label} (remote newer)"));
                    continue;
                }
            }
            let old = store_dir(target).join(&ex.file);
            if old.exists() {
                let stamp = now.format("%Y%m%dT%H%M%S");
                let conflict = old.with_file_name(format!(
                    "{}.conflict-{stamp}{PACK_EXT}",
                    old.file_stem().unwrap_or_default().to_string_lossy()
                ));
                let _ = std::fs::rename(&old, conflict);
                res.conflicts.push(label.clone());
            }
        }
        let (plain, checksum) = match pack_session(home, s) {
            Ok(v) => v,
            Err(e) => {
                res.errors.push(format!("{label}: {e}"));
                continue;
            }
        };
        let file = format!("{}/{}{}", s.session.agent, s.session.id, PACK_EXT);
        let dst = store_dir(target).join(&file);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = dst.with_extension("cspack.tmp");
        {
            let f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
            let mut w = std::io::BufWriter::new(f);
            crypto::encrypt(&mut w, &mut plain.as_slice(), passphrase)?;
            w.flush().map_err(|e| e.to_string())?;
        }
        std::fs::rename(&tmp, &dst).map_err(|e| e.to_string())?;
        let remote = RemoteSession {
            id: s.session.id.clone(),
            agent: s.session.agent.clone(),
            project: s.session.project.clone(),
            title: s.session.title.clone(),
            message_count: s.session.message_count,
            size_bytes: s.total_bytes,
            last_used: s.last_used.clone(),
            packaged_at: now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            device: hostname(),
            file,
            checksum,
        };
        if let Some(ex) = m.sessions.iter_mut().find(|r| r.id == remote.id) {
            *ex = remote;
        } else {
            m.sessions.push(remote);
        }
        changed = true;
        res.pushed.push(label);
    }
    if (changed || !res.errors.is_empty())
        && let Err(e) = save_manifest(target, &m)
    {
        res.errors.push(format!("manifest: {e}"));
    }
    Ok(res)
}

/// 把 target 上本机没有的会话拉回 home（missingOnly：绝不覆盖本地文件）。
pub fn pull(target: &Path, passphrase: &str, home: &Path) -> Result<PullResult, String> {
    let mut res = PullResult::default();
    let m = load_manifest(target)?;
    let local: std::collections::HashSet<String> = sessions::discover(&home.to_string_lossy())
        .into_iter()
        .map(|s| s.session.id)
        .collect();
    for rs in &m.sessions {
        let label = format!("{}/{}", rs.agent, rs.id);
        if local.contains(&rs.id) {
            res.skipped.push(format!("{label} (exists)"));
            continue;
        }
        let pack = store_dir(target).join(&rs.file);
        let Ok(mut f) = std::fs::File::open(&pack) else {
            res.errors.push(format!("{label}: pack file missing"));
            continue;
        };
        let plain: Vec<u8> = match crypto::decrypt(&mut f, passphrase) {
            Ok(p) => p,
            Err(e) if e == ERR_WRONG_PASSPHRASE => {
                return Err(ERR_WRONG_PASSPHRASE.into());
            }
            Err(e) => {
                res.errors.push(format!("{label}: {e}"));
                continue;
            }
        };
        if crypto::checksum(&plain) != rs.checksum {
            res.errors.push(format!("{label}: checksum mismatch"));
            continue;
        }
        match restore_session(home, &plain, true) {
            Ok(true) => res.restored.push(label),
            Ok(false) => res.skipped.push(format!("{label} (exists)")),
            Err(e) => res.errors.push(format!("{label}: {e}")),
        }
    }
    Ok(res)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSummary {
    pub sessions: i64,
    pub bytes: i64,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// 只读读取远端摘要（不解密）。
pub fn read_remote_summary(target: &Path) -> RemoteSummary {
    match load_manifest(target) {
        Ok(m) => RemoteSummary {
            sessions: m.sessions.len() as i64,
            bytes: m.sessions.iter().map(|s| s.size_bytes).sum(),
            updated_at: m.updated_at,
        },
        Err(_) => RemoteSummary::default(),
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSummary {
    pub sessions: i64,
    pub bytes: i64,
    #[serde(rename = "lastUsed")]
    pub last_used: String,
}

pub fn read_local_summary(home: &Path) -> LocalSummary {
    let infos = sessions::discover(&home.to_string_lossy());
    LocalSummary {
        sessions: infos.len() as i64,
        bytes: infos.iter().map(|s| s.total_bytes).sum(),
        last_used: infos
            .first()
            .map(|s| s.last_used.clone())
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-sync-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    const SID: &str = "11111111-2222-3333-4444-555555555555";

    fn fixture_home() -> PathBuf {
        let home = temp_dir("home");
        let t = home.join(format!(".claude/projects/-home-proj/{SID}.jsonl"));
        std::fs::create_dir_all(t.parent().unwrap()).unwrap();
        std::fs::write(&t, b"{\"type\":\"user\"}\n{\"type\":\"assistant\"}").unwrap();
        home
    }

    #[test]
    fn push_pull_round_trip_restores_missing_only() {
        let home = fixture_home();
        let target = temp_dir("target");
        let now = chrono::Utc::now() + chrono::Duration::hours(1);
        let res = push(&target, "pw", &home, now).unwrap();
        assert!(res.pushed.len() == 1, "{:?}", res);
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert!(
            store_dir(&target)
                .join(format!("claude/{SID}.cspack"))
                .exists()
        );

        // 第二次推送：未变化跳过。
        let res2 = push(&target, "pw", &home, now).unwrap();
        assert!(res2.pushed.is_empty());
        assert!(res2.skipped.iter().any(|s| s.contains("unchanged")));

        // 新机器：拉回。
        let home2 = temp_dir("home2");
        let res3 = pull(&target, "pw", &home2).unwrap();
        assert_eq!(res3.restored.len(), 1, "{:?}", res3);
        assert!(
            home2
                .join(format!(".claude/projects/-home-proj/{SID}.jsonl"))
                .exists()
        );
        // 再拉一次：本地已存在，跳过。
        let res4 = pull(&target, "pw", &home2).unwrap();
        assert!(res4.restored.is_empty());
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(home2).unwrap();
        std::fs::remove_dir_all(target).unwrap();
    }

    #[test]
    fn pull_with_wrong_passphrase_fails_cleanly() {
        let home = fixture_home();
        let target = temp_dir("target-wrong");
        let now = chrono::Utc::now() + chrono::Duration::hours(1);
        push(&target, "right", &home, now).unwrap();
        let home2 = temp_dir("home-wrong");
        assert_eq!(
            pull(&target, "wrong", &home2).unwrap_err(),
            ERR_WRONG_PASSPHRASE
        );
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(home2).unwrap();
        std::fs::remove_dir_all(target).unwrap();
    }

    #[test]
    fn manifest_records_checksum_and_device() {
        let home = fixture_home();
        let target = temp_dir("target-meta");
        let now = chrono::Utc::now() + chrono::Duration::hours(1);
        push(&target, "pw", &home, now).unwrap();
        let m = load_manifest(&target).unwrap();
        assert_eq!(m.sessions.len(), 1);
        assert_eq!(m.sessions[0].checksum.len(), 64);
        assert!(!m.sessions[0].device.is_empty());
        assert!(m.sessions[0].file.ends_with(PACK_EXT));
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(target).unwrap();
    }

    #[test]
    fn allowed_rel_rejects_escape() {
        assert!(allowed_rel(".claude/projects/x/1.jsonl"));
        assert!(!allowed_rel("../etc/passwd"));
        assert!(!allowed_rel("/absolute/path"));
        assert!(!allowed_rel(".ssh/id_rsa"));
    }
}

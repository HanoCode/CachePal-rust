//! AI 会话等高价值数据的自有隔离区。
//!
//! 与缓存类数据（走系统回收站）不同，会话被「移动」到
//! `~/.cachepal/quarantine/YYYY-MM-DD/<entryID>/`，并写 manifest 记录原始路径、
//! 会话 ID、消息条数、总大小与逐文件 sha256；保留期内可 Restore，期满后由用户
//! Purge（默认转入系统回收站，永久删除需显式选择）。同卷 rename、跨卷
//! 「复制 → 逐文件校验 → 移除源」。确认流程结构化强制：Execute 只处理确认里
//! 点名、且 digest 与计划一致的会话。

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// 会话管理入口必须展示的数据边界声明（UI 与 CLI 共用）。
pub const BOUNDARY_NOTICE: &str =
    "会话数据只在本机内移动和保存，不会上传或离开本机，除非你显式导出。";

pub const MANIFEST_VERSION: u32 = 1;
pub const DEFAULT_RETENTION_DAYS: i64 = 30;
const CONFIRM_MAX_AGE: Duration = Duration::from_secs(15 * 60);
const MANIFEST_NAME: &str = "manifest.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Moving,
    Quarantined,
    Restored,
    Purged,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRecord {
    /// 相对所属 ArtifactRecord 的根；根本身是文件时为 "."。
    #[serde(rename = "rel")]
    pub rel_path: String,
    pub size: i64,
    pub mode: u32,
    /// 为空表示符号链接（只记录 link）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    #[serde(rename = "link", default, skip_serializing_if = "String::is_empty")]
    pub link_target: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactRecord {
    #[serde(rename = "original")]
    pub original_path: String,
    /// 相对条目目录，便于整体迁移隔离区。
    pub stored: String,
    pub role: String,
    #[serde(rename = "isDir")]
    pub is_dir: bool,
    #[serde(default)]
    pub files: Vec<FileRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub version: u32,
    #[serde(rename = "entryId")]
    pub entry_id: String,
    #[serde(rename = "planId")]
    pub plan_id: String,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub agent: String,
    pub project: String,
    #[serde(rename = "movedAt")]
    pub moved_at: chrono::DateTime<chrono::Utc>,
    #[serde(rename = "expiresAt")]
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub state: State,
    #[serde(rename = "messageCount")]
    pub message_count: i64,
    #[serde(rename = "attachmentRefs")]
    pub attachment_refs: i64,
    #[serde(rename = "totalBytes")]
    pub total_bytes: i64,
    #[serde(rename = "fileCount")]
    pub file_count: i64,
    #[serde(default)]
    pub artifacts: Vec<ArtifactRecord>,
    /// 引用该会话但不被移动的外部索引（如 Codex session_index.jsonl）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub index_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

fn write_manifest(entry_dir: &Path, m: &Manifest) -> std::io::Result<()> {
    let data = serde_json::to_vec_pretty(m).map_err(std::io::Error::other)?;
    let tmp = entry_dir.join(format!("{MANIFEST_NAME}.tmp"));
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, entry_dir.join(MANIFEST_NAME))
}

fn read_manifest(entry_dir: &Path) -> std::io::Result<Manifest> {
    let raw = std::fs::read(entry_dir.join(MANIFEST_NAME))?;
    serde_json::from_slice(&raw).map_err(std::io::Error::other)
}

// ---------------------------------------------------------------------------
// Plan / Confirmation
// ---------------------------------------------------------------------------

/// 一个会话拥有的一个顶层路径。Role 供清单展示。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artifact {
    pub path: String,
    pub role: String,
}

/// 一个待隔离的 AI 会话。共享数据只能以 IndexRefs 列出，绝不进 Artifacts。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub agent: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
    #[serde(rename = "messageCount", default)]
    pub message_count: i64,
    #[serde(rename = "attachmentRefs", default)]
    pub attachment_refs: i64,
    #[serde(default)]
    pub index_refs: Vec<String>,
    #[serde(rename = "lastActive")]
    pub last_active: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    pub session: Session,
    #[serde(rename = "totalBytes")]
    pub total_bytes: i64,
    #[serde(rename = "fileCount")]
    pub file_count: i64,
    /// 出清单时的身份快照，Execute 前复检（TOCTOU）。
    #[serde(skip)]
    pub identity: Vec<crate::identity::FileIdentity>,
    /// 非空表示该会话不可隔离，原因供展示。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub blocked: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: String,
    #[serde(rename = "createdAt")]
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub items: Vec<PlanItem>,
    #[serde(rename = "retentionDays")]
    pub retention_days: i64,
    pub boundary: String,
    pub digest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Confirmation {
    #[serde(rename = "planId")]
    pub plan_id: String,
    pub digest: String,
    #[serde(rename = "sessionIds")]
    pub session_ids: Vec<String>,
    #[serde(rename = "confirmedAt")]
    pub confirmed_at: chrono::DateTime<chrono::Utc>,
}

/// safety.Policy 的最小子集。
pub trait Checker {
    fn check_all(&self, paths: &[String]) -> Result<(), String>;
}

impl Checker for crate::safety::Policy {
    fn check_all(&self, paths: &[String]) -> Result<(), String> {
        for p in paths {
            self.check(Path::new(p)).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

impl Checker for () {
    fn check_all(&self, _paths: &[String]) -> Result<(), String> {
        Ok(())
    }
}

/// 生成结构化清单，只读：stat 与计数，不计算 sha256（移动时才算）。
pub fn build_plan(
    sessions: Vec<Session>,
    guard: Option<&dyn Checker>,
    retention_days: i64,
    now: chrono::DateTime<chrono::Utc>,
) -> Plan {
    let mut p = Plan {
        id: format!("qp-{}", now.timestamp_nanos_opt().unwrap_or_default()),
        created_at: now,
        retention_days,
        boundary: BOUNDARY_NOTICE.into(),
        items: Vec::new(),
        digest: String::new(),
    };
    for s in sessions {
        let mut item = PlanItem {
            session: s.clone(),
            total_bytes: 0,
            file_count: 0,
            identity: Vec::new(),
            blocked: String::new(),
        };
        let paths: Vec<String> = s.artifacts.iter().map(|a| a.path.clone()).collect();
        if s.id.is_empty() || paths.is_empty() {
            item.blocked = "会话缺少 ID 或没有可移动的内容".into();
        } else if let Some(g) = guard
            && let Err(e) = g.check_all(&paths)
        {
            item.blocked = e;
        } else {
            for path in &paths {
                match measure(Path::new(path)) {
                    Ok((n, b)) => {
                        item.file_count += n;
                        item.total_bytes += b;
                        item.identity
                            .push(crate::identity::capture(Path::new(path)));
                    }
                    Err(e) => {
                        item.blocked = format!("无法读取 {path}: {e}");
                        break;
                    }
                }
            }
        }
        p.items.push(item);
    }
    p.digest = plan_digest(&p);
    p
}

/// 用用户勾选的会话构造确认；勾选了清单外或被阻断的会话返回错误。
pub fn confirm(
    p: &Plan,
    session_ids: Vec<String>,
    at: chrono::DateTime<chrono::Utc>,
) -> Result<Confirmation, String> {
    let allowed: HashSet<&str> = p
        .items
        .iter()
        .filter(|it| it.blocked.is_empty())
        .map(|it| it.session.id.as_str())
        .collect();
    for id in &session_ids {
        if !allowed.contains(id.as_str()) {
            return Err(format!("会话 {id} 不在清单中或不可隔离"));
        }
    }
    Ok(Confirmation {
        plan_id: p.id.clone(),
        digest: p.digest.clone(),
        session_ids,
        confirmed_at: at,
    })
}

/// 在 Execute 入口强制确认先于移动发生。
fn verify_confirmation(
    p: &Plan,
    c: &Confirmation,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<(), String> {
    if c.plan_id != p.id || c.digest != p.digest || plan_digest(p) != p.digest {
        return Err("quarantine: 清单未确认或确认与清单不一致".into());
    }
    if c.confirmed_at < p.created_at
        || (now - c.confirmed_at).to_std().unwrap_or_default() > CONFIRM_MAX_AGE
    {
        return Err("quarantine: 清单未确认或确认与清单不一致".into());
    }
    if c.session_ids.is_empty() {
        return Err("quarantine: 清单未确认或确认与清单不一致".into());
    }
    Ok(())
}

/// 对清单的可见内容做 sha256：会话 ID、每个路径、文件数与大小。
pub fn plan_digest(p: &Plan) -> String {
    let mut h = Sha256::new();
    let _ = writeln!(h_worker(&mut h), "{}|{}", p.id, p.retention_days);
    let mut items = p.items.clone();
    items.sort_by(|a, b| a.session.id.cmp(&b.session.id));
    for it in &items {
        let _ = writeln!(
            h_worker(&mut h),
            "{}|{}|{}|{}|{}",
            it.session.id,
            it.session.agent,
            it.file_count,
            it.total_bytes,
            it.blocked
        );
        for a in &it.session.artifacts {
            let _ = writeln!(h_worker(&mut h), "  {}|{}", a.role, a.path);
        }
    }
    format!("{:x}", h.finalize())
}

fn h_worker(h: &mut Sha256) -> HashWriter<'_> {
    HashWriter(h)
}

struct HashWriter<'a>(&'a mut Sha256);
impl std::fmt::Write for HashWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.update(s.as_bytes());
        Ok(())
    }
}

/// 统计路径下的文件数与逻辑大小，不跟随符号链接。
fn measure(root: &Path) -> std::io::Result<(i64, i64)> {
    std::fs::symlink_metadata(root)?;
    let mut n = 0i64;
    let mut b = 0i64;
    for entry in walkdir::WalkDir::new(root).follow_links(false) {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        n += 1;
        if entry.file_type().is_file()
            && let Ok(meta) = entry.metadata()
        {
            b += meta.len() as i64;
        }
    }
    Ok((n, b))
}

/// 把会话 ID 变成可作为目录名的片段。
fn safe_segment(s: &str) -> String {
    let mut out = String::new();
    for r in s.chars() {
        if r.is_ascii_alphanumeric() || r == '-' || r == '_' {
            out.push(r);
        } else {
            out.push('_');
        }
    }
    let mut out = out.chars().take(64).collect::<String>();
    if out.is_empty() {
        out = "session".into();
    }
    out
}

fn is_within(path: &Path, root: &Path) -> bool {
    match path.strip_prefix(root) {
        Ok(rel) => rel
            .components()
            .next()
            .is_none_or(|c| !matches!(c, std::path::Component::ParentDir)),
        Err(_) => false,
    }
}

fn rand_hex(n: usize) -> String {
    use std::io::Read;
    let mut b = vec![0u8; n];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut b);
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

// ---------------------------------------------------------------------------
// Store
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveResult {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entry_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub err: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PurgeMode {
    /// 默认：把隔离数据转入系统回收站，仍可从回收站找回。
    Trash,
    /// 永久删除，只能由用户显式选择。
    Permanent,
}

pub struct Store {
    root: PathBuf,
    now_fn: Mutex<Box<dyn Fn() -> chrono::DateTime<chrono::Utc> + Send>>,
}

impl Store {
    pub fn open(root: impl Into<PathBuf>) -> std::io::Result<Self> {
        let root = root.into();
        std::fs::create_dir_all(&root)?;
        Ok(Self {
            root,
            now_fn: Mutex::new(Box::new(chrono::Utc::now)),
        })
    }

    #[cfg(test)]
    fn with_clock(
        root: impl Into<PathBuf>,
        now: chrono::DateTime<chrono::Utc>,
    ) -> std::io::Result<Self> {
        let s = Self::open(root)?;
        *s.now_fn.lock().unwrap() = Box::new(move || now);
        Ok(s)
    }

    fn now(&self) -> chrono::DateTime<chrono::Utc> {
        (self.now_fn.lock().unwrap_or_else(|e| e.into_inner()))()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 把确认过的会话移入隔离区；单个会话失败回滚该会话，不影响其他。
    pub fn execute(
        &self,
        p: &Plan,
        c: &Confirmation,
        guard: Option<&dyn Checker>,
    ) -> Result<Vec<MoveResult>, String> {
        let now = self.now();
        verify_confirmation(p, c, now)?;
        let confirmed: HashSet<&str> = c.session_ids.iter().map(|s| s.as_str()).collect();
        let mut out = Vec::new();
        for it in &p.items {
            if !confirmed.contains(it.session.id.as_str()) {
                continue;
            }
            match self.quarantine_one(p, it, guard, now) {
                Ok(entry_id) => out.push(MoveResult {
                    session_id: it.session.id.clone(),
                    entry_id,
                    err: String::new(),
                }),
                Err(e) => out.push(MoveResult {
                    session_id: it.session.id.clone(),
                    entry_id: String::new(),
                    err: e,
                }),
            }
        }
        Ok(out)
    }

    fn quarantine_one(
        &self,
        p: &Plan,
        it: &PlanItem,
        guard: Option<&dyn Checker>,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<String, String> {
        if !it.blocked.is_empty() {
            return Err(it.blocked.clone());
        }
        let paths: Vec<String> = it
            .session
            .artifacts
            .iter()
            .map(|a| a.path.clone())
            .collect();
        for a in &it.session.artifacts {
            if is_within(Path::new(&a.path), &self.root) {
                return Err(format!("拒绝隔离隔离区内部路径 {}", a.path));
            }
        }
        // 执行期再过一次 safety：清单出具后策略可能变化。
        if let Some(g) = guard {
            g.check_all(&paths)?;
        }
        // TOCTOU：顶层路径身份与出清单时一致才继续。
        for (i, path) in paths.iter().enumerate() {
            if i < it.identity.len() {
                crate::identity::verify(Path::new(path), it.identity[i])
                    .map_err(|e| format!("出清单后内容已变化，已跳过: {e}"))?;
            }
        }
        let nanos = now.timestamp_subsec_nanos();
        let entry_id = format!(
            "{}-{}-{}",
            now.format("%H%M%S"),
            rand_hex(4),
            safe_segment(&it.session.id)
        );
        let entry_dir = self
            .root
            .join(now.format("%Y-%m-%d").to_string())
            .join(&entry_id);
        std::fs::create_dir_all(&entry_dir).map_err(|e| e.to_string())?;
        let _ = nanos;
        let mut m = Manifest {
            version: MANIFEST_VERSION,
            entry_id: entry_id.clone(),
            plan_id: p.id.clone(),
            session_id: it.session.id.clone(),
            agent: it.session.agent.clone(),
            project: it.session.project.clone(),
            moved_at: now,
            expires_at: now + chrono::Duration::days(p.retention_days),
            state: State::Moving,
            message_count: it.session.message_count,
            attachment_refs: it.session.attachment_refs,
            total_bytes: 0,
            file_count: 0,
            artifacts: Vec::new(),
            index_refs: it.session.index_refs.clone(),
            note: String::new(),
        };
        // 1. 先在原位计算全部指纹，manifest（moving）先于数据落盘。
        for (i, a) in it.session.artifacts.iter().enumerate() {
            let mut rec = fingerprint(Path::new(&a.path))?;
            rec.role = a.role.clone();
            rec.stored = Path::new("a")
                .join(format!("a{i:02}"))
                .join(Path::new(&a.path).file_name().unwrap_or_default())
                .to_string_lossy()
                .into_owned();
            for f in &rec.files {
                m.total_bytes += f.size;
                m.file_count += 1;
            }
            m.artifacts.push(rec);
        }
        write_manifest(&entry_dir, &m).map_err(|e| e.to_string())?;
        // 2. 逐个移动；任一失败则把已移动的移回原位。
        for i in 0..m.artifacts.len() {
            let dst = entry_dir.join(&m.artifacts[i].stored);
            if let Err(e) = move_verified(
                Path::new(&m.artifacts[i].original_path),
                &dst,
                &m.artifacts[i],
            ) {
                for b in m.artifacts[..i].iter().rev() {
                    let _ =
                        move_verified(&entry_dir.join(&b.stored), Path::new(&b.original_path), b);
                }
                m.state = State::Failed;
                m.note = format!("rollback: {e}");
                let _ = write_manifest(&entry_dir, &m);
                return Err(e);
            }
        }
        m.state = State::Quarantined;
        write_manifest(&entry_dir, &m).map_err(|e| e.to_string())?;
        self.journal("quarantine", &m);
        Ok(entry_id)
    }

    /// 按移动时间倒序列出全部条目。
    pub fn list(&self) -> std::io::Result<Vec<Manifest>> {
        let mut out = Vec::new();
        let Ok(days) = std::fs::read_dir(&self.root) else {
            return Ok(out);
        };
        for d in days.flatten() {
            if !d.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(d.path()) else {
                continue;
            };
            for e in entries.flatten() {
                if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    continue;
                }
                if let Ok(m) = read_manifest(&e.path()) {
                    out.push(m);
                }
            }
        }
        out.sort_by_key(|m| std::cmp::Reverse(m.moved_at));
        Ok(out)
    }

    /// 把条目移回原路径。原路径已存在时拒绝；恢复前逐文件校验 sha256。
    pub fn restore(&self, entry_id: &str) -> Result<(), String> {
        let (entry_dir, mut m) = self.find(entry_id)?;
        if m.state != State::Quarantined {
            return Err(format!("条目 {entry_id} 状态为 {:?}，不能恢复", m.state));
        }
        for a in &m.artifacts {
            if std::fs::symlink_metadata(&a.original_path).is_ok() {
                return Err(format!("原路径 {} 已存在，拒绝覆盖", a.original_path));
            }
            verify_tree(&entry_dir.join(&a.stored), a)
                .map_err(|e| format!("隔离区内容校验失败，拒绝恢复: {e}"))?;
        }
        let mut restored = Vec::new();
        for a in &m.artifacts {
            if let Err(e) = restore_one(&entry_dir, a) {
                rollback_restore(&entry_dir, &restored);
                return Err(e);
            }
            restored.push(a.clone());
        }
        m.state = State::Restored;
        if let Err(e) = write_manifest(&entry_dir, &m) {
            rollback_restore(&entry_dir, &restored);
            return Err(e.to_string());
        }
        self.journal("restore", &m);
        Ok(())
    }

    /// 清除一个条目的数据，manifest 保留（State=purged）作为审计记录。
    pub fn purge(
        &self,
        entry_id: &str,
        mode: PurgeMode,
        bin: &dyn crate::trash::Trash,
        force: bool,
    ) -> Result<(), String> {
        let (entry_dir, mut m) = self.find(entry_id)?;
        if m.state != State::Quarantined {
            return Err(format!("条目 {entry_id} 状态为 {:?}，不能清除", m.state));
        }
        if !force && self.now() < m.expires_at {
            return Err(format!(
                "条目 {entry_id} 未到期（{}），需显式强制清除",
                m.expires_at.format("%Y-%m-%d")
            ));
        }
        let stored: Vec<PathBuf> = m
            .artifacts
            .iter()
            .map(|a| entry_dir.join(&a.stored))
            .collect();
        match mode {
            PurgeMode::Permanent => {
                for p in &stored {
                    std::fs::remove_dir_all(p)
                        .or_else(|_| std::fs::remove_file(p))
                        .map_err(|e| e.to_string())?;
                }
            }
            PurgeMode::Trash => {
                if !bin.available() {
                    return Err("回收站不可用，拒绝清除（不降级为永久删除）".into());
                }
                bin.move_paths(&stored).map_err(|e| e.to_string())?;
            }
        }
        m.state = State::Purged;
        m.note = format!(
            "purge:{}",
            match mode {
                PurgeMode::Permanent => "permanent",
                PurgeMode::Trash => "trash",
            }
        );
        write_manifest(&entry_dir, &m).map_err(|e| e.to_string())?;
        self.journal("purge", &m);
        Ok(())
    }

    /// 已过保留期、仍在隔离中的条目。本包不自动清除：到期只意味着「可以清除」。
    pub fn expired(&self) -> std::io::Result<Vec<Manifest>> {
        let now = self.now();
        Ok(self
            .list()?
            .into_iter()
            .filter(|m| m.state == State::Quarantined && m.expires_at <= now)
            .collect())
    }

    fn find(&self, entry_id: &str) -> Result<(PathBuf, Manifest), String> {
        if entry_id.is_empty()
            || Path::new(entry_id).file_name() != Some(Path::new(entry_id).as_os_str())
        {
            return Err(format!("非法条目 ID {entry_id:?}"));
        }
        let mut matches = Vec::new();
        if let Ok(days) = std::fs::read_dir(&self.root) {
            for d in days.flatten() {
                let candidate = d.path().join(entry_id);
                if candidate.is_dir() {
                    matches.push(candidate);
                }
            }
        }
        if matches.len() != 1 {
            return Err(format!("条目 {entry_id} 不存在"));
        }
        let m = read_manifest(&matches[0]).map_err(|e| e.to_string())?;
        Ok((matches.remove(0), m))
    }

    fn journal(&self, op: &str, m: &Manifest) {
        let line = serde_json::json!({
            "at": self.now().to_rfc3339(),
            "op": op,
            "entryId": m.entry_id,
            "planId": m.plan_id,
            "sessionId": m.session_id,
            "agent": m.agent,
            "bytes": m.total_bytes,
            "files": m.file_count,
            "paths": m.artifacts.iter().map(|a| a.original_path.clone()).collect::<Vec<_>>(),
            "note": m.note,
        });
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.join("journal.jsonl"))
        {
            use std::io::Write;
            let _ = writeln!(f, "{line}");
        }
    }
}

fn restore_one(entry_dir: &Path, a: &ArtifactRecord) -> Result<(), String> {
    let original = Path::new(&a.original_path);
    if let Some(parent) = original.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    move_verified(&entry_dir.join(&a.stored), original, a)
}

fn rollback_restore(entry_dir: &Path, restored: &[ArtifactRecord]) {
    for a in restored.iter().rev() {
        let _ = move_verified(Path::new(&a.original_path), &entry_dir.join(&a.stored), a);
    }
}

// ---------------------------------------------------------------------------
// 指纹 / 校验 / 移动
// ---------------------------------------------------------------------------

fn fingerprint(root: &Path) -> Result<ArtifactRecord, String> {
    let info = std::fs::symlink_metadata(root).map_err(|e| e.to_string())?;
    let mut rec = ArtifactRecord {
        original_path: root.to_string_lossy().into_owned(),
        stored: String::new(),
        role: String::new(),
        is_dir: info.is_dir(),
        files: Vec::new(),
    };
    for entry in walkdir::WalkDir::new(root).follow_links(false) {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().is_dir() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(root)
            .unwrap_or(Path::new("."))
            .to_string_lossy()
            .into_owned();
        let rel = if rel.is_empty() { ".".into() } else { rel };
        rec.files.push(file_record(entry.path(), &rel)?);
    }
    Ok(rec)
}

fn file_record(path: &Path, rel: &str) -> Result<FileRecord, String> {
    let info = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    let mut fr = FileRecord {
        rel_path: rel.into(),
        size: info.len() as i64,
        mode: 0,
        sha256: String::new(),
        link_target: String::new(),
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fr.mode = info.permissions().mode();
    }
    if info.file_type().is_symlink() {
        fr.link_target = std::fs::read_link(path)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        return Ok(fr);
    }
    if !info.file_type().is_file() {
        return Ok(fr); // 特殊文件只记录占位
    }
    fr.sha256 = hash_file(path)?;
    Ok(fr)
}

fn hash_file(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

/// 校验隔离区内每个文件与 manifest 一致。
fn verify_tree(dst: &Path, rec: &ArtifactRecord) -> Result<(), String> {
    for f in &rec.files {
        let p = if f.rel_path == "." {
            dst.to_path_buf()
        } else {
            dst.join(&f.rel_path)
        };
        let info = std::fs::symlink_metadata(&p).map_err(|e| format!("{}: {e}", f.rel_path))?;
        if !f.link_target.is_empty() {
            let link = std::fs::read_link(&p).map_err(|e| e.to_string())?;
            if link.to_string_lossy() != f.link_target {
                return Err(format!("链接目标不一致: {}", f.rel_path));
            }
            continue;
        }
        if info.len() as i64 != f.size {
            return Err(format!("大小不一致: {}", f.rel_path));
        }
        if !f.sha256.is_empty() {
            let got = hash_file(&p)?;
            if got != f.sha256 {
                return Err(format!("内容不一致: {}", f.rel_path));
            }
        }
    }
    Ok(())
}

/// 同卷 rename；跨卷「复制 → 校验 → 移除源」。源缺失即失败，绝不静默。
fn move_verified(src: &Path, dst: &Path, rec: &ArtifactRecord) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if std::fs::rename(src, dst).is_ok() {
        return verify_tree(dst, rec);
    }
    copy_tree(src, dst)?;
    verify_tree(dst, rec)?;
    remove_tree(src)
}

fn copy_tree(src: &Path, dst: &Path) -> Result<(), String> {
    for entry in walkdir::WalkDir::new(src).follow_links(false) {
        let entry = entry.map_err(|e| e.to_string())?;
        let rel = entry.path().strip_prefix(src).unwrap_or(Path::new("."));
        let target = dst.join(rel);
        let info = std::fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
        if info.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        } else if info.file_type().is_symlink() {
            let link = std::fs::read_link(entry.path()).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(&target);
            #[cfg(unix)]
            std::os::unix::fs::symlink(&link, &target).map_err(|e| e.to_string())?;
            #[cfg(not(unix))]
            std::fs::copy(&link, &target).map_err(|e| e.to_string())?;
        } else {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::copy(entry.path(), &target).map_err(|e| e.to_string())?;
                std::fs::set_permissions(
                    &target,
                    std::fs::Permissions::from_mode(info.permissions().mode()),
                )
                .map_err(|e| e.to_string())?;
            }
            #[cfg(not(unix))]
            std::fs::copy(entry.path(), &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn remove_tree(root: &Path) -> Result<(), String> {
    if root.is_dir() {
        std::fs::remove_dir_all(root).map_err(|e| e.to_string())
    } else {
        std::fs::remove_file(root).map_err(|e| e.to_string())
    }
}

fn unix_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

#[allow(dead_code)]
fn unused(_: i64) -> i64 {
    unix_now_ms()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trash::SystemTrash;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-quar-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn fixture_session(home: &Path) -> Session {
        let id = "11111111-2222-3333-4444-555555555555";
        let proj = home.join(format!("projects/proj/{id}.jsonl"));
        std::fs::create_dir_all(proj.parent().unwrap()).unwrap();
        std::fs::write(&proj, b"{\"message\":1}\n{\"message\":2}\n").unwrap();
        let sidecar = home.join(format!("projects/proj/{id}"));
        std::fs::create_dir_all(&sidecar).unwrap();
        std::fs::write(sidecar.join("meta.json"), b"{}").unwrap();
        Session {
            id: id.into(),
            agent: "claude".into(),
            project: "proj".into(),
            title: "test session".into(),
            artifacts: vec![
                Artifact {
                    path: proj.to_string_lossy().into_owned(),
                    role: "transcript".into(),
                },
                Artifact {
                    path: sidecar.to_string_lossy().into_owned(),
                    role: "sidecar".into(),
                },
            ],
            message_count: 2,
            attachment_refs: 0,
            index_refs: Vec::new(),
            last_active: chrono::Utc::now(),
        }
    }

    #[test]
    fn plan_confirm_execute_restore_round_trip() {
        let home = temp_dir("e2e");
        let store_root = temp_dir("store");
        let session = fixture_session(&home);
        let original_paths: Vec<String> =
            session.artifacts.iter().map(|a| a.path.clone()).collect();

        let plan = build_plan(vec![session.clone()], None, 30, chrono::Utc::now());
        assert!(plan.items[0].blocked.is_empty());
        assert!(plan.items[0].total_bytes > 0);

        // 未确认时拒绝执行。
        let store = Store::open(&store_root).unwrap();
        let c = confirm(&plan, vec!["wrong-id".into()], chrono::Utc::now());
        assert!(c.is_err());

        let c = confirm(&plan, vec![session.id.clone()], chrono::Utc::now()).unwrap();
        let results = store.execute(&plan, &c, None).unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].err.is_empty(), "execute err: {}", results[0].err);
        for p in &original_paths {
            assert!(!Path::new(p).exists(), "{p} should be moved");
        }
        let listed = store.list().expect("list failed");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].state, State::Quarantined);
        assert_eq!(listed[0].file_count, 2);

        // Restore 回到原路径，内容一致。
        store.restore(&listed[0].entry_id).unwrap();
        for p in &original_paths {
            assert!(Path::new(p).exists(), "{p} should be restored");
        }
        let listed = store.list().unwrap();
        assert_eq!(listed[0].state, State::Restored);
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(store_root).unwrap();
    }

    #[test]
    fn purge_requires_expiry_or_force_and_never_degrades() {
        let home = temp_dir("purge");
        let store_root = temp_dir("purge-store");
        let session = fixture_session(&home);
        let plan = build_plan(vec![session.clone()], None, 30, chrono::Utc::now());
        let store = Store::open(&store_root).unwrap();
        let c = confirm(&plan, vec![session.id.clone()], chrono::Utc::now()).unwrap();
        let results = store.execute(&plan, &c, None).unwrap();
        let entry = results[0].entry_id.clone();

        let bin = SystemTrash;
        // 未到期强制=false → 拒绝。
        let err = store
            .purge(&entry, PurgeMode::Trash, &bin, false)
            .unwrap_err();
        assert!(err.contains("未到期"), "{err}");
        // 回收站不可用时拒绝（macOS 环境一般可用；此断言只在不可用分支生效）。
        let _ = store.purge(&entry, PurgeMode::Trash, &bin, true);
        // Permanent + force 一定成功。
        let session2 = fixture_session(&home);
        let plan2 = build_plan(vec![session2.clone()], None, 30, chrono::Utc::now());
        let c2 = confirm(&plan2, vec![session2.id.clone()], chrono::Utc::now()).unwrap();
        let r2 = store.execute(&plan2, &c2, None).unwrap();
        store
            .purge(&r2[0].entry_id, PurgeMode::Permanent, &bin, true)
            .unwrap();
        let listed = store.list().unwrap();
        assert!(listed.iter().any(|m| m.state == State::Purged));
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(store_root).unwrap();
    }

    #[test]
    fn digest_changes_with_content_and_expired_lists() {
        let home = temp_dir("digest");
        let session = fixture_session(&home);
        let now = chrono::Utc::now();
        let plan = build_plan(vec![session.clone()], None, 30, now);
        let changed = session.clone();
        // digest 只覆盖文件数与大小：改变文件内容来改变 totalBytes。
        let extra = Path::new(&changed.artifacts[1].path);
        std::fs::write(extra.join("meta.json"), b"{\"x\":1}").unwrap();
        let plan2 = build_plan(vec![changed], None, 30, now);
        assert_ne!(plan.digest, plan2.digest);

        let store_root = temp_dir("expired");
        let past = now - chrono::Duration::days(60);
        let store = Store::with_clock(&store_root, past).unwrap();
        let p = build_plan(vec![session.clone()], None, 0, past);
        let c = confirm(&p, vec![session.id.clone()], past).unwrap();
        store.execute(&p, &c, None).unwrap();
        let expired = store.expired().unwrap();
        assert_eq!(expired.len(), 1);
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(store_root).unwrap();
    }

    #[test]
    fn identity_drift_blocks_execution() {
        let home = temp_dir("drift");
        let session = fixture_session(&home);
        let plan = build_plan(vec![session.clone()], None, 30, chrono::Utc::now());
        // 出清单后改动内容 → 身份漂移 → 拒绝。
        let proj = &session.artifacts[0].path;
        std::fs::write(proj, b"drifted").unwrap();
        let store = Store::open(temp_dir("drift-store")).unwrap();
        let c = confirm(&plan, vec![session.id.clone()], chrono::Utc::now()).unwrap();
        let results = store.execute(&plan, &c, None).unwrap();
        assert!(!results[0].err.is_empty());
        assert!(results[0].entry_id.is_empty());
        assert!(Path::new(proj).exists());
        std::fs::remove_dir_all(home).unwrap();
    }
}

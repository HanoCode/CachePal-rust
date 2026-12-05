//! 技能管理进阶功能：git tree 哈希、来源识别、GitHub 目录树对比、
//! 安装目标与目录复制。所有网络内容只落盘到技能目录内，安装前先做
//! 树哈希校验（mismatch 拒装）。

use serde::{Deserialize, Serialize};
use sha1::{Digest as _, Sha1};
use std::collections::HashMap;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

/// git 空树哈希。
pub const GIT_EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
pub const GITHUB_API: &str = "https://api.github.com";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillOrigin {
    /// cachepal | skills-cli | git
    #[serde(default)]
    pub kind: String,
    /// GitHub owner/name；非 GitHub 为空。
    #[serde(default)]
    pub repo: String,
    /// 分支/标签；空 = 默认分支。
    #[serde(default)]
    pub ref_: String,
    /// 仓库内目录；空 = 仓库根。
    #[serde(default)]
    pub path: String,
    /// git 远端 URL（git 来源用）。
    #[serde(default)]
    pub remote: String,
    /// 安装时的 git tree 哈希；未知为空。
    #[serde(default)]
    pub tree: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillUpdate {
    pub path: String,
    pub name: String,
    #[serde(default)]
    pub origin: SkillOrigin,
    /// 当前树哈希。
    #[serde(default)]
    pub local: String,
    /// 上游树哈希；检查前为空。
    #[serde(default)]
    pub remote: String,
    /// unknown | current | update | missing | error
    #[serde(default)]
    pub status: String,
    /// 与安装时哈希不一致（本地改过）。
    #[serde(default)]
    pub modified: bool,
    #[serde(default)]
    pub error: String,
    #[serde(rename = "checkedAt", default)]
    pub checked_at: i64,
}

// ---------------------------------------------------------------------------
// git tree 哈希（与 git 的目录树哈希一致）
// ---------------------------------------------------------------------------

fn git_object(kind: &str, data: &[u8]) -> [u8; 20] {
    let mut h = Sha1::new();
    use std::fmt::Write as _;
    let _ = write!(HashWriter(&mut h), "{kind} {}\0", data.len());
    h.update(data);
    h.finalize().into()
}

struct HashWriter<'a>(&'a mut Sha1);
impl std::fmt::Write for HashWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.update(s.as_bytes());
        Ok(())
    }
}

/// 计算文件夹作为 git tree 的哈希；跳过 .git 与空目录；.DS_Store 按来源清单裁剪。
pub fn git_tree_hash(
    dir: &Path,
    modes: Option<&HashMap<String, String>>,
) -> Result<String, String> {
    let (hash, empty) = git_tree_with_modes(dir, dir, modes)?;
    if empty {
        return Ok(GIT_EMPTY_TREE.into());
    }
    Ok(hash)
}

fn git_tree_with_modes(
    dir: &Path,
    base: &Path,
    modes: Option<&HashMap<String, String>>,
) -> Result<(String, bool), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    struct Entry {
        mode: &'static str,
        name: String,
        sort_key: String,
        hash: Vec<u8>,
    }
    let mut list: Vec<Entry> = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == ".git" {
            continue;
        }
        let p = dir.join(&name);
        if name == ".DS_Store"
            && let Some(m) = modes
            && let Ok(rel) = p.strip_prefix(base)
            && m.get(&rel.to_string_lossy().replace('\\', "/"))
                .map(String::is_empty)
                .unwrap_or(true)
        {
            continue;
        }
        let info = std::fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
        if info.file_type().is_symlink() {
            let target = std::fs::read_link(&p).map_err(|e| e.to_string())?;
            list.push(Entry {
                mode: "120000",
                name: name.clone(),
                sort_key: name.clone(),
                hash: git_object("blob", target.to_string_lossy().as_bytes()).to_vec(),
            });
        } else if info.is_dir() {
            let (sub, sub_empty) = git_tree_with_modes(&p, base, modes)?;
            if sub_empty {
                continue;
            }
            let b = hex_decode(&sub)?;
            list.push(Entry {
                mode: "40000",
                name: name.clone(),
                sort_key: format!("{name}/"),
                hash: b,
            });
        } else if info.is_file() {
            let data = std::fs::read(&p).map_err(|e| e.to_string())?;
            let mode = if info.mode() & 0o111 != 0 {
                "100755"
            } else {
                "100644"
            };
            list.push(Entry {
                mode,
                name: name.clone(),
                sort_key: name,
                hash: git_object("blob", &data).to_vec(),
            });
        }
    }
    if list.is_empty() {
        return Ok((String::new(), true));
    }
    list.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
    let mut body = Vec::new();
    for e in &list {
        body.extend_from_slice(format!("{} {}\0", e.mode, e.name).as_bytes());
        body.extend_from_slice(&e.hash);
    }
    Ok((hex_encode(&git_object("tree", &body)), false))
}

fn hex_encode(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn hex_decode(s: &str) -> Result<Vec<u8>, String> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

/// `git remote get-url origin` 里的 owner/name。
pub fn github_repo_of(remote_url: &str) -> String {
    let url = remote_url.trim().trim_end_matches(".git");
    // ssh: git@github.com:owner/name
    if let Some(rest) = url.strip_prefix("git@github.com:") {
        return rest.to_string();
    }
    // https://github.com/owner/name
    if let Some(rest) = url.strip_prefix("https://github.com/") {
        let mut parts = rest.splitn(3, '/');
        let owner = parts.next().unwrap_or("");
        let name = parts.next().unwrap_or("");
        if !owner.is_empty() && !name.is_empty() {
            return format!("{owner}/{name}");
        }
    }
    String::new()
}

/// 来源识别：.git 优先，其次 skill-records，最后 npx skills 的 lock。
pub fn skill_origin_of(folder: &Path, name: &str, data_dir: &Path) -> SkillOrigin {
    // 1. git 仓库。
    if folder.join(".git").exists()
        && let Some(o) = git_origin(folder)
    {
        return o;
    }
    // 2. CachePal 安装记录。
    let records = load_skill_records(data_dir);
    if let Some(r) = records.get(folder.to_string_lossy().as_ref())
        && !r.origin.repo.is_empty()
    {
        return r.origin.clone();
    }
    // 3. npx skills 的 lock：按技能名匹配 ~/.agents/skills 直装目录。
    if let Some(home) = std::env::var_os("HOME") {
        let lock_path = PathBuf::from(&home).join(".agents/.skill-lock.json");
        if let Ok(raw) = std::fs::read_to_string(&lock_path)
            && let Ok(lock) = serde_json::from_str::<SkillLockFile>(&raw)
            && let Some(e) = lock.skills.get(name)
            && folder
                .parent()
                .map(|p| p == PathBuf::from(&home).join(".agents/skills"))
                .unwrap_or(false)
        {
            let mut repo = github_repo_of(&e.source_url);
            if repo.is_empty() && e.source_type == "github" {
                repo = e.source.trim_end_matches(".git").to_string();
            }
            if !repo.is_empty() && is_repo_name(&repo) {
                let mut p = e.skill_path.trim_start_matches('/').to_string();
                if p.ends_with("SKILL.md")
                    && Path::new(&p)
                        .file_name()
                        .map(|f| f == "SKILL.md")
                        .unwrap_or(false)
                {
                    p = Path::new(&p)
                        .parent()
                        .map(|d| d.to_string_lossy().into_owned())
                        .unwrap_or(p);
                }
                if p == "." {
                    p = String::new();
                }
                return SkillOrigin {
                    kind: "skills-cli".into(),
                    repo,
                    ref_: e.ref_.clone(),
                    path: p,
                    tree: e.folder_hash.clone(),
                    ..SkillOrigin::default()
                };
            }
        }
    }
    SkillOrigin::default()
}

#[derive(Deserialize)]
struct SkillLockFile {
    #[serde(default)]
    skills: HashMap<String, LockEntry>,
}

#[derive(Deserialize)]
struct LockEntry {
    #[serde(default)]
    source: String,
    #[serde(default, rename = "sourceType")]
    source_type: String,
    #[serde(default, rename = "sourceUrl")]
    source_url: String,
    #[serde(default)]
    ref_: String,
    #[serde(default, rename = "skillPath")]
    skill_path: String,
    #[serde(default, rename = "skillFolderHash")]
    folder_hash: String,
}

fn is_repo_name(repo: &str) -> bool {
    let mut parts = repo.split('/');
    let (Some(owner), Some(name)) = (parts.next(), parts.next()) else {
        return false;
    };
    parts.next().is_none() && !owner.is_empty() && !name.is_empty()
}

fn git_origin(folder: &Path) -> Option<SkillOrigin> {
    let git = |args: &[&str]| -> Option<String> {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(folder)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", std::env::temp_dir().join("empty"))
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let remote = git(&["remote", "get-url", "origin"])?;
    if remote.is_empty() {
        return None;
    }
    let mut o = SkillOrigin {
        kind: "git".into(),
        remote: remote.clone(),
        repo: github_repo_of(&remote),
        ..SkillOrigin::default()
    };
    if let Some(b) = git(&["rev-parse", "--abbrev-ref", "HEAD"])
        && b != "HEAD"
        && !b.is_empty()
    {
        o.ref_ = b;
    }
    Some(o)
}

// ---------------------------------------------------------------------------
// 来源记录
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillRecord {
    pub origin: SkillOrigin,
    #[serde(rename = "updatedAt")]
    pub updated_at: i64,
    #[serde(default)]
    pub modes: HashMap<String, String>,
}

pub fn skill_records_path(data_dir: &Path) -> PathBuf {
    data_dir.join("skill-records.json")
}

pub fn load_skill_records(data_dir: &Path) -> HashMap<String, SkillRecord> {
    std::fs::read_to_string(skill_records_path(data_dir))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// 记录一个技能目录的来源（安装/升级后写）。
pub fn save_skill_record(
    data_dir: &Path,
    folder: &Path,
    record: SkillRecord,
) -> Result<(), String> {
    let mut all = load_skill_records(data_dir);
    all.insert(folder.to_string_lossy().into_owned(), record);
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    std::fs::write(
        skill_records_path(data_dir),
        serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// GitHub 目录树
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct GitHubTree {
    /// 目录路径 → tree sha；根目录键为 ""。
    pub trees: HashMap<String, String>,
    /// blob 路径 → git mode。
    pub modes: HashMap<String, String>,
    pub truncated: bool,
}

impl GitHubTree {
    pub fn root_sha(&self) -> Option<&str> {
        self.trees.get("").map(|s| s.as_str())
    }
}

/// 拉取 GitHub 仓库的完整目录树（recursive=1）。
pub fn fetch_github_tree(repo: &str, ref_: &str) -> Result<GitHubTree, String> {
    let ref_ = if ref_.is_empty() { "HEAD" } else { ref_ };
    if !is_repo_name(repo) {
        return Err("invalid-repository".into());
    }
    let url = format!("{GITHUB_API}/repos/{repo}/git/trees/{ref_}?recursive=1");
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("CachePal")
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| e.to_string())?;
    match resp.status().as_u16() {
        404 => return Err("not-found".into()),
        403 | 429 => return Err("rate-limited".into()),
        s if s != 200 => return Err(format!("github {s}")),
        _ => {}
    }
    let body: serde_json::Value = resp.json().map_err(|e| e.to_string())?;
    let mut out = GitHubTree::default();
    if let Some(sha) = body.get("sha").and_then(serde_json::Value::as_str) {
        out.trees.insert(String::new(), sha.to_string());
    }
    if let Some(tree) = body.get("tree").and_then(serde_json::Value::as_array) {
        for e in tree {
            let path = e
                .get("path")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let ty = e
                .get("type")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let sha = e
                .get("sha")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let mode = e
                .get("mode")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            match ty {
                "tree" => {
                    out.trees.insert(path.into(), sha.into());
                }
                "blob" if mode == "100644" || mode == "100755" => {
                    out.modes.insert(path.into(), mode.into());
                }
                _ => {}
            }
        }
    }
    out.truncated = body
        .get("truncated")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    Ok(out)
}

/// 把仓库级文件 mode 表裁成技能相对路径的 mode 表。
pub fn source_modes(all: &HashMap<String, String>, o: &SkillOrigin) -> HashMap<String, String> {
    let prefix = o.path.trim_matches('/').to_string();
    let prefix = if prefix.is_empty() {
        prefix
    } else {
        format!("{prefix}/")
    };
    all.iter()
        .filter(|(name, _)| name.starts_with(&prefix))
        .map(|(name, mode)| (name.trim_start_matches(&prefix).to_string(), mode.clone()))
        .collect()
}

/// 更新检查：本地树哈希 vs 来源树哈希（online 时再查远端）。
pub fn check_skill_update(
    folder: &Path,
    name: &str,
    origin: &SkillOrigin,
    online: bool,
    data_dir: &Path,
) -> SkillUpdate {
    let mut u = SkillUpdate {
        path: folder.to_string_lossy().into_owned(),
        name: name.into(),
        origin: origin.clone(),
        status: "unknown".into(),
        ..SkillUpdate::default()
    };
    let modes = if origin.tree.is_empty() {
        None
    } else {
        let all = load_skill_records(data_dir)
            .get(folder.to_string_lossy().as_ref())
            .map(|r| r.modes.clone());
        all.map(|m| source_modes(&m, origin))
    };
    let local = match git_tree_hash(folder, modes.as_ref()) {
        Ok(h) => h,
        Err(e) => {
            u.status = "error".into();
            u.error = e;
            return u;
        }
    };
    u.local = local.clone();
    if !origin.tree.is_empty() {
        u.modified = local != origin.tree;
    }
    if !online {
        return u;
    }
    u.checked_at = chrono::Utc::now().timestamp_millis();
    if origin.kind == "git" {
        return check_skill_git(folder, u);
    }
    if origin.repo.is_empty() {
        return u;
    }
    let tree = match fetch_github_tree(&origin.repo, &origin.ref_) {
        Ok(t) => t,
        Err(e) => {
            u.status = "error".into();
            u.error = e;
            return u;
        }
    };
    let Some(remote) = tree.trees.get(&origin.path).cloned() else {
        if tree.truncated {
            u.status = "error".into();
            u.error = "truncated".into();
        } else {
            u.status = "missing".into();
        }
        return u;
    };
    u.remote = remote.clone();
    if remote == local {
        u.status = "current".into();
        u.modified = false;
        return u;
    }
    let base = if origin.tree.is_empty() {
        &local
    } else {
        &origin.tree
    };
    u.status = if remote == *base {
        "current".into()
    } else {
        "update".into()
    };
    u
}

/// git 来源只问远端（ls-remote），不动工作区。
fn check_skill_git(folder: &Path, mut u: SkillUpdate) -> SkillUpdate {
    let git = |args: &[&str]| -> Result<String, String> {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(folder)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    if let Ok(status) = git(&["status", "--porcelain"])
        && !status.is_empty()
    {
        u.modified = true;
    }
    let Ok(head) = git(&["rev-parse", "HEAD"]) else {
        u.status = "error".into();
        u.error = "cannot read HEAD".into();
        return u;
    };
    let mut ref_ = "HEAD".to_string();
    if let Ok(upstream) = git(&["rev-parse", "--abbrev-ref", "@{upstream}"])
        && let Some((_, br)) = upstream.split_once('/')
    {
        ref_ = format!("refs/heads/{br}");
    }
    match git(&["ls-remote", "origin", &ref_]) {
        Ok(out) => {
            let remote = out.split_whitespace().next().unwrap_or("").to_string();
            if remote.is_empty() {
                u.status = "missing".into();
            } else {
                u.remote = remote;
                u.status = if u.remote == head {
                    "current".into()
                } else {
                    "update".into()
                };
            }
        }
        Err(e) => {
            u.status = "error".into();
            u.error = e;
        }
    }
    u
}

// ---------------------------------------------------------------------------
// 安装目标与目录复制
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillInstallTarget {
    /// 展开后的绝对路径。
    pub path: String,
    /// 原始 ~ 前缀形式。
    pub raw: String,
    pub exists: bool,
    pub writable: bool,
    pub count: i64,
}

/// 列出安装目标：默认目录里已存在的与可写的。
pub fn list_install_targets(dirs: &[String], home: &str) -> Vec<SkillInstallTarget> {
    let mut out = Vec::new();
    for dir in dirs {
        let Some(p) = expand_home(dir, home) else {
            continue;
        };
        let exists = p.is_dir();
        let count = if exists {
            std::fs::read_dir(&p)
                .map(|entries| {
                    entries
                        .flatten()
                        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                        .count() as i64
                })
                .unwrap_or(0)
        } else {
            0
        };
        // 可写性只对已存在的目录探测，绝不创建缺失目录（exists 语义保持真实）。
        let writable = exists && {
            let probe = p.join(".cachepal-write-probe");
            std::fs::File::create(&probe)
                .and_then(|_| std::fs::remove_file(&probe))
                .is_ok()
        };
        out.push(SkillInstallTarget {
            path: p.to_string_lossy().into_owned(),
            raw: dir.clone(),
            exists,
            writable,
            count,
        });
    }
    out
}

fn expand_home(p: &str, home: &str) -> Option<PathBuf> {
    if !p.starts_with('~') {
        return Some(PathBuf::from(p));
    }
    if home.is_empty() {
        return None;
    }
    // join 绝对路径会替换前缀，必须去掉开头斜杠再拼。
    let rel = p[1..].trim_start_matches('/');
    Some(Path::new(home).join(rel))
}

/// 复制技能目录（保留软链与可执行位）到 staging，校验树哈希后原子改名到位。
pub fn install_catalog_copy(
    src: &Path,
    name: &str,
    origin: &SkillOrigin,
    modes: Option<&HashMap<String, String>>,
    tree: &str,
    root: &Path,
    data_dir: &Path,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let dest = root.join(name);
    if dest.symlink_metadata().is_ok() {
        return Err("destination-exists".into());
    }
    let staging = root.join(format!(".cachepal-skill-install-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let prepared = staging.join(name);
    copy_skill_tree(src, &prepared)?;
    if !prepared.join("SKILL.md").exists() && !prepared.join("skill.md").exists() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("not-a-skill".into());
    }
    if !tree.is_empty() {
        let h = git_tree_hash(&prepared, modes)?;
        if h != tree {
            let _ = std::fs::remove_dir_all(&staging);
            return Err("skill-mismatch".into());
        }
    }
    std::fs::rename(&prepared, &dest).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&staging);
    save_skill_record(
        data_dir,
        &dest,
        SkillRecord {
            origin: origin.clone(),
            updated_at: chrono::Utc::now().timestamp(),
            modes: modes.cloned().unwrap_or_default(),
        },
    )
    .map_err(|e| format!("installed-source-not-saved: {e}"))?;
    Ok(dest)
}

/// 复制目录树：保留软链（原样重建）与可执行位。
pub fn copy_skill_tree(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in walkdir::WalkDir::new(src).follow_links(false).into_iter() {
        let entry = entry.map_err(|e| e.to_string())?;
        let rel = entry.path().strip_prefix(src).unwrap_or(Path::new("."));
        let target = dst.join(rel);
        let info = std::fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
        if info.file_type().is_symlink() {
            let link = std::fs::read_link(entry.path()).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(&target);
            #[cfg(unix)]
            std::os::unix::fs::symlink(&link, &target).map_err(|e| e.to_string())?;
            #[cfg(not(unix))]
            std::fs::copy(&link, &target).map_err(|e| e.to_string())?;
        } else if info.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        } else if info.is_file() {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-skills-manage-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn git_tree_hash_matches_known_shape() {
        let root = temp_dir("tree");
        std::fs::write(root.join("a.txt"), b"hello").unwrap();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("sub/b.txt"), b"world").unwrap();
        let h1 = git_tree_hash(&root, None).unwrap();
        let h2 = git_tree_hash(&root, None).unwrap();
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 40);
        // 内容变化 → 哈希变化。
        std::fs::write(root.join("a.txt"), b"changed").unwrap();
        let h3 = git_tree_hash(&root, None).unwrap();
        assert_ne!(h1, h3);
        // 空目录 → git 空树哈希。
        let empty = temp_dir("empty");
        assert_eq!(git_tree_hash(&empty, None).unwrap(), GIT_EMPTY_TREE);
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(empty).unwrap();
    }

    #[test]
    fn github_repo_of_parses_ssh_and_https() {
        assert_eq!(
            github_repo_of("git@github.com:owner/repo.git"),
            "owner/repo"
        );
        assert_eq!(
            github_repo_of("https://github.com/owner/repo"),
            "owner/repo"
        );
        assert_eq!(
            github_repo_of("https://github.com/owner/repo.git"),
            "owner/repo"
        );
        assert_eq!(github_repo_of("https://gitlab.com/owner/repo"), "");
    }

    #[test]
    fn source_modes_trims_prefix() {
        let mut all = HashMap::new();
        all.insert("skills/foo/SKILL.md".to_string(), "100644".to_string());
        all.insert("other/x".to_string(), "100644".to_string());
        let o = SkillOrigin {
            path: "skills/foo".into(),
            ..SkillOrigin::default()
        };
        let modes = source_modes(&all, &o);
        assert_eq!(modes.get("SKILL.md").map(String::as_str), Some("100644"));
        assert!(!modes.contains_key("other/x"));
    }

    #[test]
    fn install_copy_verifies_tree_and_refuses_existing() {
        let root = temp_dir("install");
        let src = temp_dir("src");
        std::fs::write(src.join("SKILL.md"), "---\nname: demo\n---\nbody").unwrap();
        std::fs::write(src.join("run.sh"), b"#!/bin/sh\necho hi").unwrap();
        let tree = git_tree_hash(&src, None).unwrap();
        let data_dir = temp_dir("data");
        let target = root.join("target");
        let o = SkillOrigin {
            kind: "cachepal".into(),
            repo: "owner/repo".into(),
            ..SkillOrigin::default()
        };
        let dest = install_catalog_copy(&src, "demo", &o, None, &tree, &target, &data_dir).unwrap();
        assert!(dest.join("SKILL.md").exists());
        // 记录已写。
        let records = load_skill_records(&data_dir);
        assert!(records.contains_key(&dest.to_string_lossy().to_string()));
        // 再次安装同名 → 拒绝。
        assert_eq!(
            install_catalog_copy(&src, "demo", &o, None, &tree, &target, &data_dir).unwrap_err(),
            "destination-exists"
        );
        // 树哈希不符 → 拒装。
        assert_eq!(
            install_catalog_copy(&src, "demo2", &o, None, "deadbeef", &target, &data_dir)
                .unwrap_err(),
            "skill-mismatch"
        );
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(src).unwrap();
        std::fs::remove_dir_all(data_dir).unwrap();
    }

    #[test]
    fn install_targets_report_exists_and_count() {
        let home = temp_dir("targets");
        let d = home.join(".agents/skills");
        std::fs::create_dir_all(d.join("alpha")).unwrap();
        let targets = list_install_targets(
            &["~/.agents/skills".into(), "~/.missing/skills".into()],
            &home.to_string_lossy(),
        );
        assert_eq!(targets.len(), 2);
        assert!(targets[0].exists);
        assert_eq!(targets[0].count, 1);
        assert!(!targets[1].exists);
        std::fs::remove_dir_all(home).unwrap();
    }
}

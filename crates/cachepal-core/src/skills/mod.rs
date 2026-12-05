//! 技能管理：五个默认技能目录的扫描、元数据解析与重复检测。
//! 软链是关系不是垃圾：~/.claude/skills 里大量软链指向 ~/.agents/skills。

pub mod manage;
pub use manage::{SkillOrigin, SkillRecord};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const ISSUE_BROKEN_LINK: &str = "broken_link";
pub const ISSUE_NO_META: &str = "no_meta";
pub const ISSUE_DUPLICATE: &str = "duplicate";
pub const ISSUE_DIVERGED: &str = "diverged";

/// 64MB，与 cleanzo 的限制一致；超过则放弃哈希（不判重复）。
const MAX_HASH_BYTES: i64 = 64 << 20;

/// 默认五个技能根目录（~ 前缀）。
pub const DEFAULT_DIRS: &[&str] = &[
    "~/.agents/skills",
    "~/.claude/skills",
    "~/.codex/skills",
    "~/.config/opencode/skills",
    "~/.workbuddy/skills",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillInfo {
    /// 所属技能根目录的展开绝对路径。
    pub dir: String,
    /// 优先 SKILL.md frontmatter 的 name，否则目录名。
    pub name: String,
    /// 实际目录/软链名。
    #[serde(rename = "dirName")]
    pub dir_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub path: String,
    pub link: bool,
    #[serde(
        rename = "linkTarget",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub link_target: String,
    #[serde(rename = "linkValid")]
    pub link_valid: bool,
    #[serde(rename = "sizeBytes")]
    pub size_bytes: i64,
    #[serde(rename = "fileCount")]
    pub file_count: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hash: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub modified: String,
    #[serde(
        rename = "installedAt",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub installed_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSummary {
    pub dirs: Vec<String>,
    pub skills: Vec<SkillInfo>,
    #[serde(rename = "totalBytes")]
    pub total_bytes: i64,
    #[serde(rename = "scannedAt")]
    pub scanned_at: String,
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

#[derive(Debug, Default)]
struct SkillMeta {
    name: String,
    desc: String,
}

/// 读取 SKILL.md / skill.md 的 frontmatter name 与 description。
/// 文件存在但无 frontmatter 也算找到元数据文件（只是没有 name/desc）。
fn read_skill_meta(dir: &Path) -> Option<SkillMeta> {
    for cand in ["SKILL.md", "skill.md"] {
        let Ok(data) = std::fs::read_to_string(dir.join(cand)) else {
            continue;
        };
        return Some(parse_frontmatter(&data));
    }
    None
}

/// 行级解析 `---` 包围的 YAML，只取 name / description 两个键。
fn parse_frontmatter(content: &str) -> SkillMeta {
    let mut m = SkillMeta::default();
    let trimmed = content.trim();
    if !trimmed.starts_with("---") {
        return m;
    }
    let rest = &trimmed[3..];
    let Some(end) = rest.find("---") else {
        return m;
    };
    for line in rest[..end].lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("name:") {
            m.name = v.trim().trim_matches(['"', '\'']).to_string();
        } else if let Some(v) = line.strip_prefix("description:") {
            m.desc = v.trim().trim_matches(['"', '\'']).to_string();
        }
    }
    m
}

/// 目录内容哈希：相对路径排序后增量 SHA-256（含路径与内容）。
/// 跳过软链；总量超限或读取不完整返回 None（不判重复）。
fn hash_dir(root: &Path) -> Option<String> {
    let mut total = 0i64;
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_symlink() {
            continue;
        }
        if entry.file_type().is_file() {
            total += entry.metadata().map(|m| m.len() as i64).unwrap_or(0);
            files.push(entry.path().to_path_buf());
        }
    }
    if total > MAX_HASH_BYTES {
        return None;
    }
    files.sort();
    let mut h = Sha256::new();
    for p in &files {
        let rel = p.strip_prefix(root).unwrap_or(p);
        h.update(rel.to_string_lossy().as_bytes());
        let data = std::fs::read(p).ok()?;
        h.update(&data);
    }
    Some(format!("{:x}", h.finalize()))
}

/// 统计目录大小、文件数与最新修改时间。内部软链不跟随、不统计。
fn measure(root: &Path, info: &mut SkillInfo) {
    let mut latest_ms = 0i64;
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_symlink() || !entry.file_type().is_file() {
            continue;
        }
        info.file_count += 1;
        if let Ok(meta) = entry.metadata() {
            info.size_bytes += meta.len() as i64;
            let ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            if ms > latest_ms {
                latest_ms = ms;
            }
        }
    }
    if latest_ms > 0
        && let Some(t) = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(latest_ms)
    {
        info.modified = t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    }
}

/// 扫描技能根目录的直接子项；目录不存在是常态，逐项容错。
pub fn scan(dirs: &[String], home: &str) -> SkillSummary {
    let mut sum = SkillSummary {
        scanned_at: chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        ..SkillSummary::default()
    };
    let mut seen = std::collections::HashSet::new();
    for dir in dirs {
        let Some(root) = expand_home(dir, home) else {
            continue;
        };
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        sum.dirs.push(root.to_string_lossy().into_owned());
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue; // .DS_Store、.system 等不算技能
            }
            let full = root.join(&name);
            if !seen.insert(full.clone()) {
                continue;
            }
            let Some(info) = read_entry(&root, &full, &name) else {
                continue;
            };
            if !info.link {
                sum.total_bytes += info.size_bytes;
            }
            sum.skills.push(info);
        }
    }
    // 重复判定按 name 分组：哈希一致 duplicate，不一致 diverged（都标）。
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, s) in sum.skills.iter().enumerate() {
        let key = if s.name.is_empty() {
            s.dir_name.clone()
        } else {
            s.name.clone()
        };
        by_name.entry(key).or_default().push(i);
    }
    for group in by_name.into_values() {
        let real: Vec<usize> = group.into_iter().filter(|&i| !sum.skills[i].link).collect();
        if real.len() < 2 {
            continue;
        }
        let all_same = real.iter().all(|&i| {
            !sum.skills[i].hash.is_empty() && sum.skills[i].hash == sum.skills[real[0]].hash
        });
        let issue = if all_same {
            ISSUE_DUPLICATE
        } else {
            ISSUE_DIVERGED
        };
        for &i in &real {
            if !sum.skills[i].issues.contains(&issue.to_string()) {
                sum.skills[i].issues.push(issue.to_string());
            }
        }
    }
    sum.skills
        .sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.dir.cmp(&b.dir)));
    sum
}

/// 检查一个直接子项是否构成技能条目；散落的普通文件不是技能。
fn read_entry(root: &Path, full: &Path, name: &str) -> Option<SkillInfo> {
    let meta = std::fs::symlink_metadata(full).ok()?;
    let mut info = SkillInfo {
        dir: root.to_string_lossy().into_owned(),
        dir_name: name.into(),
        path: full.to_string_lossy().into_owned(),
        ..SkillInfo::default()
    };
    if meta.file_type().is_symlink() {
        let target = std::fs::read_link(full).ok()?;
        info.link = true;
        info.link_target = target.to_string_lossy().into_owned();
        info.link_valid = full.exists();
        if !info.link_valid {
            info.issues.push(ISSUE_BROKEN_LINK.into());
        }
        // 元数据从目标读，方便 UI 展示。
        if let Some(m) = read_skill_meta(full) {
            info.name = m.name;
            info.description = m.desc;
        }
        if info.name.is_empty() {
            info.name = name.into();
        }
        return Some(info);
    }
    if !meta.file_type().is_dir() {
        return None;
    }
    info.link_valid = true;
    info.installed_at = meta.modified().ok().map(fmt_time).unwrap_or_default();
    measure(full, &mut info);
    match read_skill_meta(full) {
        Some(m) => {
            info.name = m.name;
            info.description = m.desc;
        }
        None => info.issues.push(ISSUE_NO_META.into()),
    }
    if info.name.is_empty() {
        info.name = name.into();
    }
    info.hash = hash_dir(full).unwrap_or_default();
    Some(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-skills-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn scan_finds_meta_links_and_issues() {
        let home = temp_home("scan");
        // 实体技能 A
        let a = home.join(".agents/skills/alpha");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::write(a.join("SKILL.md"), "---\nname: alpha\n---\nbody").unwrap();
        std::fs::write(a.join("run.sh"), b"echo hi").unwrap();
        // 无元数据技能 B
        let b = home.join(".agents/skills/beta");
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(b.join("tool.txt"), b"x").unwrap();
        // 软链 C → A
        let c = home.join(".claude/skills/alpha-link");
        std::fs::create_dir_all(c.parent().unwrap()).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&a, &c).unwrap();
        // 坏软链 D
        let d = home.join(".claude/skills/broken");
        #[cfg(unix)]
        std::os::unix::fs::symlink(home.join("no-such-target"), &d).unwrap();

        let dirs = vec![
            format!("{}/.agents/skills", home.display()),
            format!("{}/.claude/skills", home.display()),
        ];
        let sum = scan(&dirs, &home.to_string_lossy());
        let alpha = sum.skills.iter().find(|s| s.name == "alpha").unwrap();
        assert!(!alpha.link);
        assert!(alpha.size_bytes > 0);
        assert_eq!(alpha.hash.len(), 64);
        let link = sum
            .skills
            .iter()
            .find(|s| s.dir_name == "alpha-link")
            .unwrap();
        assert!(link.link);
        assert!(link.link_valid);
        assert_eq!(link.size_bytes, 0);
        let broken = sum.skills.iter().find(|s| s.dir_name == "broken").unwrap();
        assert!(broken.issues.contains(&ISSUE_BROKEN_LINK.to_string()));
        let beta = sum.skills.iter().find(|s| s.dir_name == "beta").unwrap();
        assert!(beta.issues.contains(&ISSUE_NO_META.to_string()));
        // 软链不计入总大小。
        assert_eq!(sum.total_bytes, alpha.size_bytes + beta.size_bytes);
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn duplicate_and_diverged_marking() {
        let home = temp_home("dup");
        let a = home.join(".agents/skills/gamma");
        let b = home.join(".claude/skills/gamma");
        for dir in [&a, &b] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("SKILL.md"), "---\nname: gamma\n---\nsame").unwrap();
        }
        std::fs::write(a.join("data.txt"), b"AAA").unwrap();
        std::fs::write(b.join("data.txt"), b"AAA").unwrap();
        let dirs = vec![
            format!("{}/.agents/skills", home.display()),
            format!("{}/.claude/skills", home.display()),
        ];
        let sum = scan(&dirs, &home.to_string_lossy());
        assert!(
            sum.skills
                .iter()
                .all(|s| s.name == "gamma" && s.issues.contains(&ISSUE_DUPLICATE.to_string()))
        );

        // 分叉：内容不同。
        std::fs::write(b.join("data.txt"), b"BBB").unwrap();
        let sum2 = scan(&dirs, &home.to_string_lossy());
        assert!(
            sum2.skills
                .iter()
                .all(|s| s.name == "gamma" && s.issues.contains(&ISSUE_DIVERGED.to_string()))
        );
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn frontmatter_parses_quotes_and_missing() {
        let m = parse_frontmatter("---\nname: \"quoted\"\ndescription: 'single'\n---\nrest");
        assert_eq!(m.name, "quoted");
        assert_eq!(m.desc, "single");
        let m2 = parse_frontmatter("no frontmatter here");
        assert!(m2.name.is_empty());
    }

    #[test]
    fn missing_dirs_are_silent() {
        let home = temp_home("missing");
        let sum = scan(
            &[format!("{}/.does-not-exist/skills", home.display())],
            &home.to_string_lossy(),
        );
        assert!(sum.skills.is_empty());
        assert!(sum.dirs.is_empty());
        std::fs::remove_dir_all(home).unwrap();
    }
}

//! 用户自写的清理规则：多目录、文件名 glob、大小区间、修改时间过滤、递归与
//! 空目录清理。纯文件系统逻辑；policy/safety 检查由服务层注入。

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_RULES: usize = 20;
pub const MAX_ROOTS_PER_RULE: usize = 8;
pub const MAX_PATTERNS_PER_RULE: usize = 16;
pub const MAX_TEXT_LENGTH: usize = 80;
pub const MAX_FILTER_DAYS: i64 = 3650;
pub const MAX_ENTRIES_PER_RULE: usize = 20_000;

pub const MODIFIED_MODE_ANY: &str = "any";
pub const MODIFIED_MODE_OLDER: &str = "olderThan";
pub const MODIFIED_MODE_NEWER: &str = "newerThan";

/// 文件修改时间过滤；Mode 为 any 时忽略 Days。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModifiedTime {
    #[serde(default)]
    pub mode: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub days: i64,
}

fn is_zero(v: &i64) -> bool {
    *v == 0
}

/// 一条自定义清理规则；大小单位为字节，None 表示不限。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub roots: Vec<String>,
    #[serde(default)]
    pub name_patterns: Vec<String>,
    #[serde(default)]
    pub minimum_bytes: Option<i64>,
    #[serde(default)]
    pub maximum_bytes: Option<i64>,
    #[serde(default)]
    pub modified_time: ModifiedTime,
    #[serde(default)]
    pub recursive: bool,
    #[serde(default)]
    pub remove_empty_directories: bool,
    /// 每个根只扫描同一挂载点；跨设备子目录整棵跳过。
    #[serde(default)]
    pub same_filesystem: bool,
}

/// 持久化的规则集合，被所有自定义清理入口共享。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub include_standard_rules: bool,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

/// 扫描命中的一条文件。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub modified: i64,
    #[serde(default)]
    pub rule_id: String,
}

/// 一次扫描的权威范围。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    #[serde(default)]
    pub files: Vec<Entry>,
    #[serde(default)]
    pub empty_directories: Vec<String>,
    #[serde(default)]
    pub missing_roots: i64,
    #[serde(default)]
    pub scanned_files: i64,
    #[serde(default)]
    pub scanned_bytes: i64,
    #[serde(default)]
    pub truncated: bool,
}

fn valid_rule_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// 校验整份偏好设置。
pub fn validate(p: &Preferences) -> Result<(), String> {
    if p.rules.len() > MAX_RULES {
        return Err(format!("规则过多（{} > {MAX_RULES}）", p.rules.len()));
    }
    let mut ids = std::collections::HashSet::new();
    for r in &p.rules {
        validate_rule(r, &mut ids)?;
    }
    Ok(())
}

fn validate_rule(r: &Rule, ids: &mut std::collections::HashSet<String>) -> Result<(), String> {
    if !valid_rule_id(&r.id) {
        return Err(format!("规则 ID 无效: {:?}", r.id));
    }
    if !ids.insert(r.id.clone()) {
        return Err(format!("规则 ID 重复: {:?}", r.id));
    }
    if r.roots.is_empty() || r.roots.len() > MAX_ROOTS_PER_RULE {
        return Err("目录数量无效".into());
    }
    for root in &r.roots {
        validate_root(root)?;
    }
    if r.name_patterns.is_empty() || r.name_patterns.len() > MAX_PATTERNS_PER_RULE {
        return Err("文件名匹配模式数量无效".into());
    }
    for pattern in &r.name_patterns {
        let pattern = pattern.trim();
        if pattern.is_empty()
            || pattern.chars().count() > MAX_TEXT_LENGTH
            || pattern.contains('/')
            || pattern.contains('\\')
            || pattern.contains("**")
        {
            return Err(format!("文件名匹配模式无效: {pattern:?}"));
        }
    }
    if let (Some(min), Some(max)) = (r.minimum_bytes, r.maximum_bytes)
        && min > max
    {
        return Err("最小大小超过最大大小".into());
    }
    if r.minimum_bytes.is_some_and(|v| v < 0) {
        return Err("最小大小为负".into());
    }
    if r.maximum_bytes.is_some_and(|v| v < 0) {
        return Err("最大大小为负".into());
    }
    match r.modified_time.mode.as_str() {
        MODIFIED_MODE_ANY => {}
        MODIFIED_MODE_OLDER | MODIFIED_MODE_NEWER => {
            if r.modified_time.days < 1 || r.modified_time.days > MAX_FILTER_DAYS {
                return Err("修改时间过滤天数无效".into());
            }
        }
        _ => return Err("修改时间模式无效".into()),
    }
    Ok(())
}

/// 拒绝相对路径、`..` 穿越与空字节。链接与权限在扫描时按真实文件系统判定。
fn validate_root(root: &str) -> Result<(), String> {
    let root = root.trim();
    if root.is_empty() || !Path::new(root).is_absolute() || root.contains('\0') {
        return Err(format!("目录无效: {root:?}"));
    }
    // 检查原始输入：filepath.Clean 会悄悄解掉 ".."。
    for part in root.split(std::path::MAIN_SEPARATOR) {
        if part == ".." {
            return Err(format!("目录无效: {root:?}"));
        }
    }
    Ok(())
}

/// 规范化：裁剪文本、去重、逐条规则折叠嵌套根目录；规则顺序保持用户书写顺序。
pub fn normalize(p: &Preferences) -> Preferences {
    let mut out = Preferences {
        schema_version: SCHEMA_VERSION,
        include_standard_rules: p.include_standard_rules,
        rules: Vec::with_capacity(p.rules.len()),
    };
    for r in &p.rules {
        let mut r = r.clone();
        r.schema_version = SCHEMA_VERSION;
        r.id = r.id.trim().to_string();
        r.name = r.name.trim().to_string();
        for root in &mut r.roots {
            *root = Path::new(root.trim()).to_string_lossy().into_owned();
        }
        for pattern in &mut r.name_patterns {
            *pattern = pattern.trim().to_string();
        }
        let mut seen = std::collections::HashSet::new();
        let mut roots: Vec<String> = Vec::with_capacity(r.roots.len());
        for root in r.roots.drain(..) {
            if root.is_empty() || !seen.insert(root.clone()) {
                continue;
            }
            roots.push(root);
        }
        // 父目录覆盖已加入的后代目录。
        roots.sort_by_key(|r| r.len());
        let mut collapsed: Vec<String> = Vec::with_capacity(roots.len());
        for root in roots {
            if collapsed.iter().any(|kept| is_same_or_child(&root, kept)) {
                continue;
            }
            collapsed.push(root);
        }
        r.roots = collapsed;
        if r.modified_time.mode.is_empty() {
            r.modified_time.mode = MODIFIED_MODE_ANY.into();
        }
        out.rules.push(r);
    }
    out
}

fn is_same_or_child(path: &str, parent: &str) -> bool {
    let path = Path::new(path);
    let parent = Path::new(parent);
    if path == parent {
        return true;
    }
    match path.strip_prefix(parent) {
        Ok(rel) => !rel.starts_with(".."),
        Err(_) => false,
    }
}

/// 判断文件是否满足规则的全部过滤条件。
pub fn matches(
    r: &Rule,
    name: &str,
    size: i64,
    modified: chrono::DateTime<chrono::Utc>,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    let mut matched = false;
    for pattern in &r.name_patterns {
        let pattern = pattern.trim();
        if glob_match(pattern, name) {
            matched = true;
            break;
        }
    }
    if !matched {
        return false;
    }
    if r.minimum_bytes.is_some_and(|min| size < min) {
        return false;
    }
    if r.maximum_bytes.is_some_and(|max| size > max) {
        return false;
    }
    let age = now - modified;
    match r.modified_time.mode.as_str() {
        MODIFIED_MODE_OLDER if age < chrono::Duration::days(r.modified_time.days) => false,
        MODIFIED_MODE_NEWER if age > chrono::Duration::days(r.modified_time.days) => false,
        _ => true,
    }
}

/// 文件名 glob 匹配（`*` / `?` / `[...]`，不支持路径分隔符）。
fn glob_match(pattern: &str, name: &str) -> bool {
    fn helper(p: &[char], n: &[char]) -> bool {
        if p.is_empty() {
            return n.is_empty();
        }
        match p[0] {
            '*' => {
                for i in 0..=n.len() {
                    if helper(&p[1..], &n[i..]) {
                        return true;
                    }
                }
                false
            }
            '?' => !n.is_empty() && helper(&p[1..], &n[1..]),
            '[' => {
                if n.is_empty() {
                    return false;
                }
                let mut i = 1;
                let negate = p.get(1) == Some(&'!') || p.get(1) == Some(&'^');
                if negate {
                    i += 1;
                }
                let mut matched = false;
                while i < p.len() && p[i] != ']' {
                    if i + 2 < p.len() && p[i + 1] == '-' && p[i + 2] != ']' {
                        if n[0] >= p[i] && n[0] <= p[i + 2] {
                            matched = true;
                        }
                        i += 3;
                    } else {
                        if n[0] == p[i] {
                            matched = true;
                        }
                        i += 1;
                    }
                }
                if i >= p.len() {
                    return false; // 未闭合的 []
                }
                if matched == negate {
                    return false;
                }
                helper(&p[i + 1..], &n[1..])
            }
            c => !n.is_empty() && n[0] == c && helper(&p[1..], &n[1..]),
        }
    }
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    helper(&p, &n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> Rule {
        Rule {
            schema_version: SCHEMA_VERSION,
            id: "logs".into(),
            name: "日志".into(),
            roots: vec!["/tmp/logs".into()],
            name_patterns: vec!["*.log".into()],
            minimum_bytes: Some(10),
            maximum_bytes: Some(1000),
            modified_time: ModifiedTime {
                mode: MODIFIED_MODE_ANY.into(),
                days: 0,
            },
            recursive: true,
            remove_empty_directories: false,
            same_filesystem: false,
        }
    }

    #[test]
    fn validate_rejects_bad_rules() {
        let mut r = rule();
        r.id = "bad id".into();
        assert!(
            validate(&Preferences {
                rules: vec![r.clone()],
                ..Preferences::default()
            })
            .is_err()
        );
        let mut r2 = rule();
        r2.roots = vec!["relative/path".into()];
        assert!(
            validate(&Preferences {
                rules: vec![r2],
                ..Preferences::default()
            })
            .is_err()
        );
        let dup = Preferences {
            rules: vec![rule(), rule()],
            ..Preferences::default()
        };
        assert!(validate(&dup).is_err());
        assert!(
            validate(&Preferences {
                rules: vec![rule()],
                ..Preferences::default()
            })
            .is_ok()
        );
    }

    #[test]
    fn normalize_collapses_nested_roots() {
        let mut r = rule();
        r.roots = vec!["/a/b".into(), "/a/b/c".into(), "/a/b".into(), "/x".into()];
        let p = Preferences {
            rules: vec![r],
            ..Preferences::default()
        };
        let n = normalize(&p);
        // 根目录按长度升序折叠（与 Go 版一致）：父目录在前，后代被覆盖。
        assert_eq!(n.rules[0].roots, vec!["/x".to_string(), "/a/b".to_string()]);
        assert_eq!(n.rules[0].modified_time.mode, MODIFIED_MODE_ANY);
    }

    #[test]
    fn matches_applies_all_filters() {
        let r = rule();
        let now = chrono::Utc::now();
        assert!(matches(&r, "a.log", 100, now, now));
        assert!(!matches(&r, "a.txt", 100, now, now));
        assert!(!matches(&r, "a.log", 5, now, now));
        assert!(!matches(&r, "a.log", 5000, now, now));
    }

    #[test]
    fn glob_matching_handles_brackets_and_stars() {
        assert!(glob_match("*.log", "a.log"));
        assert!(!glob_match("*.log", "a.txt"));
        assert!(glob_match("a?c", "abc"));
        assert!(glob_match("[ab]c", "ac"));
        assert!(!glob_match("[!ab]c", "ac"));
    }
}

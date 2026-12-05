//! 安全闸门：受保护 deny-list、受保护文件名/扩展名、24h recency、
//! symlink jail、路径根校验。scan 与 clean 在测量或删除前都必须咨询本模块。
//!
//! 设计目标：规则文件里的 bug 永远不能造成缓存目录之外的数据丢失。
//! 全部逻辑纯函数化（除 symlink 检测），便于穷举单测。

use crate::rule::Registry;
use glob::Pattern;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

/// 无论出现在哪里都受保护的文件名（凭据、密钥、配置）。
pub const PROTECTED_NAMES: &[&str] = &[
    ".credentials.json",
    "credentials.json",
    "auth.json",
    "oauth_creds.json",
    "google_accounts.json",
    "settings.json",
    "settings.local.json",
    "config.toml",
    "config.json",
    ".claude.json",
    "claude_desktop_config.json",
    "mcp.json",
    "mcp_config.json",
    "keybindings.json",
    "agents.md",
    "claude.md",
    "gemini.md",
    "id_ed25519",
    "id_ed25519.pub",
    "id_rsa",
    "credentials",
    "secrets",
    ".env",
    "extra_model_paths.yaml",
    "config.txt",
    "ui_config.json",
    "local storage",
    "indexeddb",
    "session storage",
    "cookies",
];

/// 模型权重等重获取代价高的扩展名。
pub const PROTECTED_EXTENSIONS: &[&str] = &[
    ".safetensors",
    ".ckpt",
    ".pt",
    ".pth",
    ".onnx",
    ".gguf",
    ".tflite",
    ".mlpackage",
    ".mlmodel",
    ".mlx",
];

pub const RECENCY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// 可清理、可默认勾选。
    Ok,
    /// 硬阻断，绝不可触碰。
    Denied,
    /// 不阻断，但不得默认勾选（如 24h 内修改）。
    NeedsReview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedlineCategory {
    CloudDisk,
    SystemTree,
    UserDir,
}

#[derive(Debug, Clone)]
pub struct RedlinePath {
    pub path: PathBuf,
    pub category: RedlineCategory,
}

/// 预编译的 deny glob：避免扫描时对每个文件重新解析 glob 模式。
#[derive(Debug, Clone)]
struct CompiledDenyGlob {
    raw: String,
    base: Option<Pattern>,
    full: Option<Pattern>,
    directory_prefix: Option<PathBuf>,
}

impl CompiledDenyGlob {
    fn compile(pattern: &str) -> Self {
        if pattern.is_empty() {
            return Self {
                raw: pattern.to_owned(),
                base: None,
                full: None,
                directory_prefix: None,
            };
        }
        if !pattern.contains(std::path::MAIN_SEPARATOR) {
            return Self {
                raw: pattern.to_owned(),
                base: Pattern::new(pattern).ok(),
                full: None,
                directory_prefix: None,
            };
        }
        let directory_prefix = pattern
            .strip_suffix(&format!("{}*", std::path::MAIN_SEPARATOR))
            .map(PathBuf::from);
        Self {
            raw: pattern.to_owned(),
            base: None,
            full: Pattern::new(pattern).ok(),
            directory_prefix,
        }
    }

    fn matches(&self, clean: &str, path: &Path, base: &str) -> bool {
        if let Some(pattern) = &self.base {
            return pattern.matches(base);
        }
        if let Some(pattern) = &self.full
            && pattern.matches(clean)
        {
            return true;
        }
        self.directory_prefix
            .as_ref()
            .is_some_and(|prefix| path == prefix || path.starts_with(prefix))
    }
}

/// 编译后的安全策略。
#[derive(Debug, Clone)]
pub struct Policy {
    pub root: PathBuf,
    pub protected: Vec<PathBuf>,
    pub protected_paths: Vec<PathBuf>,
    pub deny_globs: Vec<String>,
    pub allow_symlinks: bool,
    allow_paths: Vec<PathBuf>,
    user_dir_prefixes: HashSet<PathBuf>,
    protected_set: HashSet<PathBuf>,
    deny_patterns: Vec<CompiledDenyGlob>,
}

impl Policy {
    /// 标准策略：用户个人目录（Desktop/Downloads/Documents…）为红线。
    pub fn new(home: &Path, registry: &Registry, allow_symlinks: bool) -> Self {
        Self::build(home, registry, &[], allow_symlinks, false)
    }

    /// 安装包清理等明确以用户目录为扫描目标的场景。
    pub fn allow_user_dirs(home: &Path, registry: &Registry, allow_symlinks: bool) -> Self {
        Self::build(home, registry, &[], allow_symlinks, true)
    }

    /// 显式白名单：仅豁免用户目录前缀与受保护文件名/扩展名；
    /// 系统树/云盘/凭证红线、deny glob、symlink 检查仍生效。
    pub fn with_allowed_paths(
        home: &Path,
        registry: &Registry,
        allow_paths: &[String],
        allow_symlinks: bool,
    ) -> Self {
        Self::build(home, registry, allow_paths, allow_symlinks, false)
    }

    fn build(
        home: &Path,
        registry: &Registry,
        allow_paths: &[String],
        allow_symlinks: bool,
        allow_user_dirs: bool,
    ) -> Self {
        let home = normalize(home);
        let allow_paths: Vec<PathBuf> = allow_paths
            .iter()
            .map(|s| normalize(&expand_home(s, &home)))
            .filter(|p| p.as_os_str() != "" && p.as_os_str() != ".")
            .collect();

        let mut protected = Vec::new();
        let mut protected_set = HashSet::new();
        for s in registry
            .protected
            .iter()
            .chain(registry.protected_paths.iter())
        {
            let p = normalize(&expand_home(s, &home));
            if protected_set.insert(p.clone()) {
                protected.push(p);
            }
        }

        // 内置红线：系统树 + 凭证目录 + 用户目录。
        let mut protected_paths: Vec<PathBuf> = Vec::new();
        let mut user_dir_prefixes = HashSet::new();
        for rl in default_redlines(&home) {
            let p = normalize(&rl.path);
            if rl.category == RedlineCategory::UserDir {
                if allow_user_dirs || is_under_any(&p, &allow_paths) {
                    continue;
                }
                user_dir_prefixes.insert(p.clone());
            }
            if !protected_paths.contains(&p) {
                protected_paths.push(p);
            }
        }

        let deny_globs: Vec<String> = registry
            .deny_globs()
            .iter()
            .map(|s| {
                normalize(&expand_home(s, &home))
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();

        let deny_patterns = deny_globs
            .iter()
            .map(|pattern| CompiledDenyGlob::compile(pattern))
            .collect();

        Self {
            root: home,
            protected,
            protected_paths,
            deny_globs,
            allow_symlinks,
            allow_paths,
            user_dir_prefixes,
            protected_set,
            deny_patterns,
        }
    }

    fn under_allowed_path(&self, path: &Path) -> bool {
        is_under_any(path, &self.allow_paths)
    }

    /// 核心裁决：受保护名/扩展名 → Denied；24h 内修改 → NeedsReview；否则 Ok。
    pub fn judge(&self, abs_path: &Path, mod_time: Option<SystemTime>) -> (Verdict, String) {
        let allowed = self.under_allowed_path(abs_path);
        let base = abs_path
            .file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();

        if !allowed && PROTECTED_NAMES.contains(&base.as_str()) {
            return (Verdict::Denied, format!("protected filename: {base}"));
        }
        let ext = abs_path
            .extension()
            .map(|s| format!(".{}", s.to_string_lossy().to_lowercase()))
            .unwrap_or_default();
        if !allowed && PROTECTED_EXTENSIONS.contains(&ext.as_str()) {
            return (Verdict::Denied, format!("protected model file: {base}"));
        }
        if let Some(mt) = mod_time
            && let Ok(age) = SystemTime::now().duration_since(mt)
            && age < RECENCY
        {
            return (
                Verdict::NeedsReview,
                "modified within the last 24h; possibly work in progress".into(),
            );
        }
        (Verdict::Ok, String::new())
    }

    /// 检查路径是否可触碰：deny-list、前缀、deny glob、symlink。
    /// 返回 Err 表示硬阻断（原因可直接展示）。
    pub fn check(&self, path: &Path) -> Result<(), String> {
        let p = normalize(&expand_home_path(path, &self.root));
        let s = p.to_string_lossy();

        if self.protected_set.contains(&p) {
            return Err(format!("protected path: {s}"));
        }
        for prefix in &self.protected_paths {
            if p == *prefix || is_under_path(&p, prefix) {
                if self.user_dir_prefixes.contains(prefix) && self.under_allowed_path(&p) {
                    continue;
                }
                return Err(format!("protected subtree: {}", prefix.display()));
            }
        }
        let base = p
            .file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_default();
        for compiled in &self.deny_patterns {
            if compiled.matches(&s, &p, &base) {
                return Err(format!("denied by policy: {}", compiled.raw));
            }
        }
        if !self.allow_symlinks && path_is_symlink(&p) {
            return Err(format!("symlink refused: {s}"));
        }
        Ok(())
    }

    /// symlink jail：candidate 相对 root 的每一级组件都不得是 symlink。
    pub fn symlink_jail_broken(&self, root: &Path, candidate: &Path) -> Result<bool, String> {
        let root = normalize(root);
        let cand = normalize(candidate);
        if cand != root && !cand.starts_with(&root) {
            return Err(format!(
                "candidate {} outside root {}",
                cand.display(),
                root.display()
            ));
        }
        let rel = cand.strip_prefix(&root).map_err(|e| e.to_string())?;
        let mut cur = root;
        for part in rel.components() {
            if let Component::Normal(name) = part {
                cur.push(name);
                if path_is_symlink(&cur) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// 接收不可信输入（拖拽/剪贴板）时验证路径解析后仍在 root 内。
    pub fn safe_root(&self, root: &Path, path: &Path) -> Result<(), String> {
        let root = normalize(root);
        let resolved = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
        if !resolved.starts_with(&root) {
            return Err(format!("path escapes root: {}", path.display()));
        }
        Ok(())
    }

    /// Execution-time variant. It repeats the passive policy check and then
    /// rejects symlinked ancestors below the configured home root.
    pub fn check_execution(&self, path: &Path) -> Result<(), String> {
        self.check(path)?;
        let normalized = normalize(&expand_home_path(path, &self.root));
        if normalized.starts_with(&self.root)
            && self.symlink_jail_broken(&self.root, &normalized)?
        {
            return Err(format!(
                "symlinked ancestor escapes root {}",
                self.root.display()
            ));
        }
        Ok(())
    }

    pub fn check_all<'a, I>(&self, paths: I) -> Result<(), String>
    where
        I: IntoIterator<Item = &'a Path>,
    {
        for path in paths {
            self.check(path)?;
        }
        Ok(())
    }

    pub fn redline_for(&self, path: &Path) -> Option<(RedlineCategory, PathBuf)> {
        let p = normalize(&expand_home_path(path, &self.root));
        self.protected_paths
            .iter()
            .find(|prefix| is_under_path(&p, prefix))
            .map(|prefix| {
                let lower = prefix.to_string_lossy().to_ascii_lowercase();
                let category = if [
                    "desktop",
                    "documents",
                    "downloads",
                    "pictures",
                    "music",
                    "movies",
                    "videos",
                ]
                .iter()
                .any(|x| lower.ends_with(x))
                {
                    RedlineCategory::UserDir
                } else if [
                    "icloud",
                    "dropbox",
                    "onedrive",
                    "google drive",
                    "cloudstorage",
                ]
                .iter()
                .any(|x| lower.contains(x))
                {
                    RedlineCategory::CloudDisk
                } else {
                    RedlineCategory::SystemTree
                };
                (category, prefix.clone())
            })
    }

    /// 用户目录红线（供 UI 展示）。
    pub fn user_dir_redlines(&self) -> Vec<PathBuf> {
        self.user_dir_prefixes.iter().cloned().collect()
    }
}

/// 内置红线：系统树 + 凭证目录 + 用户个人目录。
pub fn default_redlines(home: &Path) -> Vec<RedlinePath> {
    let mut out = Vec::new();
    let sys: &[&str] = match std::env::consts::OS {
        "macos" => &[
            "/System",
            "/Library",
            "/Applications",
            "/private",
            "/usr",
            "/bin",
            "/sbin",
            "/opt/homebrew",
        ],
        "windows" => &[
            "C:\\Windows",
            "C:\\Program Files",
            "C:\\Program Files (x86)",
            "C:\\ProgramData",
        ],
        _ => &[
            "/bin", "/sbin", "/usr", "/lib", "/lib64", "/etc", "/boot", "/proc", "/sys", "/dev",
            "/var/lib",
        ],
    };
    for p in sys {
        out.push(RedlinePath {
            path: PathBuf::from(p),
            category: RedlineCategory::SystemTree,
        });
    }
    for cred in [
        ".ssh",
        ".gnupg",
        ".config",
        "Library/Mail",
        "Library/Messages",
        "Library/Keychains",
        "Library/Application Support/AddressBook",
        ".cachepal/histories_archived",
        ".cachepal/files_archived",
        ".cachepal/quarantine",
    ] {
        out.push(RedlinePath {
            path: home.join(cred),
            category: RedlineCategory::CloudDisk,
        });
    }
    for dir in [
        "Desktop",
        "Documents",
        "Pictures",
        "Music",
        "Movies",
        "Downloads",
        "Videos",
    ] {
        out.push(RedlinePath {
            path: home.join(dir),
            category: RedlineCategory::UserDir,
        });
    }
    out
}

pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

pub fn expand_home(s: &str, home: &Path) -> PathBuf {
    if s == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = s.strip_prefix("~/") {
        return home.join(rest);
    }
    PathBuf::from(s)
}

fn expand_home_path(p: &Path, home: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    expand_home(&s, home)
}

fn is_under_any(path: &Path, prefixes: &[PathBuf]) -> bool {
    prefixes.iter().any(|p| path == p || is_under_path(path, p))
}

fn is_under_path(path: &Path, prefix: &Path) -> bool {
    path.strip_prefix(prefix).is_ok()
}

fn path_is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> Policy {
        let home = Path::new("/tmp/cachepal-test-home");
        let reg = Registry {
            protected: vec!["~/.ssh".into()],
            protected_paths: vec!["~/Library/Mail".into()],
            ..Registry::default()
        };
        Policy::new(home, &reg, false)
    }

    #[test]
    fn protected_names_are_denied() {
        let p = policy();
        let (v, _) = p.judge(Path::new("/tmp/x/credentials.json"), None);
        assert_eq!(v, Verdict::Denied);
        let (v, _) = p.judge(Path::new("/tmp/x/cache.db"), None);
        assert_eq!(v, Verdict::Ok);
    }

    #[test]
    fn protected_extensions_are_denied() {
        let p = policy();
        let (v, _) = p.judge(Path::new("/tmp/x/model.gguf"), None);
        assert_eq!(v, Verdict::Denied);
    }

    #[test]
    fn recency_needs_review() {
        let p = policy();
        let now = SystemTime::now();
        let (v, _) = p.judge(Path::new("/tmp/x/cache.db"), Some(now));
        assert_eq!(v, Verdict::NeedsReview);
        let old = now - Duration::from_secs(48 * 3600);
        let (v, _) = p.judge(Path::new("/tmp/x/cache.db"), Some(old));
        assert_eq!(v, Verdict::Ok);
    }

    #[test]
    fn protected_paths_block_subtree() {
        let p = policy();
        assert!(
            p.check(Path::new("/tmp/cachepal-test-home/.ssh/id_rsa"))
                .is_err()
        );
        assert!(
            p.check(Path::new("/tmp/cachepal-test-home/Library/Mail/x"))
                .is_err()
        );
        assert!(
            p.check(Path::new("/tmp/cachepal-test-home/Library/Caches/x"))
                .is_ok()
        );
    }

    #[test]
    fn user_dirs_are_redlines() {
        let p = policy();
        assert!(
            p.check(Path::new("/tmp/cachepal-test-home/Downloads/a"))
                .is_err()
        );
        let p2 = Policy::allow_user_dirs(
            Path::new("/tmp/cachepal-test-home"),
            &Registry::default(),
            false,
        );
        assert!(
            p2.check(Path::new("/tmp/cachepal-test-home/Downloads/a"))
                .is_ok()
        );
    }
}

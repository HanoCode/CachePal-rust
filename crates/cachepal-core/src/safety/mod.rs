//! 安全闸门：受保护 deny-list、受保护文件名/扩展名、24h recency、
//! symlink jail、路径根校验。scan 与 clean 在测量或删除前都必须咨询本模块。
//!
//! 设计目标：规则文件里的 bug 永远不能造成缓存目录之外的数据丢失。
//! 全部逻辑纯函数化（除 symlink 检测），便于穷举单测。

use crate::rule::Registry;
use glob::Pattern;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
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

/// 受保护文件名的常量化查找表。
///
/// `judge` 在扫描热路径上对每个文件调用一次。原先这里是
/// `to_lowercase()` 分配 + 32 元素线性数组扫描；改成一次性构建的
/// `HashSet` 后，命中判定是 O(1) 且无需为「未命中」这个常见分支分配。
fn protected_name_set() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| PROTECTED_NAMES.iter().copied().collect())
}

/// 受保护扩展名的常量化查找表（带前导点，与 `judge` 的比较形式一致）。
fn protected_extension_set() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| PROTECTED_EXTENSIONS.iter().copied().collect())
}

/// 不分配地比较扩展名：避免 `format!(".{}", ext.to_lowercase())`。
///
/// `PROTECTED_EXTENSIONS` 全部是 ASCII，因此只需忽略 ASCII 大小写；
/// 非 ASCII 扩展名不可能命中，直接返回 false。
fn is_protected_extension(ext: &std::ffi::OsStr) -> bool {
    let Some(ext) = ext.to_str() else {
        return false;
    };
    if ext.is_empty() || !ext.is_ascii() {
        return false;
    }
    let set = protected_extension_set();
    // 绝大多数扩展名不是受保护类型：先用长度做廉价预筛，
    // 避免为每个文件都遍历整个集合。
    set.iter().any(|candidate| {
        candidate.len() == ext.len() + 1 && candidate[1..].eq_ignore_ascii_case(ext)
    })
}

/// 不分配地比较文件名：避免 `to_lowercase()`。
///
/// `PROTECTED_NAMES` 全部是 ASCII。对非 ASCII 文件名走 `to_lowercase`
/// 兜底，保证与原有语义完全一致（极少数含非 ASCII 字符的受保护名）。
fn is_protected_name(name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        // 非 UTF-8 文件名不可能等于任何 ASCII 受保护名。
        return false;
    };
    let set = protected_name_set();
    if set.contains(name) {
        return true;
    }
    if name.is_ascii() {
        return set
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(name));
    }
    set.contains(name.to_lowercase().as_str())
}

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
    ///
    /// 返回 `&'static str` 而非 `String`：扫描热路径上每个文件都会调用本函数，
    /// 原实现为每个文件做 2 次堆分配（`to_lowercase` + `format!`），而
    /// `NeedsReview` 分支分配出的说明字符串在调用方被立刻丢弃。
    /// 需要带路径细节的展示文案请用 [`Policy::judge_detailed`]。
    pub fn judge(&self, abs_path: &Path, mod_time: Option<SystemTime>) -> (Verdict, &'static str) {
        let allowed = self.under_allowed_path(abs_path);

        if !allowed
            && let Some(name) = abs_path.file_name()
            && is_protected_name(name)
        {
            return (Verdict::Denied, "protected filename");
        }
        if !allowed
            && let Some(ext) = abs_path.extension()
            && is_protected_extension(ext)
        {
            return (Verdict::Denied, "protected model file");
        }
        if let Some(mt) = mod_time
            && let Ok(age) = SystemTime::now().duration_since(mt)
            && age < RECENCY
        {
            return (
                Verdict::NeedsReview,
                "modified within the last 24h; possibly work in progress",
            );
        }
        (Verdict::Ok, "")
    }

    /// 带路径细节的裁决说明，供需要展示具体文件名的场景使用。
    ///
    /// 判定逻辑与 [`Policy::judge`] 完全一致，仅在确认 Denied 时才分配字符串。
    pub fn judge_detailed(
        &self,
        abs_path: &Path,
        mod_time: Option<SystemTime>,
    ) -> (Verdict, String) {
        let (verdict, reason) = self.judge(abs_path, mod_time);
        if verdict != Verdict::Denied {
            return (verdict, reason.to_owned());
        }
        let base = abs_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        (verdict, format!("{reason}: {base}"))
    }

    /// 检查路径是否可触碰：deny-list、前缀、deny glob、symlink。
    /// 返回 Err 表示硬阻断（原因可直接展示）。
    ///
    /// 本方法会为 symlink 判定做一次 `symlink_metadata`。**扫描热路径请改用
    /// [`Policy::check_with_file_type`]**——遍历器（walkdir/read_dir）已经持有
    /// entry 的 `FileType`，再 stat 一次是纯粹的浪费：百万级 entry 的扫描会
    /// 因此多出百万次 lstat。
    pub fn check(&self, path: &Path) -> Result<(), String> {
        let p = normalize(&expand_home_path(path, &self.root));
        self.check_normalized(&p, path_is_symlink(&p))
    }

    /// `check` 的免 syscall 变体：调用方传入已知的 symlink 判定结果。
    ///
    /// `is_symlink` 必须来自遍历器为**同一个路径**返回的 `FileType`
    /// （例如 `DirEntry::file_type()` 或 walkdir 的 `entry.file_type()`）。
    /// 语义与 [`Policy::check`] 完全一致，只是省掉那次 `symlink_metadata`。
    pub fn check_with_file_type(&self, path: &Path, is_symlink: bool) -> Result<(), String> {
        let p = normalize(&expand_home_path(path, &self.root));
        self.check_normalized(&p, is_symlink)
    }

    /// 归一化后的策略判定；`is_symlink` 由调用方提供，避免重复 stat。
    fn check_normalized(&self, p: &Path, is_symlink: bool) -> Result<(), String> {
        if self.protected_set.contains(p) {
            return Err(format!("protected path: {}", p.display()));
        }
        for prefix in &self.protected_paths {
            if p == prefix || is_under_path(p, prefix) {
                if self.user_dir_prefixes.contains(prefix) && self.under_allowed_path(p) {
                    continue;
                }
                return Err(format!("protected subtree: {}", prefix.display()));
            }
        }
        // deny glob 命中是极少数分支：只有确实存在 deny_patterns 时才付
        // `to_string_lossy` 的代价。
        if !self.deny_patterns.is_empty() {
            let s = p.to_string_lossy();
            let base = p
                .file_name()
                .map(|name| name.to_string_lossy())
                .unwrap_or_default();
            for compiled in &self.deny_patterns {
                if compiled.matches(&s, p, &base) {
                    return Err(format!("denied by policy: {}", compiled.raw));
                }
            }
        }
        if !self.allow_symlinks && is_symlink {
            return Err(format!("symlink refused: {}", p.display()));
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

    /// 判定不依赖大小写：原实现用 `to_lowercase()`，改为无分配的
    /// `eq_ignore_ascii_case` 后必须保持同样的宽严度。
    #[test]
    fn protected_names_and_extensions_ignore_ascii_case() {
        let p = policy();
        for name in [
            "/tmp/x/CREDENTIALS.JSON",
            "/tmp/x/Credentials.Json",
            "/tmp/x/.ENV",
            "/tmp/x/Id_RSA",
        ] {
            assert_eq!(
                p.judge(Path::new(name), None).0,
                Verdict::Denied,
                "protected name must deny regardless of case: {name}"
            );
        }
        for name in ["/tmp/x/model.GGUF", "/tmp/x/model.SafeTensors"] {
            assert_eq!(
                p.judge(Path::new(name), None).0,
                Verdict::Denied,
                "protected extension must deny regardless of case: {name}"
            );
        }
        // 未受保护的扩展名不得因大小写比较而误伤。
        assert_eq!(p.judge(Path::new("/tmp/x/cache.DB"), None).0, Verdict::Ok);
        assert_eq!(p.judge(Path::new("/tmp/x/notes.TXT"), None).0, Verdict::Ok);
    }

    /// 无扩展名、点开头文件、以及非 ASCII 名称都不能误判为受保护扩展名。
    #[test]
    fn unprotected_shapes_stay_ok() {
        let p = policy();
        for name in [
            "/tmp/x/noext",
            "/tmp/x/.hidden",
            "/tmp/x/归档.json.bak",
            "/tmp/x/模型.bin",
            "/tmp/x/trailing.",
        ] {
            assert_eq!(
                p.judge(Path::new(name), None).0,
                Verdict::Ok,
                "unexpected denial for {name}"
            );
        }
    }

    /// `check_with_file_type` 必须与 `check` 给出同样的结论，
    /// 只是省掉一次 `symlink_metadata`。
    #[test]
    fn check_with_file_type_matches_check() {
        let p = policy();
        for path in [
            "/tmp/cachepal-test-home/.ssh/id_rsa",
            "/tmp/cachepal-test-home/Library/Mail/x",
            "/tmp/cachepal-test-home/Library/Caches/x",
            "/tmp/cachepal-test-home/Downloads/a",
        ] {
            let via_stat = p.check(Path::new(path));
            let via_file_type = p.check_with_file_type(Path::new(path), false);
            assert_eq!(
                via_stat.is_err(),
                via_file_type.is_err(),
                "verdict must match for {path}"
            );
        }
        // 显式声明为 symlink 时必须被拒（allow_symlinks=false）。
        assert!(
            p.check_with_file_type(Path::new("/tmp/cachepal-test-home/Library/Caches/x"), true)
                .is_err()
        );
    }

    /// `judge_detailed` 与 `judge` 判定一致，且只在 Denied 时带出文件名。
    #[test]
    fn judge_detailed_agrees_with_judge() {
        let p = policy();
        let (v, detail) = p.judge_detailed(Path::new("/tmp/x/credentials.json"), None);
        assert_eq!(v, Verdict::Denied);
        assert!(detail.contains("credentials.json"), "detail was {detail}");

        let (v, detail) = p.judge_detailed(Path::new("/tmp/x/cache.db"), None);
        assert_eq!(v, Verdict::Ok);
        assert_eq!(detail, "");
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

//! 声明式清理规则：描述 WHAT to clean；clean 提供 HOW。
//! 语义逐项对齐 Go internal/core/rule。

use serde::{Deserialize, Serialize};
use std::path::Path;

/// 删除风险等级。这是引擎中最重要的语义：唯一决定候选项是否默认勾选、仅提供、或结构性禁止。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// 配置/凭据/正在使用的版本。永不作为候选项；UI 锁定。
    #[default]
    Protected,
    /// 会话历史、本地模型、VM 镜像。提供但绝不默认勾选；24h 内修改额外保护。
    Sensitive,
    /// 可廉价再生或重下（提示历史、文件快照、生成图）。提供，不默认。
    Regret,
    /// 日志、旧版本、临时文件。提供，不默认。
    Confirm,
    /// 纯缓存，自动重建。默认勾选。
    Safe,
    /// 看起来 AI 相关但未命中规则。列出体积，不可选。
    Unknown,
    /// 模型权重/共享 blob 层。默认不可选，需二次确认。
    MeasureOnly,
}

impl Risk {
    /// protected / unknown 结构性不可选——领域层强制，UI/CLI 无法解锁。
    pub fn selectable(self) -> bool {
        !matches!(self, Self::Protected | Self::Unknown)
    }

    /// measure_only 需独立二次确认。
    pub fn needs_second_confirm(self) -> bool {
        self == Self::MeasureOnly
    }

    /// 只有 safe 默认勾选。
    pub fn default_selected(self) -> bool {
        self == Self::Safe
    }

    /// 保护强度，数值越大越不可删。外来规则不得降级内置规则。
    pub fn rank(self) -> u8 {
        match self {
            Self::Protected => 6,
            Self::Sensitive => 5,
            Self::Regret => 4,
            Self::MeasureOnly => 3,
            Self::Confirm => 2,
            Self::Unknown => 1,
            Self::Safe => 0,
        }
    }

    pub fn weaker_than(self, other: Self) -> bool {
        self.rank() < other.rank()
    }

    pub fn allows_command(self) -> bool {
        !matches!(self, Self::Protected | Self::Unknown | Self::MeasureOnly)
    }
}

/// 数据类型轴：中性，不携带风险含义。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// 规则未声明 kind（仅在解析期出现；对外一律走 effective_kind）。
    #[default]
    Unset,
    Cache,
    Session,
    Plugin,
    Skill,
    Mcp,
    Codegraph,
    #[serde(rename = "depcache")]
    DepCache,
    Log,
    Temp,
    Worktree,
    Model,
    Config,
    #[serde(rename = "credential")]
    Cred,
    Snapshot,
    Version,
    Other,
}

impl Kind {
    /// 兼容旧 TOML 的 data_type 键。
    pub fn parse_legacy(s: &str) -> Option<Self> {
        match s {
            // 旧 data_type="cache" 对应 Go 版的 KindDepCache（依赖缓存），
            // 不是显式的 kind="cache"。
            "cache" => Some(Self::DepCache),
            "session" => Some(Self::Session),
            "plugin" => Some(Self::Plugin),
            "skill" => Some(Self::Skill),
            "mcp" => Some(Self::Mcp),
            "codegraph" => Some(Self::Codegraph),
            "depcache" | "dependency_cache" => Some(Self::DepCache),
            "log" => Some(Self::Log),
            "temp" => Some(Self::Temp),
            "worktree" => Some(Self::Worktree),
            "model" => Some(Self::Model),
            "config" => Some(Self::Config),
            "credential" | "cred" => Some(Self::Cred),
            "snapshot" => Some(Self::Snapshot),
            "version" => Some(Self::Version),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

/// 路径删除语义。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathMode {
    /// 清空目录内容、保留目录本身（默认）。
    #[default]
    Contents,
    /// 删除整个目录/文件。
    Whole,
    /// glob 命中项逐个删除。
    Glob,
}

/// 一条规则。字段与 Go internal/core/rule/rule.go 对齐。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub risk: Risk,
    #[serde(default)]
    pub regenerable: bool,
    #[serde(default)]
    pub platforms: Vec<String>,
    /// 规则类型；未声明时保持 `Other`，由 legacy `data_type` 推导
    /// （对齐 Go 版 EffectiveKind：只有 kind 缺省时才回退）。
    #[serde(default = "default_rule_kind")]
    pub kind: Kind,
    /// 兼容 pre-existing `data_type` 键。
    #[serde(default, rename = "data_type")]
    pub legacy_data_type: String,
    #[serde(default)]
    pub impact: String,
    #[serde(default)]
    pub apps: Vec<String>,
    #[serde(default)]
    pub min_mb: i64,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub vendor: String,
    #[serde(default)]
    pub mode: Option<PathMode>,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub command: Vec<String>,
    #[serde(default)]
    pub guide: Vec<String>,
    #[serde(default)]
    pub needs_opt_in: bool,
    #[serde(default)]
    pub min_age_days: i64,
    #[serde(default)]
    pub cohort_with: Vec<String>,
    #[serde(default)]
    pub no_path_delete: bool,
    #[serde(default)]
    pub impact_warning: String,
    #[serde(default)]
    pub impact_confirm_required: bool,
    #[serde(default)]
    pub rebuild_cost: String,
    #[serde(default)]
    pub rebuild_cost_note: String,
    #[serde(default)]
    pub requires_network: bool,
    #[serde(default)]
    pub shared: bool,
    #[serde(default)]
    pub affects_login_state: bool,
    #[serde(default)]
    pub post_clean_hint: String,
    #[serde(default)]
    pub default_selected: Option<bool>,
    #[serde(default)]
    pub hook: String,
    #[serde(default)]
    pub discover_roots: Vec<String>,
    #[serde(default)]
    pub discover_marker: String,
    #[serde(default)]
    pub discover_subdir: String,
    #[serde(default)]
    pub discover_depth: i64,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            risk: Risk::Safe,
            regenerable: false,
            platforms: vec![],
            kind: Kind::Other,
            legacy_data_type: String::new(),
            impact: String::new(),
            apps: vec![],
            min_mb: 0,
            category: String::new(),
            vendor: String::new(),
            mode: None,
            paths: vec![],
            exclude: vec![],
            command: vec![],
            guide: vec![],
            needs_opt_in: false,
            min_age_days: 0,
            cohort_with: vec![],
            no_path_delete: false,
            impact_warning: String::new(),
            impact_confirm_required: false,
            rebuild_cost: String::new(),
            rebuild_cost_note: String::new(),
            requires_network: false,
            shared: false,
            affects_login_state: false,
            post_clean_hint: String::new(),
            default_selected: None,
            hook: String::new(),
            discover_roots: vec![],
            discover_marker: String::new(),
            discover_subdir: String::new(),
            discover_depth: 0,
        }
    }
}

impl Rule {
    pub fn effective_kind(&self) -> Kind {
        match self.kind {
            Kind::Unset => Kind::parse_legacy(&self.legacy_data_type).unwrap_or(Kind::Other),
            other => other,
        }
    }

    pub fn effective_mode(&self) -> PathMode {
        self.mode.unwrap_or(PathMode::Contents)
    }

    pub fn is_command_based(&self) -> bool {
        !self.command.is_empty()
    }

    pub fn is_discovered(&self) -> bool {
        !self.discover_roots.is_empty()
            || !self.discover_marker.is_empty()
            || !self.discover_subdir.is_empty()
    }

    pub fn selected_by_default(&self) -> bool {
        self.default_selected
            .unwrap_or_else(|| self.risk.default_selected())
    }

    /// 规则是否适用于当前平台。Go 用 runtime.GOOS（darwin），Rust 用 std::env::consts::OS（macos），
    /// 这里做别名归一，避免 macOS 上所有 darwin 规则被跳过。
    pub fn applies_to(&self, platform: &str) -> bool {
        let lowered = platform.to_ascii_lowercase();
        let canonical = match lowered.as_str() {
            "macos" => "darwin",
            other => other,
        };
        self.platforms.is_empty()
            || self
                .platforms
                .iter()
                .any(|p| p.eq_ignore_ascii_case(canonical))
    }
}

/// 通用缓存根：目录下的一切都视为候选，超过阈值才推荐。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenericCacheRoot {
    pub root: String,
    #[serde(default)]
    pub min_mb: i64,
    #[serde(default)]
    pub risk: Option<Risk>,
    #[serde(default)]
    pub impact: String,
    #[serde(default)]
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LargeScan {
    #[serde(default)]
    pub file_min_mb: i64,
    #[serde(default)]
    pub dir_min_mb: i64,
    #[serde(default)]
    pub dir_roots: Vec<String>,
    #[serde(default)]
    pub dir_depth: i64,
    #[serde(default)]
    pub exclude_under: Vec<String>,
}

/// 规则全集 + 全局安全与扫描配置。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Registry {
    #[serde(default = "default_version")]
    pub version: i32,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub protected: Vec<String>,
    #[serde(default)]
    pub protected_paths: Vec<String>,
    #[serde(default)]
    pub deny_globs: Vec<String>,
    #[serde(default)]
    pub generic: Vec<GenericCacheRoot>,
    #[serde(default)]
    pub large_scan: LargeScan,
}

fn default_version() -> i32 {
    1
}

/// 规则未声明 kind 时的占位值：表示「未声明」，由 data_type 推导。
fn default_rule_kind() -> Kind {
    Kind::Unset
}

impl Registry {
    /// 解析 TOML 并补全可安全推断的默认值（对齐 Go Normalize）。
    pub fn normalize(data: &str) -> CoreParseResult<Self> {
        let mut reg: Self = toml::from_str(data).map_err(|e| e.to_string())?;
        if reg.version < 1 {
            reg.version = 1;
        }
        for rule in &mut reg.rules {
            // 纯路径规则省略 mode 时补成 contents。
            if !rule.paths.is_empty() && !rule.is_command_based() && rule.mode.is_none() {
                rule.mode = Some(PathMode::Contents);
            }
            if rule.kind == Kind::Unset
                && !rule.legacy_data_type.is_empty()
                && let Some(k) = Kind::parse_legacy(&rule.legacy_data_type)
            {
                rule.kind = k;
            }
        }
        Ok(reg)
    }

    pub fn find_rule(&self, id: &str) -> Option<&Rule> {
        self.rules.iter().find(|r| r.id == id)
    }

    pub fn deny_globs(&self) -> &[String] {
        &self.deny_globs
    }

    /// 按 ID 合并外来规则包，但绝不降级内置风险；外来只能持平或加强。
    pub fn merge_from(&mut self, other: &Registry) {
        let _ = self.merge_into(other, MergeOptions::default());
    }

    pub fn merge_into(&mut self, other: &Registry, options: MergeOptions) -> Vec<MergeWarning> {
        let mut warnings = Vec::new();
        let mut positions = self
            .rules
            .iter()
            .enumerate()
            .map(|(i, r)| (r.id.clone(), i))
            .collect::<std::collections::HashMap<_, _>>();
        for incoming in &other.rules {
            if let Some(&index) = positions.get(&incoming.id) {
                if !options.allow_override {
                    continue;
                }
                let existing = &self.rules[index];
                if incoming.risk.weaker_than(existing.risk)
                    || incoming.risk == existing.risk && incoming.risk != existing.risk
                {
                    warnings.push(MergeWarning::risk_downgrade(
                        &incoming.id,
                        existing.risk,
                        incoming.risk,
                    ));
                    continue;
                }
                if existing.no_path_delete && !incoming.no_path_delete {
                    warnings.push(MergeWarning {
                        rule_id: incoming.id.clone(),
                        message: format!(
                            "规则 {} 试图取消系统级禁删约束，已忽略该覆盖",
                            incoming.id
                        ),
                    });
                    continue;
                }
                let mut replacement = incoming.clone();
                replacement.no_path_delete |= existing.no_path_delete;
                self.rules[index] = replacement;
            } else {
                positions.insert(incoming.id.clone(), self.rules.len());
                self.rules.push(incoming.clone());
            }
        }
        self.merge_unique(&other.protected, false);
        self.merge_unique(&other.protected_paths, true);
        self.merge_generic(&other.generic);
        if other.version > 0 {
            self.version = other.version;
        }
        if other.large_scan.file_min_mb > 0
            || other.large_scan.dir_min_mb > 0
            || !other.large_scan.dir_roots.is_empty()
        {
            self.large_scan = other.large_scan.clone();
        }
        warnings
    }

    fn merge_unique(&mut self, paths: &[String], protected_paths: bool) {
        let target = if protected_paths {
            &mut self.protected_paths
        } else {
            &mut self.protected
        };
        let mut seen = target
            .iter()
            .cloned()
            .collect::<std::collections::HashSet<_>>();
        for p in paths {
            if seen.insert(p.clone()) {
                target.push(p.clone());
            }
        }
    }

    fn merge_generic(&mut self, roots: &[GenericCacheRoot]) {
        let mut seen = self
            .generic
            .iter()
            .map(|g| g.root.clone())
            .collect::<std::collections::HashSet<_>>();
        for root in roots {
            if seen.insert(root.root.clone()) {
                self.generic.push(root.clone());
            }
        }
    }

    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if self.version < 1 {
            errors.push(ValidationError::registry("version", "must be >= 1"));
        }
        let mut seen = std::collections::HashSet::new();
        for rule in &self.rules {
            if rule.id.trim().is_empty() {
                errors.push(ValidationError::rule("", "id", "is required"));
            } else if !seen.insert(rule.id.clone()) {
                errors.push(ValidationError::rule(&rule.id, "id", "is duplicated"));
            }
            if rule.name.trim().is_empty() {
                errors.push(ValidationError::rule(&rule.id, "name", "is required"));
            }
            let has_paths = !rule.paths.is_empty();
            let has_command = rule.is_command_based();
            let discovered = rule.is_discovered();
            if !has_paths && !has_command && !discovered {
                errors.push(ValidationError::rule(
                    &rule.id,
                    "paths/command",
                    "at least one is required",
                ));
            }
            if discovered {
                if rule.discover_roots.is_empty()
                    || rule.discover_marker.trim().is_empty()
                    || rule.discover_subdir.trim().is_empty()
                {
                    errors.push(ValidationError::rule(
                        &rule.id,
                        "discover",
                        "requires discover_roots, discover_marker and discover_subdir",
                    ));
                }
                if has_paths || has_command {
                    errors.push(ValidationError::rule(
                        &rule.id,
                        "discover",
                        "cannot be combined with paths or command",
                    ));
                }
            }
            if (has_paths || discovered) && !has_command && rule.mode.is_none() {
                errors.push(ValidationError::rule(
                    &rule.id,
                    "mode",
                    "is required for path-based rules",
                ));
            }
            if has_command && !rule.risk.allows_command() {
                errors.push(ValidationError::rule(
                    &rule.id,
                    "command",
                    &format!("{:?}-risk rules cannot run commands", rule.risk),
                ));
            }
            for arg in rule.command.iter().chain(rule.guide.iter()) {
                if !safe_argv(arg) {
                    errors.push(ValidationError::rule(
                        &rule.id,
                        "command",
                        &format!("element {arg:?} contains shell metacharacters"),
                    ));
                }
            }
            if rule.no_path_delete && (rule.risk != Risk::MeasureOnly || rule.guide.is_empty()) {
                errors.push(ValidationError::rule(
                    &rule.id,
                    "no_path_delete",
                    "requires measure_only risk and a non-empty guide",
                ));
            }
            if rule.min_mb < 0 || rule.min_age_days < 0 {
                errors.push(ValidationError::rule(
                    &rule.id,
                    "threshold",
                    "must be non-negative",
                ));
            }
        }
        errors
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    pub rule_id: String,
    pub field: String,
    pub message: String,
}
impl ValidationError {
    fn registry(field: &str, message: &str) -> Self {
        Self {
            rule_id: String::new(),
            field: field.into(),
            message: message.into(),
        }
    }
    fn rule(id: &str, field: &str, message: &str) -> Self {
        Self {
            rule_id: id.into(),
            field: field.into(),
            message: message.into(),
        }
    }
}
impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.rule_id.is_empty() {
            write!(f, "registry: {} {}", self.field, self.message)
        } else {
            write!(
                f,
                "rule {:?}: {} {}",
                self.rule_id, self.field, self.message
            )
        }
    }
}
impl std::error::Error for ValidationError {}

#[derive(Debug, Clone, Copy, Default)]
pub struct MergeOptions {
    pub allow_override: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeWarning {
    pub rule_id: String,
    pub message: String,
}
impl MergeWarning {
    fn risk_downgrade(id: &str, old: Risk, new: Risk) -> Self {
        Self {
            rule_id: id.into(),
            message: format!("规则 {id} 试图把风险从 {old:?} 降级为 {new:?}，已忽略该覆盖"),
        }
    }
}
impl std::fmt::Display for MergeWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
fn safe_argv(value: &str) -> bool {
    !value.is_empty()
        && !value
            .chars()
            .any(|c| ";&|`$()<>\\\"' *[]{}!#\n\r".contains(c))
}

pub type CoreParseResult<T> = Result<T, String>;

/// 加载内置规则：40 个 TOML 合并成单一 Registry。
pub fn builtin_registry() -> Registry {
    let mut reg = Registry::default();
    // include_str! 把规则编译进二进制，避免运行时依赖源文件路径。
    const FILES: &[&str] = &[
        include_str!("../../rules/_shared.toml"),
        include_str!("../../rules/agent_deep.toml"),
        include_str!("../../rules/agent_residue.toml"),
        include_str!("../../rules/agents.toml"),
        include_str!("../../rules/browsers.toml"),
        include_str!("../../rules/bun.toml"),
        include_str!("../../rules/cocoapods.toml"),
        include_str!("../../rules/composer_nuget.toml"),
        include_str!("../../rules/cursor.toml"),
        include_str!("../../rules/dock.toml"),
        include_str!("../../rules/game.toml"),
        include_str!("../../rules/general_cleanup.toml"),
        include_str!("../../rules/generic.toml"),
        include_str!("../../rules/go.toml"),
        include_str!("../../rules/go_modcache.toml"),
        include_str!("../../rules/homebrew.toml"),
        include_str!("../../rules/huggingface.toml"),
        include_str!("../../rules/installers.toml"),
        include_str!("../../rules/jetbrains.toml"),
        include_str!("../../rules/jetbrains_unix.toml"),
        include_str!("../../rules/jvm.toml"),
        include_str!("../../rules/linux_system.toml"),
        include_str!("../../rules/local_models.toml"),
        include_str!("../../rules/npm.toml"),
        include_str!("../../rules/npm_npx.toml"),
        include_str!("../../rules/office.toml"),
        include_str!("../../rules/pip.toml"),
        include_str!("../../rules/pnpm.toml"),
        include_str!("../../rules/project_caches.toml"),
        include_str!("../../rules/python_poetry.toml"),
        include_str!("../../rules/rust.toml"),
        include_str!("../../rules/rust_target.toml"),
        include_str!("../../rules/sccache.toml"),
        include_str!("../../rules/social.toml"),
        include_str!("../../rules/system.toml"),
        include_str!("../../rules/uv.toml"),
        include_str!("../../rules/vscode.toml"),
        include_str!("../../rules/vscode_darwin.toml"),
        include_str!("../../rules/xcode.toml"),
        include_str!("../../rules/yarn.toml"),
    ];
    for data in FILES {
        match Registry::normalize(data) {
            Ok(part) => reg.merge_from(&part),
            Err(err) => {
                eprintln!("[cachepal-core] skip invalid builtin rule file: {err}");
            }
        }
    }
    reg
}

/// 从任意 TOML 文件加载规则（自定义规则 / 规则包）。
pub fn load_registry_file(path: &Path) -> CoreParseResult<Registry> {
    let data = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let reg = Registry::normalize(&data)?;
    let errors = reg.validate();
    if !errors.is_empty() {
        return Err(errors
            .into_iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; "));
    }
    Ok(reg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risk_semantics_match_go() {
        assert!(!Risk::Protected.selectable());
        assert!(!Risk::Unknown.selectable());
        assert!(Risk::MeasureOnly.selectable());
        assert!(Risk::MeasureOnly.needs_second_confirm());
        assert!(!Risk::Safe.needs_second_confirm());
        assert!(Risk::Safe.default_selected());
        assert!(!Risk::Sensitive.default_selected());
        assert!(Risk::Sensitive.weaker_than(Risk::Protected));
    }

    #[test]
    fn builtin_registry_has_rules() {
        let reg = builtin_registry();
        assert!(reg.rules.len() > 50, "内置规则数: {}", reg.rules.len());
        assert!(!reg.protected.is_empty());
    }

    #[test]
    fn merge_never_downgrades_builtin_risk() {
        let mut reg = Registry::default();
        reg.rules.push(Rule {
            id: "x".into(),
            name: "x".into(),
            risk: Risk::Sensitive,
            ..empty_rule()
        });
        let mut incoming = Registry::default();
        incoming.rules.push(Rule {
            id: "x".into(),
            name: "x".into(),
            risk: Risk::Safe,
            ..empty_rule()
        });
        reg.merge_from(&incoming);
        assert_eq!(reg.rules[0].risk, Risk::Sensitive);
    }

    pub(crate) fn empty_rule() -> Rule {
        Rule {
            id: String::new(),
            name: String::new(),
            risk: Risk::Safe,
            regenerable: false,
            platforms: vec![],
            kind: Kind::Other,
            legacy_data_type: String::new(),
            impact: String::new(),
            apps: vec![],
            min_mb: 0,
            category: String::new(),
            vendor: String::new(),
            mode: None,
            paths: vec![],
            exclude: vec![],
            command: vec![],
            guide: vec![],
            needs_opt_in: false,
            min_age_days: 0,
            cohort_with: vec![],
            no_path_delete: false,
            impact_warning: String::new(),
            impact_confirm_required: false,
            rebuild_cost: String::new(),
            rebuild_cost_note: String::new(),
            requires_network: false,
            shared: false,
            affects_login_state: false,
            post_clean_hint: String::new(),
            default_selected: None,
            hook: String::new(),
            discover_roots: vec![],
            discover_marker: String::new(),
            discover_subdir: String::new(),
            discover_depth: 0,
        }
    }
}

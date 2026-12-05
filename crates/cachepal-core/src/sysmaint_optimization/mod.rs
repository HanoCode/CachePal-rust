//! 系统偏好设置：只读扫描与受控变更。
//!
//! 目录与平台取值位置由生成文件承载（`data.rs`），风险语义只在此定义。
//! macOS 通过 `defaults` 读写偏好；其它平台只读或明确不可用。

mod data;

pub use data::{darwin_settings, definitions, focused_extras, smart_baseline};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    #[default]
    Performance,
    Productivity,
    Privacy,
    Storage,
    Appearance,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    #[default]
    Standard,
    Caution,
    High,
}

/// 变更目标：optimized 写推荐值，default 写回出厂默认。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Optimized,
    Default,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    pub id: String,
    pub category: Category,
    pub risk: Risk,
    pub name: String,
    pub description: String,
    #[serde(rename = "requiresRestart")]
    pub requires_restart: bool,
    #[serde(rename = "requiresElevation")]
    pub requires_elevation: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub category: Category,
    pub risk: Risk,
    pub name: String,
    pub description: String,
    pub optimized: bool,
    pub available: bool,
    #[serde(rename = "requiresRestart")]
    pub requires_restart: bool,
    #[serde(rename = "requiresElevation")]
    pub requires_elevation: bool,
}

/// 偏好值：None 表示键未写入用户域，使用系统默认值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Text(String),
}

impl Value {
    pub fn equal(&self, other: &Value) -> bool {
        self == other
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Bool,
    Int,
    Text,
}

/// 一个设置的取值位置与关键值。
#[derive(Debug, Clone)]
pub struct SettingSpec {
    pub domain: String,
    pub key: String,
    pub kind: ValueKind,
    /// 出厂默认；键缺失时的生效值。
    pub default_value: Option<Value>,
    /// 表示「已优化」的推荐值。
    pub recommended: Option<Value>,
    /// 关闭已优化设置时写回的显式值（None 表示删除键）。
    pub disabled: Option<Value>,
}

/// 系统优化方案：unchanged 保持现状，smart 为智能推荐基线，
/// performance / privacy 为聚焦方案。manual 仅供前端表示，不经后端下发。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Unchanged,
    Smart,
    Performance,
    Privacy,
}

impl Preset {
    pub fn name(&self) -> &'static str {
        match self {
            Preset::Unchanged => "unchanged",
            Preset::Smart => "smart",
            Preset::Performance => "performance",
            Preset::Privacy => "privacy",
        }
    }
}

/// 判断 mode 是否为可下发的方案值。
pub fn is_preset(mode: &str) -> bool {
    matches!(mode, "unchanged" | "smart" | "performance" | "privacy")
}

/// 返回切换到方案后的期望状态：已优化项 ∪ 方案推荐项。
/// 预设只增不减；不可用项与高风险项永不自动选入。
pub fn preset_draft(items: &[Item], mode: Preset) -> Vec<String> {
    items
        .iter()
        .filter(|i| i.available && (i.optimized || preset_selects(i, mode)))
        .map(|i| i.id.clone())
        .collect()
}

/// 判断方案是否推荐启用尚未优化的项。
pub fn preset_selects(item: &Item, mode: Preset) -> bool {
    if item.risk == Risk::High {
        return false;
    }
    match mode {
        Preset::Smart => smart_baseline().contains(&item.id.as_str()),
        Preset::Performance => {
            item.category == Category::Performance
                || focused_extras("performance").contains(&item.id.as_str())
        }
        Preset::Privacy => {
            item.category == Category::Privacy
                || focused_extras("privacy").contains(&item.id.as_str())
        }
        Preset::Unchanged => false,
    }
}

/// 当前平台的稳定标识。
pub fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

/// 只读扫描：按目录顺序返回设置项及其当前状态。
pub fn scan() -> Vec<Item> {
    scan_with(&crate::scan::CancelToken::default(), None)
}

/// 可取消版本：每个设置项检查取消并报告进度。
pub fn scan_with(
    cancel: &crate::scan::CancelToken,
    progress: Option<&dyn Fn(usize, usize, &str)>,
) -> Vec<Item> {
    let defs = definitions();
    let total = defs.len();
    let mut out = Vec::new();
    for (index, def) in defs.into_iter().enumerate() {
        if cancel.is_cancelled() {
            return Vec::new();
        }
        if let Some(report) = progress {
            report(index, total, &def.name);
        }
        let mut item = Item {
            id: def.id.clone(),
            category: def.category,
            risk: def.risk,
            name: def.name.clone(),
            description: def.description.clone(),
            optimized: false,
            available: false,
            requires_restart: def.requires_restart,
            requires_elevation: def.requires_elevation,
        };
        #[cfg(target_os = "macos")]
        {
            let specs = darwin_settings();
            if let Some((_, spec)) = specs.iter().find(|(id, _)| *id == def.id) {
                item.available = true;
                if let Some(observed) = read_value(spec) {
                    let effective = observed.or_else(|| spec.default_value.clone());
                    if let Some(effective) = effective {
                        item.optimized = spec
                            .recommended
                            .as_ref()
                            .map(|r| r.equal(&effective))
                            .unwrap_or(false);
                    }
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = &mut item;
        }
        out.push(item);
    }
    if let Some(report) = progress {
        report(total, total, "完成");
    }
    out
}

/// 应用一次变更；optimized 写推荐值，default 写回显式出厂默认。
pub fn apply(id: &str, target: Target) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let specs = darwin_settings();
        let (_, spec) = specs
            .iter()
            .find(|(sid, _)| *sid == id)
            .ok_or_else(|| format!("unsupported setting: {id}"))?;
        let value = if target == Target::Default {
            spec.disabled.clone().or_else(|| spec.default_value.clone())
        } else {
            spec.recommended.clone()
        };
        write_value(spec, value.as_ref()).map_err(|e| format!("apply {id}: {e}"))?;
        refresh(id);
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (id, target);
        Err("system optimization is unavailable on this platform".into())
    }
}

/// 只对立即生效且无副作用的设置重启对应组件。
#[cfg(target_os = "macos")]
fn refresh(id: &str) {
    if id == "finder.show-hidden-files" {
        let _ = std::process::Command::new("/usr/bin/killall")
            .arg("Finder")
            .status();
    }
}

/// 读取当前偏好值；键未写入用户域时返回 None（不是错误）。
#[cfg(target_os = "macos")]
fn read_value(spec: &SettingSpec) -> Option<Option<Value>> {
    let out = std::process::Command::new("/usr/bin/defaults")
        .arg("read")
        .arg(&spec.domain)
        .arg(&spec.key)
        .output()
        .ok()?;
    if !out.status.success() {
        return Some(None);
    }
    let value = String::from_utf8_lossy(&out.stdout).trim().to_string();
    match spec.kind {
        ValueKind::Bool => {
            if value == "1"
                || value.eq_ignore_ascii_case("true")
                || value.eq_ignore_ascii_case("yes")
            {
                Some(Some(Value::Bool(true)))
            } else if value == "0"
                || value.eq_ignore_ascii_case("false")
                || value.eq_ignore_ascii_case("no")
            {
                Some(Some(Value::Bool(false)))
            } else {
                None
            }
        }
        ValueKind::Int => value.parse::<i64>().ok().map(|n| Some(Value::Int(n))),
        ValueKind::Text => Some(Some(Value::Text(value))),
    }
}

/// 写入偏好值；None 表示删除键。
#[cfg(target_os = "macos")]
fn write_value(spec: &SettingSpec, value: Option<&Value>) -> Result<(), String> {
    let mut cmd = std::process::Command::new("/usr/bin/defaults");
    match value {
        None => {
            cmd.arg("delete").arg(&spec.domain).arg(&spec.key);
        }
        Some(v) => {
            cmd.arg("write").arg(&spec.domain).arg(&spec.key);
            match v {
                Value::Bool(b) => {
                    cmd.arg("-bool");
                    cmd.arg(if *b { "true" } else { "false" });
                }
                Value::Int(i) => {
                    cmd.arg("-int");
                    cmd.arg(i.to_string());
                }
                Value::Text(t) => {
                    cmd.arg("-string");
                    cmd.arg(t);
                }
            }
        }
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let text = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        // defaults delete 在键不存在时返回非零，但这正是期望的默认状态。
        if value.is_none() && text.to_lowercase().contains("does not exist") {
            return Ok(());
        }
        return Err(text.trim().to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definitions_are_complete_and_unique() {
        let defs = definitions();
        assert!(defs.len() >= 70, "{}", defs.len());
        let mut ids: Vec<&str> = defs.iter().map(|d| d.id.as_str()).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(before, ids.len(), "定义 ID 必须唯一");
        assert!(
            defs.iter()
                .all(|d| !d.name.is_empty() && !d.description.is_empty())
        );
    }

    #[test]
    fn every_definition_has_a_darwin_setting() {
        let defs = definitions();
        let specs = darwin_settings();
        for d in &defs {
            assert!(
                specs.iter().any(|(sid, _)| *sid == d.id),
                "{} 缺少取值位置",
                d.id
            );
        }
    }

    #[test]
    fn preset_draft_only_adds_and_skips_high_risk() {
        let items = vec![
            Item {
                id: "finder.show-extensions".into(),
                category: Category::Productivity,
                risk: Risk::Standard,
                optimized: false,
                available: true,
                ..Item::default()
            },
            Item {
                id: "some.high.risk".into(),
                category: Category::Privacy,
                risk: Risk::High,
                optimized: false,
                available: true,
                ..Item::default()
            },
            Item {
                id: "unavailable.one".into(),
                category: Category::Privacy,
                risk: Risk::Standard,
                optimized: false,
                available: false,
                ..Item::default()
            },
        ];
        let draft = preset_draft(&items, Preset::Smart);
        assert!(draft.contains(&"finder.show-extensions".to_string()));
        assert!(!draft.contains(&"some.high.risk".to_string()));
        assert!(!draft.contains(&"unavailable.one".to_string()));
        // 聚焦方案按分类选入。
        let perf = preset_draft(&items, Preset::Performance);
        assert!(!perf.contains(&"finder.show-extensions".to_string()));
        assert!(is_preset("smart") && is_preset("performance") && is_preset("privacy"));
        assert!(!is_preset("manual"));
    }

    #[test]
    fn scan_returns_every_definition() {
        let items = scan();
        assert_eq!(items.len(), definitions().len());
    }
}

//! 启动项分析：元数据输入、五段输出（作用/开启影响/关闭影响/开机影响/建议）。
//! 输出可建议保留或禁用，但绝不允许命令、路径或精确耗时。

use super::client::{AiClient, ask_text};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// 输出把建议变成可执行指令的模式；任一命中即丢弃整条 AI 回复。
pub const STARTUP_COMMAND_PHRASES: &[&str] = &[
    "sudo",
    "rm -",
    "kill ",
    "killall",
    "launchctl",
    "systemctl",
    "终端执行",
    "命令行",
    "运行命令",
    "执行以下",
    "打开终端",
    "删除文件",
    "卸载程序",
    "输入命令",
];

/// 发给模型的唯一数据：不含完整路径、命令行、参数或文件内容。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupItemMeta {
    pub name: String,
    pub kind: String,
    /// user | system
    pub source: String,
    #[serde(rename = "appSystem")]
    pub app_system: bool,
    #[serde(rename = "canToggle")]
    pub can_toggle: bool,
    #[serde(rename = "runAtLoad")]
    pub run_at_load: bool,
    pub loaded: bool,
    pub disabled: bool,
    /// 启发式：已知资源占用重的守护进程。
    pub heavy: bool,
}

/// UI 展示的五段启动项分析。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupExplanation {
    pub function: String,
    #[serde(rename = "enableEffect")]
    pub enable_effect: String,
    #[serde(rename = "disableEffect")]
    pub disable_effect: String,
    #[serde(rename = "bootImpact")]
    pub boot_impact: String,
    pub advice: String,
    /// rule | ai
    pub source: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupOverviewContext {
    pub total: i64,
    pub enabled: i64,
    #[serde(rename = "userLevel")]
    pub user_level: i64,
    #[serde(rename = "systemLevel")]
    pub system_level: i64,
    pub toggleable: i64,
    #[serde(rename = "heavyCount")]
    pub heavy_count: i64,
    #[serde(default, rename = "heavyNames")]
    pub heavy_names: String,
}

fn contains_startup_command(text_lower: &str) -> bool {
    STARTUP_COMMAND_PHRASES
        .iter()
        .any(|p| text_lower.contains(p))
}

/// AI 输出闸门：五字段齐全、限长、无命令类措辞。允许「建议禁用/保留」。
pub fn validate_startup_explanation(e: &StartupExplanation) -> bool {
    let fields = [
        (&e.function, 100usize),
        (&e.enable_effect, 100),
        (&e.disable_effect, 100),
        (&e.boot_impact, 100),
        (&e.advice, 100),
    ];
    for (text, max) in fields {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > max {
            return false;
        }
        if contains_startup_command(&text.to_lowercase()) {
            return false;
        }
    }
    true
}

/// 页面级文本闸门：非空、限长、无命令类措辞。
pub fn validate_startup_overview(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() || s.chars().count() > 320 {
        return false;
    }
    !contains_startup_command(&s.to_lowercase())
}

fn startup_item_prompt(m: &StartupItemMeta) -> String {
    let mut b = String::new();
    b.push_str("你是 CachePal 的启动项解释助手。只依据下列元数据输出 JSON，字段：function（作用）、enableEffect（开启后的影响）、disableEffect（关闭后的影响）、bootImpact（对开机速度的定性判断）、advice（建议禁用或保留，并给一句理由）。\n");
    b.push_str("每个字段不超过 60 个汉字。禁止输出命令、路径、参数或操作步骤；禁止编造精确耗时数字；不确定时明确写「无法从元数据判断」。\n");
    b.push_str("macOS 不提供单个启动项的实测耗时，bootImpact 只能说「可能拖慢 / 影响较小 / 无法判断」，不得给出秒数。\n");
    b.push_str("advice 只写「建议保留」或「建议禁用」加理由，不得要求用户执行任何命令。\n");
    b.push_str("元数据：");
    b.push_str(&json!(m).to_string());
    b
}

fn startup_overview_prompt(m: &StartupOverviewContext) -> String {
    let mut b = String::new();
    b.push_str(
        "你是 CachePal 的启动项分析助手。只依据下列聚合数字输出一段中文（不超过 240 字）。\n",
    );
    b.push_str("说明：当前启动负担构成、哪些类型的启动项更可能拖慢登录、以及一条总体建议（建议保留现状 / 建议复核某类启动项）。\n");
    b.push_str(
        "禁止输出命令、路径、操作步骤或精确耗时数字；不得声称测到了实测耗时；不确定处明确说明。\n",
    );
    b.push_str("聚合数据：");
    b.push_str(&json!(m).to_string());
    b
}

/// 规则兜底：由元数据直接推导五段说明，无 AI 也可用。
#[allow(dead_code)]
pub fn rule_startup_explanation(m: &StartupItemMeta) -> StartupExplanation {
    let function = if m.kind.is_empty() {
        format!("{} 的启动项", m.name)
    } else {
        format!("{}（{}）", m.name, m.kind)
    };
    let enable_effect = if m.run_at_load {
        "登录时自动加载，随系统常驻".to_string()
    } else {
        "开启后按需加载".to_string()
    };
    let disable_effect = if m.can_toggle {
        "关闭后不再随登录启动，需要时手动打开".to_string()
    } else {
        "该项不支持开关".to_string()
    };
    let boot_impact = if m.heavy {
        "可能拖慢".to_string()
    } else {
        "影响较小".to_string()
    };
    let advice = if m.heavy && m.can_toggle {
        "建议禁用：资源占用较重，按需再开启".to_string()
    } else {
        "建议保留".to_string()
    };
    StartupExplanation {
        function,
        enable_effect,
        disable_effect,
        boot_impact,
        advice,
        source: "rule".into(),
    }
}

fn cap_startup_text(s: &str) -> String {
    super::cap_text(s, 240)
}

/// 单个启动项的五段解释；AI 失败时返回 None，调用方回退规则文案。
pub fn startup_item(client: &AiClient, m: &StartupItemMeta) -> Option<StartupExplanation> {
    let raw = ask_text(
        client,
        "你是 CachePal 的启动项解释助手。只解释作用与影响，可建议保留或禁用，但绝不输出命令、路径或操作步骤。",
        &startup_item_prompt(m),
        true,
    )?;
    let mut e: StartupExplanation = serde_json::from_str(&raw).ok()?;
    e.function = cap_startup_text(&e.function);
    e.enable_effect = cap_startup_text(&e.enable_effect);
    e.disable_effect = cap_startup_text(&e.disable_effect);
    e.boot_impact = cap_startup_text(&e.boot_impact);
    e.advice = cap_startup_text(&e.advice);
    if !validate_startup_explanation(&e) {
        return None;
    }
    e.source = "ai".into();
    Some(e)
}

/// 页面级聚合分析文本。
pub fn startup_overview(client: &AiClient, m: &StartupOverviewContext) -> Option<String> {
    let raw = ask_text(
        client,
        "你是 CachePal 的启动项分析助手。只依据聚合数字给出定性分析和一条建议，不输出命令、路径或精确耗时。",
        &startup_overview_prompt(m),
        false,
    )?;
    if !validate_startup_overview(&raw) {
        return None;
    }
    Some(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_gates_commands_and_length() {
        let mut e = rule_startup_explanation(&StartupItemMeta {
            name: "com.example.update".into(),
            kind: "LaunchAgent".into(),
            can_toggle: true,
            ..StartupItemMeta::default()
        });
        assert!(validate_startup_explanation(&e));
        e.advice = "建议禁用：sudo rm -rf /Library/LaunchAgents".into();
        assert!(!validate_startup_explanation(&e));
        e.advice = "建议禁用：资源占用较重".into();
        e.function = "x".repeat(101);
        assert!(!validate_startup_explanation(&e));
        assert!(validate_startup_overview(
            "当前启动负担主要由 5 个用户级代理构成。"
        ));
        assert!(!validate_startup_overview("请在终端执行 launchctl unload"));
        assert!(!validate_startup_overview(""));
    }

    #[test]
    fn rule_explanation_is_never_executable() {
        let e = rule_startup_explanation(&StartupItemMeta {
            name: "helper".into(),
            heavy: true,
            can_toggle: true,
            ..StartupItemMeta::default()
        });
        assert_eq!(e.source, "rule");
        assert!(validate_startup_explanation(&e));
    }
}

//! 四段式解释（是什么 / 干什么用 / 风险 / 保留影响）。
//!
//! 严格只读展示：任何输出都不能改变风险、勾选或路径。规则文案免费且始终
//! 可用；可选的 AI 通道只发送元数据（绝不含文件内容），任何失败都静默回退
//! 到规则文案。AI 输出必须过「只解释」闸门，含执行建议即整条丢弃。

mod analysis;
mod client;
mod startup;
mod system_analysis;

pub use analysis::{ANALYSIS_SCHEMA_VERSION, KNOWN_PAGE_TARGETS};
pub use analysis::{
    Action, Advice, AdviceRisk, AnalysisResult, AnalysisSnapshot, AnalysisStatus, Domain, Fact,
    Feedback, Usage, analyze, cap_facts, deterministic_advice, deterministic_rescan, parse_advice,
    target_allowed,
};
pub use client::{
    AiClient, Delta, StreamUsage, ask_text, probe_connection, summary_text, validate_endpoint,
};
pub use startup::{
    StartupExplanation, StartupItemMeta, StartupOverviewContext, rule_startup_explanation,
    startup_item, startup_overview, validate_startup_explanation, validate_startup_overview,
};
pub use system_analysis::{
    AnalysisType, Suggestion, SystemAnalysisContext, SystemAnalysisResult, analyze_system,
};

use serde::{Deserialize, Serialize};

/// 四要素固定顺序，UI 与 prompt 的统一口径。
pub const FOUR_PART_FIELDS: [(&str, &str); 4] = [
    ("what", "是什么"),
    ("purpose", "干什么用"),
    ("risk", "风险"),
    ("keepImpact", "保留影响"),
];

/// AI 解释中不得出现的执行建议措辞。
pub const EXECUTION_ADVICE_PHRASES: &[&str] = &[
    "建议清理",
    "建议删除",
    "推荐清理",
    "推荐删除",
    "可以删除",
    "应该删除",
    "应当清理",
    "应立即删除",
    "尽快清理",
    "无需保留",
    "可以安全删除",
    "建议清空",
    "应该清理",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Explanation {
    pub what: String,
    pub purpose: String,
    pub risk: String,
    #[serde(rename = "keepImpact")]
    pub keep_impact: String,
    /// "rule" | "ai"
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Ok,
    RuleFallback,
    NotConfigured,
    Timeout,
    Quota,
    Connection,
    InvalidResponse,
    EmptyResponse,
    Cancelled,
    Unknown,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Result {
    pub explanation: Explanation,
    pub status: Status,
    /// 短且非敏感，可直接展示。
    #[serde(default)]
    pub err: String,
}

/// 唯一可发给 AI 的信息：仅来自 core 扫描/规则结果的元数据。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiExplainContext {
    pub name: String,
    pub kind: String,
    pub risk: String,
    pub category: String,
    #[serde(rename = "sizeMB")]
    pub size_mb: i64,
    #[serde(rename = "itemCount")]
    pub item_count: i64,
    #[serde(default)]
    pub impact: String,
    #[serde(rename = "ageDays", default)]
    pub age_days: i64,
    #[serde(
        rename = "rebuildCost",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub rebuild_cost: String,
    #[serde(
        rename = "rebuildCostNote",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub rebuild_cost_note: String,
    #[serde(
        rename = "requiresNetwork",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub requires_network: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    #[serde(
        rename = "affectsLoginState",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub affects_login_state: bool,
    #[serde(
        rename = "postCleanHint",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub post_clean_hint: String,
}

pub type Meta = AiExplainContext;

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "cache" | "depcache" => "缓存",
        "session" => "会话数据",
        "snapshot" => "快照",
        "version" => "旧版本",
        "log" => "日志",
        "model" => "模型权重",
        _ => "本地数据",
    }
}

/// 规则兜底文案：复用规则的 Impact 文本作为保留影响，内置规则无需逐条改。
pub fn from_rule(m: &AiExplainContext) -> Explanation {
    let what = format!("{}（{}）", m.name, kind_label(&m.kind));
    let mut purpose = format!(
        "属于 {} 分类的本地数据",
        if m.category.is_empty() {
            "常规"
        } else {
            &m.category
        }
    );
    if !m.impact.is_empty() {
        purpose.push('；');
        purpose.push_str(&m.impact);
    }
    let risk = match m.risk.as_str() {
        "protected" => "受保护路径，不会清理",
        "sensitive" => "敏感数据，默认不勾选",
        "regret" => "删除后可重建但可能带来不便",
        "confirm" => "删除前需要确认",
        "measure_only" => "仅计量，需二次确认",
        "safe" => "缓存数据，可自动再生",
        _ => "本地数据，删除前请确认",
    };
    let mut keep = format!("保留继续占用约 {} MB", m.size_mb.max(0));
    let mut costs: Vec<String> = Vec::new();
    if m.requires_network {
        costs.push("重建需要联网".into());
    }
    if m.shared {
        costs.push("与其他工具共享，实际释放空间可能小于显示值".into());
    }
    if m.affects_login_state {
        costs.push("可能影响登录态".into());
    }
    if !m.post_clean_hint.is_empty() {
        costs.push(format!("重建提示：{}", m.post_clean_hint));
    }
    if !costs.is_empty() {
        keep.push_str("；代价：");
        keep.push_str(&costs.join("；"));
        keep.push('。');
    }
    Explanation {
        what,
        purpose,
        risk: risk.to_string(),
        keep_impact: keep,
        source: "rule".into(),
    }
}

/// 生成 metadata-only 提示词；输出受 `validate_explanation` 闸门约束。
pub fn four_part_prompt(m: &AiExplainContext) -> String {
    let mut b = String::new();
    b.push_str("只输出 JSON，字段 what/purpose/risk/keepImpact，每项不超过 60 字。\n");
    b.push_str(
        "严格按四要素解释：what=是什么，purpose=干什么用，risk=风险，keepImpact=保留影响。\n",
    );
    b.push_str("只描述事实、后果与代价；禁止输出「建议清理」「建议删除」「可以删除」「应该删除」「无需保留」等执行建议，");
    b.push_str("也不要给出清理与否的结论。\n");
    b.push_str("不要执行命令，不要访问文件，只根据以下元数据说明：\n");
    b.push_str(&format!(
        "名称={} 类型={} 风险={} 分类={} 大小={}MB 文件数={} 规则说明={}\n",
        m.name, m.kind, m.risk, m.category, m.size_mb, m.item_count, m.impact
    ));
    if m.age_days >= 0 {
        b.push_str(&format!("距上次使用={}天\n", m.age_days));
    }
    if !m.rebuild_cost.is_empty() {
        b.push_str(&format!("重建代价={}\n", m.rebuild_cost));
    }
    if !m.rebuild_cost_note.is_empty() {
        b.push_str(&format!("重建代价说明={}\n", m.rebuild_cost_note));
    }
    if m.requires_network {
        b.push_str("重建需要联网\n");
    }
    if m.shared {
        b.push_str("与其他工具共享，实际释放空间可能小于显示值\n");
    }
    if m.affects_login_state {
        b.push_str("可能影响登录态\n");
    }
    if !m.post_clean_hint.is_empty() {
        b.push_str(&format!("清理后提示={}\n", m.post_clean_hint));
    }
    b.push_str(&state_guidance(m));
    b.push_str("\n若信息不足，必须明确说明不确定性，不得编造用途、所有权、备份或恢复保证。");
    b
}

/// 风险/类型决定解释重心；模型不得改写或重新解释来自 core 的风险。
fn state_guidance(m: &AiExplainContext) -> String {
    let mut g = String::new();
    match m.risk.as_str() {
        "protected" | "unknown" => g.push_str("\n当前状态：该项不可选中清理。必须在 risk/keepImpact 中明确说明不可清理原因，不得暗示可删除或提供绕过方式。"),
        "sensitive" => g.push_str("\n当前状态：敏感数据，默认不勾选。说明删除后的具体影响（如会话丢失、需重新登录/下载）；不要给清理结论。"),
        "regret" => g.push_str("\n当前状态：可重建但可能带来不便。说明重建成本与代价，不要给清理结论。"),
        "confirm" | "destructive" => g.push_str("\n当前状态：删除后果较重或不可逆。必须明确不可恢复/高代价后果，不要淡化风险。"),
        "safe" => g.push_str("\n当前状态：可自动再生缓存。说明再生方式与可能的短暂影响，不要夸大风险。"),
        "measure_only" => g.push_str("\n当前状态：仅计量/需二次确认。说明其用途与清理的实际影响，不要把它当普通缓存。"),
        _ => {}
    }
    match m.kind.as_str() {
        "model" => g.push_str(" 若为模型权重，说明重新下载的体积/时间成本。"),
        "session" => g.push_str(" 若为会话/历史数据，说明丢失的是上下文而非程序本体。"),
        "log" => g.push_str(" 若为日志，说明通常用于诊断，删除后无法回溯。"),
        _ => {}
    }
    if m.shared {
        g.push_str(" 共享数据：实际释放空间可能小于显示值。");
    }
    if m.affects_login_state {
        g.push_str(" 可能影响登录态：删除后可能需要重新登录。");
    }
    g
}

fn contains_advice(text: &str) -> bool {
    EXECUTION_ADVICE_PHRASES.iter().any(|p| text.contains(p))
}

/// 「AI 只解释」闸门：必填要素齐全且不含执行建议。
pub fn validate_explanation(e: &Explanation) -> bool {
    if e.what.is_empty() || e.purpose.is_empty() {
        return false;
    }
    for text in [&e.what, &e.purpose, &e.risk, &e.keep_impact] {
        if contains_advice(text) {
            return false;
        }
    }
    true
}

pub(crate) fn cap_text(s: &str, max_chars: usize) -> String {
    let s = s.trim();
    let chars: Vec<char> = s.chars().collect();
    if chars.len() > max_chars {
        let head: String = chars[..max_chars].iter().collect();
        format!("{head}…")
    } else {
        s.to_string()
    }
}

/// 扫描级摘要的元数据输入：只有聚合数字、类别与来源名。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SummarySource {
    pub name: String,
    pub category: String,
    #[serde(rename = "sizeMB")]
    pub size_mb: i64,
    pub risk: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryContext {
    #[serde(rename = "diskTotalMB")]
    pub disk_total_mb: i64,
    #[serde(rename = "diskFreeMB")]
    pub disk_free_mb: i64,
    #[serde(rename = "reclaimMB")]
    pub reclaim_mb: i64,
    #[serde(rename = "sourceCount")]
    pub source_count: i64,
    #[serde(default)]
    pub coverage: String,
    #[serde(rename = "topSources", default)]
    pub top_sources: Vec<SummarySource>,
    #[serde(default, rename = "growthTop")]
    pub growth_top: String,
    #[serde(default, rename = "growthMB")]
    pub growth_mb: i64,
}

/// 「解释型摘要」提示词：只描述事实与变化，不给清理建议或结论。
pub fn summary_prompt(m: &SummaryContext) -> String {
    let mut b = String::new();
    b.push_str("你只输出一段中文自然语言摘要（不超过 160 字），只描述事实与变化，禁止任何清理建议、删除指令、命令或结论。\n");
    b.push_str(
        "禁止出现：建议清理、建议删除、可以删除、应该清理、无需保留、尽快清理、应立即删除。\n",
    );
    b.push_str(&format!(
        "磁盘总量={}MB 当前可用={}MB 可清理上限={}MB 扫描来源数={}\n",
        m.disk_total_mb, m.disk_free_mb, m.reclaim_mb, m.source_count
    ));
    if !m.coverage.is_empty() {
        b.push_str(&format!("归因覆盖率={}\n", m.coverage));
    }
    for s in &m.top_sources {
        b.push_str(&format!(
            "来源={} 类别={} 大小={}MB 风险={}\n",
            s.name, s.category, s.size_mb, s.risk
        ));
    }
    if !m.growth_top.is_empty() && m.growth_mb > 0 {
        b.push_str(&format!(
            "近期增长最大来源={}（+{}MB）\n",
            m.growth_top, m.growth_mb
        ));
    }
    b.push_str("只基于上述数字说明：空间现状、主要由什么构成、近期发生了什么变化；不确定处明确说明，不得编造。");
    b
}

/// 摘要输出闸门：非空、限长、不含执行建议措辞。
pub fn validate_summary(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() || s.chars().count() > 240 {
        return false;
    }
    !contains_advice(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_rule_covers_four_fields() {
        let e = from_rule(&Meta {
            name: "Codex cache".into(),
            kind: "session".into(),
            risk: "sensitive".into(),
            impact: "deletes local history".into(),
            ..Meta::default()
        });
        assert!(!e.what.is_empty());
        assert!(!e.purpose.is_empty());
        assert!(!e.risk.is_empty());
        assert!(!e.keep_impact.is_empty());
        assert_eq!(e.source, "rule");
    }

    #[test]
    fn validate_rejects_execution_advice() {
        let mut e = from_rule(&Meta {
            name: "x".into(),
            ..Meta::default()
        });
        assert!(validate_explanation(&e));
        e.purpose = "建议清理此项".into();
        assert!(!validate_explanation(&e));
        assert!(validate_summary("磁盘占用 2GB，主要是缓存。"));
        assert!(!validate_summary("建议清理缓存。"));
        assert!(!validate_summary(""));
    }

    #[test]
    fn prompt_is_metadata_only_and_state_aware() {
        let p = four_part_prompt(&Meta {
            name: "模型缓存".into(),
            kind: "model".into(),
            risk: "safe".into(),
            ..Meta::default()
        });
        assert!(p.contains("类型=model"));
        assert!(p.contains("重新下载的体积"));
        let p2 = four_part_prompt(&Meta {
            name: "x".into(),
            kind: "cache".into(),
            risk: "protected".into(),
            ..Meta::default()
        });
        assert!(p2.contains("不可选中清理"));
    }
}

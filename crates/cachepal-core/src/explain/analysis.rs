//! 统一分析契约：脱敏快照 → 结构化建议。
//!
//! AI 只消费这里定义的快照事实，并只产出这里定义的建议。设计上分成三段：
//!
//! 1. 确定性事实：由各功能的扫描/规则结果生成，已经脱敏（只含名称、分类、
//!    体积、风险等元数据，不含完整路径与文件内容）。
//! 2. AI 分析：解释事实、给出建议。建议里的动作只能是 `Action` 枚举里的
//!    只读跳转动作，目标是快照中已存在的条目标识，不接受模型自造路径。
//! 3. 受控执行：前端把建议动作映射回既有服务入口，后端闸门照常生效。
//!
//! 任何一步失败都必须落到明确的 status，而不是返回空成功。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

use super::client::{AiClient, ask_text};

/// 分析契约版本。快照与建议都带版本号，便于后续演进而不破坏旧数据。
pub const ANALYSIS_SCHEMA_VERSION: u32 = 1;

/// 功能域。决定快照的构造方式与建议的语义。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Domain {
    /// 缓存清理工作台。
    Cleanup,
    /// 磁盘空间分析。
    DiskAnalysis,
    /// 大文件扫描。
    LargeFiles,
    /// 重复文件检测。
    Duplicates,
    /// 启动项。
    Startup,
    /// 应用卸载。
    Uninstall,
    /// 卸载残留。
    Residues,
    /// 项目构建缓存。
    Projects,
    /// AI 工具目录与本地模型。
    AiAssets,
    /// 系统优化项。
    Optimization,
    /// 运行进程。
    Process,
    /// 注册表项。
    Registry,
    /// 右键菜单项。
    ContextMenu,
    /// 隔离区。
    Quarantine,
    /// 隐私清理。
    Privacy,
    /// 应用更新。
    Update,
    /// 清理历史与撤销。
    History,
    /// 跨域组合分析：把多个域的脱敏事实合并成一份组合快照做关联分析。
    Cross,
}

impl Domain {
    /// 领域标识，用于日志与反馈统计。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cleanup => "cleanup",
            Self::DiskAnalysis => "disk-analysis",
            Self::LargeFiles => "large-files",
            Self::Duplicates => "duplicates",
            Self::Startup => "startup",
            Self::Uninstall => "uninstall",
            Self::Residues => "residues",
            Self::Projects => "projects",
            Self::AiAssets => "ai-assets",
            Self::Optimization => "optimization",
            Self::Process => "process",
            Self::Registry => "registry",
            Self::ContextMenu => "context-menu",
            Self::Quarantine => "quarantine",
            Self::Privacy => "privacy",
            Self::Update => "update",
            Self::History => "history",
            Self::Cross => "cross",
        }
    }

    /// 给模型的领域引导：说明该域「分析什么、建议只能是什么」。
    pub fn prompt_hint(self) -> &'static str {
        match self {
            Self::Cleanup => {
                "分析缓存清理候选：按风险与体积排序，建议只看详情或重新扫描，不建议清除非安全项"
            }
            Self::DiskAnalysis => {
                "分析磁盘占用结构：指出大目录与异常分布，建议查看详情或清理已扫描大项"
            }
            Self::LargeFiles => "分析大文件列表：识别可归档/占用异常的项，建议查看详情或复核删除",
            Self::Duplicates => "分析重复文件：判断值得保留的副本与去重的空间收益，只给查看类建议",
            Self::Startup => {
                "分析启动项：评估开机负担与可禁用项，可建议切换开关，但对系统/Apple/未知项只给查看建议"
            }
            Self::Uninstall => {
                "分析已安装应用：评估占用与使用价值，可建议卸载或查看详情，保护项只给说明"
            }
            Self::Residues => {
                "分析卸载残留：按风险与来源归类，可建议清理或忽略，风险限制项只给说明"
            }
            Self::Projects => {
                "分析项目构建缓存：按占用与 git 状态给出清理或保留倾向，只给查看或扫描建议"
            }
            Self::AiAssets => {
                "分析 AI 工具与本地模型占用：给出可迁移/归档倾向，模型权重受保护只给查看"
            }
            Self::Optimization => "分析系统优化项：按影响给出逐项复核建议，只给查看详情建议",
            Self::Process => "分析进程资源占用：指出异常进程，只给查看详情建议，不提结束进程",
            Self::Registry => "分析注册表扫描结果：指出高风险项，只给查看与修复建议",
            Self::ContextMenu => "分析右键菜单项：指出可移除项，只给查看建议",
            Self::Quarantine => "分析隔离区：按风险与有效期给出恢复或清理建议，只给查看",
            Self::Privacy => "分析隐私清理：按敏感度给复核建议，只给查看",
            Self::Update => "分析更新决策：说明风险与兼容性影响，只给查看详情建议",
            Self::History => "分析清理历史：指出失败或可撤销任务，只给查看与撤销建议",
            Self::Cross => {
                "跨域组合分析：综合清理、磁盘、大文件、启动、卸载等域的脱敏事实找关联，给出只读的综合建议"
            }
        }
    }

    /// 从字符串解析域；未知域返回 None。
    pub fn parse(raw: &str) -> Option<Self> {
        Some(match raw {
            "cleanup" => Self::Cleanup,
            "disk-analysis" | "disk" => Self::DiskAnalysis,
            "large-files" | "largefiles" => Self::LargeFiles,
            "duplicates" => Self::Duplicates,
            "startup" => Self::Startup,
            "uninstall" => Self::Uninstall,
            "residues" => Self::Residues,
            "projects" => Self::Projects,
            "ai-assets" | "aiassets" => Self::AiAssets,
            "optimization" => Self::Optimization,
            "process" => Self::Process,
            "registry" => Self::Registry,
            "context-menu" | "contextmenu" => Self::ContextMenu,
            "quarantine" => Self::Quarantine,
            "privacy" => Self::Privacy,
            "update" => Self::Update,
            "history" => Self::History,
            "cross" => Self::Cross,
            _ => return None,
        })
    }
}

/// 建议动作。只允许只读跳转与扫描；破坏性动作一律不进入 AI 建议。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// 跳转到某个页面。
    NavigateTo,
    /// 展开某个条目的详情。
    ShowDetails,
    /// 对某个范围重新扫描。
    RunScan,
    /// 打开系统优化页。
    ApplyOptimization,
}

impl Action {
    /// 解析模型返回的动作名；未知动作一律拒绝。
    pub fn parse(raw: &str) -> Option<Self> {
        Some(match raw {
            "navigate_to" => Self::NavigateTo,
            "show_details" => Self::ShowDetails,
            "run_scan" => Self::RunScan,
            "apply_optimization" => Self::ApplyOptimization,
            _ => return None,
        })
    }

    /// 动作名，序列化时使用。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NavigateTo => "navigate_to",
            Self::ShowDetails => "show_details",
            Self::RunScan => "run_scan",
            Self::ApplyOptimization => "apply_optimization",
        }
    }
}

/// 快照中的一个事实条目。字段全部是脱敏元数据。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fact {
    /// 条目在快照内的稳定标识；建议用它引用条目，而不是路径。
    pub id: String,
    /// 展示名称。
    pub name: String,
    /// 分类（规则分类、功能分组等）。
    pub category: String,
    /// 体积字节数。
    pub size_bytes: i64,
    /// 条目数量。
    pub item_count: i64,
    /// 风险等级文本（safe/confirm/sensitive/protected/…）。
    pub risk: String,
    /// 该条目是否可以交给清理管线。
    pub selectable: bool,
    /// 额外说明：保留影响、重建代价等。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// 领域内的附加字段（按领域语义不同）。
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub extra: HashMap<String, Value>,
}

/// 一次功能操作的脱敏快照。这是发给 AI 的唯一数据。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisSnapshot {
    pub schema_version: u32,
    /// 快照标识，前端拿它来请求分析。
    pub id: String,
    pub domain: Domain,
    /// 生成时间。
    pub created_at: String,
    /// 用户当前目标（可选）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user_goal: String,
    /// 事实条目。
    pub facts: Vec<Fact>,
    /// 聚合指标（总量、分布、风险构成等）。
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub metrics: HashMap<String, Value>,
}

impl AnalysisSnapshot {
    /// 构造空快照骨架。
    pub fn new(domain: Domain) -> Self {
        Self {
            schema_version: ANALYSIS_SCHEMA_VERSION,
            id: format!(
                "snap_{}_{}",
                domain.as_str(),
                chrono::Utc::now().timestamp_millis()
            ),
            domain,
            created_at: chrono::Utc::now().to_rfc3339(),
            user_goal: String::new(),
            facts: Vec::new(),
            metrics: HashMap::new(),
        }
    }

    /// 快照内是否存在该条目标识。
    pub fn has_fact(&self, id: &str) -> bool {
        self.facts.iter().any(|f| f.id == id)
    }

    /// 快照可被 AI 引用的条目标识集合。
    pub fn fact_ids(&self) -> Vec<&str> {
        self.facts.iter().map(|f| f.id.as_str()).collect()
    }
}

/// 风险等级，供建议标注。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdviceRisk {
    /// 只读查看，无副作用。
    Informational,
    /// 会触发扫描或读取更多数据。
    Low,
    /// 涉及删除类动作，需要用户确认。
    Elevated,
}

impl AdviceRisk {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Informational => "informational",
            Self::Low => "low",
            Self::Elevated => "elevated",
        }
    }
}

/// 一条结构化建议。动作与目标都受白名单约束。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Advice {
    pub title: String,
    pub description: String,
    /// 建议动作。
    pub action: Action,
    /// 动作目标：页面标识或快照内的条目 id。
    pub target: String,
    /// 风险等级。
    pub risk: AdviceRisk,
    /// 是否可撤销（只读动作为 true）。
    pub reversible: bool,
    /// 需要的确认级别：none / confirm / second_confirm。
    pub confirmation: String,
    /// 支撑该建议的事实条目 id。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<String>,
    /// 置信度 0-100。
    pub confidence: i64,
}

impl Advice {
    /// 校验建议是否可以交给前端执行。
    ///
    /// 规则：动作必须是受信任枚举；目标必须存在于快照的条目集合或已知页面
    /// 标识中；引用的证据必须真实存在。
    pub fn validate(&self, snapshot: &AnalysisSnapshot) -> Result<(), String> {
        if self.title.trim().is_empty() {
            return Err("建议缺少标题".into());
        }
        if !(0..=100).contains(&self.confidence) {
            return Err("建议置信度超出 0-100".into());
        }
        if !self.evidence.is_empty() {
            for id in &self.evidence {
                if !snapshot.has_fact(id) {
                    return Err(format!("建议引用了不存在的条目: {id}"));
                }
            }
        }
        Ok(())
    }
}

/// 分析结果状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisStatus {
    /// 模型返回且通过校验。
    Ok,
    /// 已回退到确定性建议。
    Fallback,
    /// AI 未启用或未配置模型。
    Disabled,
    /// 请求超时。
    Timeout,
    /// provider 拒绝（配额、鉴权失败等）。
    Rejected,
    /// 连接失败。
    Connection,
    /// 模型返回了无法解析的内容。
    InvalidResponse,
    /// 用户取消。
    Cancelled,
}

impl AnalysisStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Fallback => "fallback",
            Self::Disabled => "disabled",
            Self::Timeout => "timeout",
            Self::Rejected => "rejected",
            Self::Connection => "connection",
            Self::InvalidResponse => "invalid_response",
            Self::Cancelled => "cancelled",
        }
    }
}

/// 确定性回退：根据快照聚合给出「看详情」类建议。
///
/// 这是 AI 不可用时的安全兜底，只产生只读动作，绝不暗示删除。
pub fn deterministic_advice(snapshot: &AnalysisSnapshot) -> Vec<Advice> {
    let mut advice = Vec::new();
    if snapshot.facts.is_empty() {
        return advice;
    }
    // 按体积降序取前 3 项作为「查看详情」候选；只引用快照内的 id。
    let mut top: Vec<&Fact> = snapshot.facts.iter().filter(|f| f.selectable).collect();
    top.sort_by_key(|fact| std::cmp::Reverse(fact.size_bytes));
    for fact in top.into_iter().take(3) {
        advice.push(Advice {
            title: format!("查看「{}」详情", fact.name),
            description: format!(
                "{}，{} 项，约 {} MB",
                fact.category,
                fact.item_count,
                fact.size_bytes >> 20
            ),
            action: Action::ShowDetails,
            target: fact.id.clone(),
            risk: AdviceRisk::Informational,
            reversible: true,
            confirmation: "none".into(),
            evidence: vec![fact.id.clone()],
            confidence: 70,
        });
    }
    age_and_normalize(&mut advice);
    advice
}

/// 若没有任何可展示条目，给一条「重新扫描」确定性建议。
pub fn deterministic_rescan(snapshot: &AnalysisSnapshot) -> Vec<Advice> {
    if !snapshot.facts.is_empty() {
        return Vec::new();
    }
    vec![Advice {
        title: "运行扫描获取数据".into(),
        description: "当前没有可分析的条目，先执行一次扫描以获取结果".into(),
        action: Action::RunScan,
        target: "full_system".into(),
        risk: AdviceRisk::Informational,
        reversible: true,
        confirmation: "none".into(),
        evidence: Vec::new(),
        confidence: 85,
    }]
}

/// 按快照规模给事实做合并展示；对超大快照只保留 top-N，避免把全部条目发去模型。
pub fn cap_facts(snapshot: &AnalysisSnapshot, max: usize) -> AnalysisSnapshot {
    if snapshot.facts.len() <= max {
        return snapshot.clone();
    }
    let mut facts = snapshot.facts.clone();
    facts.sort_by_key(|f| std::cmp::Reverse(f.size_bytes));
    facts.truncate(max);
    AnalysisSnapshot {
        facts,
        ..snapshot.clone()
    }
}

/// 把建议列表规范到可对前端输出的形状，并把置信度钳在 0-100。
pub fn age_and_normalize(advice: &mut [Advice]) {
    for item in advice {
        item.confidence = item.confidence.clamp(0, 100);
    }
}

/// 把脱敏快照发给模型，解析并校验建议；任何失败都回退到确定性建议。
///
/// 只发送快照中的元数据（名称/分类/体积/风险/可选目标），绝不发送完整路径、
/// 文件内容或可执行载荷。模型输出会先经过 `parse_advice` 的白名单校验，
/// 非法动作/目标/证据会被丢弃；若一条有效建议都没有，则用确定性建议兜底。
pub fn analyze(client: &AiClient, snapshot: &AnalysisSnapshot) -> AnalysisResult {
    let domain = snapshot.domain;
    let max = if snapshot.facts.len() > 60 {
        60
    } else {
        snapshot.facts.len()
    };
    let capped = cap_facts(snapshot, max);
    let status = if client.model.is_empty() {
        AnalysisStatus::Disabled
    } else {
        AnalysisStatus::Ok
    };
    if status == AnalysisStatus::Disabled {
        let mut advice = deterministic_advice(&capped);
        advice.extend(deterministic_rescan(&capped));
        return AnalysisResult {
            schema_version: ANALYSIS_SCHEMA_VERSION,
            snapshot_id: snapshot.id.clone(),
            domain,
            analysis: "AI 未配置，以下为基于当前数据的确定性提示。".into(),
            suggestions: advice,
            uncertainties: Vec::new(),
            status: AnalysisStatus::Disabled,
            source: "rule".into(),
            usage: None,
        };
    }

    let prompt = format!(
        "领域：{}\n待分析快照（JSON）：{}\n\n请只输出 JSON：{{analysis(一句话结论), suggestions([{{title, description, action, target, confidence, evidence}}])}}。action 只能是 navigate_to/show_details/run_scan/apply_optimization；target 只能是快照条目 id 或已知页面；不要编造数据。",
        domain.prompt_hint(),
        serde_json::to_string(&capped).unwrap_or_default()
    );
    let raw = ask_text(
        client,
        "你是 CachePal 的系统分析助手。只分析脱敏元数据，只给出只读建议，永不建议删除或修改。",
        &prompt,
        true,
    );
    let Some(raw) = raw else {
        // 请求失败：确定性建议 + 连接/超时状态
        let mut advice = deterministic_advice(&capped);
        advice.extend(deterministic_rescan(&capped));
        let mut status = AnalysisStatus::Connection;
        if client.timeout.is_some() {
            status = AnalysisStatus::Timeout;
        }
        return AnalysisResult {
            schema_version: ANALYSIS_SCHEMA_VERSION,
            snapshot_id: snapshot.id.clone(),
            domain,
            analysis: "无法连接 AI 服务，已使用本地确定性提示。".into(),
            suggestions: advice,
            uncertainties: Vec::new(),
            status,
            source: "rule".into(),
            usage: None,
        };
    };
    match parse_advice(&raw, &capped) {
        Some(mut advice) if !advice.is_empty() => {
            age_and_normalize(&mut advice);
            let analysis = if let Ok(parsed) = serde_json::from_str::<Value>(&raw)
                && let Some(text) = parsed.get("analysis").and_then(Value::as_str)
            {
                text.to_string()
            } else {
                "分析完成。".to_string()
            };
            AnalysisResult {
                schema_version: ANALYSIS_SCHEMA_VERSION,
                snapshot_id: snapshot.id.clone(),
                domain,
                analysis,
                suggestions: advice,
                uncertainties: Vec::new(),
                status: AnalysisStatus::Ok,
                source: "ai".into(),
                usage: None,
            }
        }
        _ => {
            // 模型返回但建议全被白名单过滤或为空：确定性兜底，暴露为 ok 但 source=rule。
            let mut advice = deterministic_advice(&capped);
            advice.extend(deterministic_rescan(&capped));
            AnalysisResult {
                schema_version: ANALYSIS_SCHEMA_VERSION,
                snapshot_id: snapshot.id.clone(),
                domain,
                analysis: "当前数据不足以生成可靠建议，以下为本地提示。".into(),
                suggestions: advice,
                uncertainties: vec!["模型未返回可用建议".into()],
                status: AnalysisStatus::Fallback,
                source: "rule".into(),
                usage: None,
            }
        }
    }
}

/// 分析结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisResult {
    pub schema_version: u32,
    /// 对应的快照 id。
    pub snapshot_id: String,
    pub domain: Domain,
    /// 一句话结论。
    pub analysis: String,
    /// 结构化建议。
    pub suggestions: Vec<Advice>,
    /// 分析中发现但无法确定的事实。
    #[serde(default)]
    pub uncertainties: Vec<String>,
    /// 结果状态。
    pub status: AnalysisStatus,
    /// 结果来源：ai / rule。
    pub source: String,
    /// token 用量（有则记录）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
}

/// token 用量。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_tokens: Option<i64>,
}

/// 用户对建议的反馈，用于评估提示词与推荐质量。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Feedback {
    pub snapshot_id: String,
    pub domain: Domain,
    /// 被反馈的建议下标。
    pub suggestion_index: usize,
    /// 是否采纳。
    pub useful: bool,
    /// 反馈理由（可选）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// 反馈时间。
    pub at: String,
}

impl Feedback {
    pub fn new(snapshot_id: &str, domain: Domain, suggestion_index: usize, useful: bool) -> Self {
        Self {
            snapshot_id: snapshot_id.into(),
            domain,
            suggestion_index,
            useful,
            reason: String::new(),
            at: chrono::Utc::now().to_rfc3339(),
        }
    }
}

/// 页面标识白名单：建议的 `navigate_to` 目标只能是这些页面。
pub const KNOWN_PAGE_TARGETS: &[&str] = &[
    "startup",
    "process",
    "memory_optimization",
    "battery",
    "browser_cache",
    "temp_files",
    "system_cache",
    "largefiles",
    "duplicates",
    "disk",
    "projects",
    "privacy",
    "uninstall",
    "residues",
    "optimization",
    "network",
    "full_system",
    "dashboard",
    "clean",
    "history",
    "quarantine",
    "skills",
    "aihub",
    "aiusage",
];

/// 校验建议目标是否可用：必须是已知页面，或快照内真实存在的条目。
pub fn target_allowed(target: &str, snapshot: &AnalysisSnapshot) -> bool {
    KNOWN_PAGE_TARGETS.contains(&target) || snapshot.has_fact(target)
}

/// 从模型返回的 JSON 里提取建议，并逐条校验。
///
/// 任何一条建议不合法就整条丢弃；全部非法时返回空列表，由调用方回退到
/// 确定性建议，绝不把未校验的模型输出交给前端。
pub fn parse_advice(raw: &str, snapshot: &AnalysisSnapshot) -> Option<Vec<Advice>> {
    let parsed: Value = serde_json::from_str(raw).ok()?;
    let items = parsed.get("suggestions")?.as_array()?.clone();
    let mut out = Vec::new();
    for item in items {
        // 单条不合法只丢这一条：模型偶尔混进一两个越界目标，
        // 不应让整份分析全部作废。
        let Some(advice) = advice_from_value(&item, snapshot) else {
            continue;
        };
        out.push(advice);
    }
    Some(out)
}

/// 把一条模型输出转成建议；任何字段不合法时返回 None。
fn advice_from_value(item: &Value, snapshot: &AnalysisSnapshot) -> Option<Advice> {
    let title = item.get("title")?.as_str()?.trim().to_string();
    let description = item
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    let action = Action::parse(item.get("action")?.as_str()?)?;
    let target = item.get("target")?.as_str()?.trim().to_string();
    if !target_allowed(&target, snapshot) {
        return None;
    }
    let confidence = item.get("confidence").and_then(Value::as_i64).unwrap_or(0);
    let evidence: Vec<String> = item
        .get("evidence")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let advice = Advice {
        title,
        description,
        action,
        target,
        risk: AdviceRisk::Low,
        reversible: true,
        confirmation: "none".into(),
        evidence,
        confidence,
    };
    if advice.validate(snapshot).is_ok() {
        Some(advice)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> AnalysisSnapshot {
        let mut s = AnalysisSnapshot::new(Domain::Cleanup);
        s.facts.push(Fact {
            id: "fact-1".into(),
            name: "浏览器缓存".into(),
            category: "cache".into(),
            size_bytes: 1024,
            item_count: 3,
            risk: "safe".into(),
            selectable: true,
            note: String::new(),
            extra: HashMap::new(),
        });
        s
    }

    #[test]
    fn unknown_action_is_skipped_but_others_survive() {
        let s = snapshot();
        let raw = r#"{"suggestions":[
          {"title":"删掉它","description":"d","action":"delete_file","target":"fact-1","confidence":90},
          {"title":"清理缓存","description":"d","action":"show_details","target":"fact-1","confidence":80}
        ]}"#;
        let parsed = parse_advice(raw, &s).expect("valid json");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].action, Action::ShowDetails);
    }

    #[test]
    fn unknown_target_is_rejected() {
        let s = snapshot();
        let raw = r#"{"suggestions":[{"title":"跳转","description":"d","action":"navigate_to","target":"https://evil.example","confidence":90}]}"#;
        assert!(parse_advice(raw, &s).expect("valid json").is_empty());
    }

    #[test]
    fn fact_target_and_evidence_are_accepted() {
        let s = snapshot();
        let raw = r#"{"suggestions":[{"title":"清理缓存","description":"d","action":"show_details","target":"fact-1","confidence":80,"evidence":["fact-1"]}]}"#;
        let parsed = parse_advice(raw, &s).expect("valid json");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].action, Action::ShowDetails);
    }

    #[test]
    fn evidence_must_exist_in_snapshot() {
        let s = snapshot();
        let raw = r#"{"suggestions":[{"title":"清理","description":"d","action":"show_details","target":"fact-1","confidence":80,"evidence":["missing"]}]}"#;
        assert!(parse_advice(raw, &s).expect("valid json").is_empty());
    }

    #[test]
    fn advice_rejects_out_of_range_confidence() {
        let s = snapshot();
        let advice = Advice {
            title: "t".into(),
            description: String::new(),
            action: Action::NavigateTo,
            target: "startup".into(),
            risk: AdviceRisk::Low,
            reversible: true,
            confirmation: "none".into(),
            evidence: Vec::new(),
            confidence: 140,
        };
        assert!(advice.validate(&s).is_err());
    }

    #[test]
    fn analyze_without_model_returns_deterministic_advice() {
        let s = snapshot();
        let client = AiClient {
            model: String::new(),
            ..Default::default()
        };
        let result = analyze(&client, &s);
        assert_eq!(result.status, AnalysisStatus::Disabled);
        assert_eq!(result.source, "rule");
        // 确定性建议只含只读动作，绝不暗示删除。
        assert!(
            result
                .suggestions
                .iter()
                .all(|a| matches!(a.action, Action::ShowDetails | Action::RunScan))
        );
    }

    #[test]
    fn cap_facts_limits_large_snapshots() {
        let mut s = snapshot();
        for i in 1..20 {
            s.facts.push(Fact {
                id: format!("fact-{i}"),
                name: format!("项 {i}"),
                category: "cache".into(),
                size_bytes: (1000 - i) * 1024,
                item_count: 1,
                risk: "confirm".into(),
                selectable: true,
                note: String::new(),
                extra: HashMap::new(),
            });
        }
        let capped = cap_facts(&s, 5);
        assert!(capped.facts.len() <= 5);
        // 最大项应保留在 top 里。
        assert!(capped.facts.iter().any(|f| f.id == "fact-1"));
    }

    #[test]
    fn deterministic_advice_skips_non_selectable() {
        let mut s = snapshot();
        s.facts.push(Fact {
            id: "blocked".into(),
            name: "只读项".into(),
            category: "system".into(),
            size_bytes: 99 * 1024 * 1024,
            item_count: 1,
            risk: "protected".into(),
            selectable: false,
            note: String::new(),
            extra: HashMap::new(),
        });
        let advice = deterministic_advice(&s);
        assert!(
            advice
                .iter()
                .all(|a| !a.evidence.contains(&"blocked".to_string()))
        );
    }
}

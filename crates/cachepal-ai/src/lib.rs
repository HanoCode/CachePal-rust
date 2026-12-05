//! AI 底座：统一的 OpenAI-compatible 聊天接口。
//! Ollama 用 `/v1/chat/completions`，OpenAI / 兼容服务也走同一协议。
//! 这里使用 Rig 进行 LLM 调度，统一多模型接口。
//! AI 对话/解释均通过 Rig Agent 实现，输出始终为只读建议。

pub use rig::prelude::MultiTurnStreamItem;
pub use rig::streaming::{Item, StreamEvent};
use rig::providers::{ollama, openai};
use rig::tool::{Tool, ToolContext};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::future::Future;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderConfig {
    pub provider: AiProvider,
    pub endpoint: String,
    pub model: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
}

/// AI 请求最小超时（10 分钟）：扫描结果分析与长回答可能耗时数分钟。
pub const AI_TIMEOUT_FLOOR_MS: u64 = 600_000;

fn default_timeout_ms() -> u64 {
    AI_TIMEOUT_FLOOR_MS
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AiProvider {
    Ollama,
    OpenAiCompatible,
}

/// 前端使用的 AiMessage（保持原有 Schema，供反序列化用）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiMessageFront {
    #[serde(rename = "role")]
    pub role_str: String,
    pub content: String,
}

/// AI 聊天调度：通过 Rig Agent 发送请求，返回纯文本结果。
/// Agent 不注册任何工具，因而 AI 永远不能通过这条路径触发清理操作。
pub async fn chat(
    config: &AiProviderConfig,
    request: AiChatRequest,
) -> Result<AiChatResponse, AiError> {
    if config.model.trim().is_empty() {
        return Err(AiError::Config("AI 模型不能为空".into()));
    }
    let preamble = system_prompt_from_messages(&request.messages);
    let prompt = request.user_content();
    let http = rig_http_client(config.timeout_ms)?;
    let response = match config.provider {
        AiProvider::Ollama => {
            let client = ollama::OllamaConfig::new()
                .with_base_url(&config.endpoint)
                .with_api_key(config.api_key.clone())
                .connect(http.clone());
            let agent = rig::AgentBuilder::new(client.completion(&config.model))
                .preamble(preamble)
                .temperature(request.temperature.unwrap_or(0.2) as f64)
                .max_tokens(request.max_tokens.unwrap_or(2048) as u64)
                .build();
            agent
                .prompt(prompt)
                .await
                .map_err(|e| AiError::Transport(e.to_string()))?
        }
        AiProvider::OpenAiCompatible => {
            let client = openai::OpenAIConfig::new(config.api_key.clone())
                .with_base_url(normalize_openai_base_url(&config.endpoint))
                .connect(http);
            let agent = rig::AgentBuilder::new(client.chat(&config.model))
                .preamble(preamble)
                .temperature(request.temperature.unwrap_or(0.2) as f64)
                .max_tokens(request.max_tokens.unwrap_or(2048) as u64)
                .build();
            agent
                .prompt(prompt)
                .await
                .map_err(|e| AiError::Transport(e.to_string()))?
        }
    };
    Ok(AiChatResponse {
        text: response.output().to_string(),
        model: config.model.clone(),
        usage: None,
    })
}

/// 真实流式增量。reasoning 与最终文本分开，UI 可分别展示，绝不混成答案。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiDelta {
    /// "text" | "reasoning"
    pub kind: String,
    pub text: String,
}

/// 模型可调用的只读扫描能力。实现方位于依赖 services 的上层 crate，
/// 避免 cachepal-ai 反向依赖 cachepal-services。
pub trait AiScanProvider: Clone + Send + Sync + 'static {
    /// 返回最近一次扫描的脱敏事实；必要时触发一次真实扫描并等待完成。
    fn scan_facts(&self) -> impl Future<Output = Result<serde_json::Value, String>> + Send;
}

/// 唯一注册的 AI 工具：扫描并读取脱敏事实。不暴露路径、命令或清理能力。
pub const AI_SCAN_TOOL_NAME: &str = "scan_system_facts";

/// 带工具的 Agent 至少需要 2 次模型调用：发起工具调用、基于工具结果回答。
/// rig 0.47 起 `max_turns` 统计的是模型调用总数且默认 1，未配置会在工具
/// 返回后直接报 "reached the max turns limit of 1"。留出容错余量。
const AI_SCAN_MAX_TURNS: usize = 4;

#[derive(Clone)]
struct ScanFactsTool<P> {
    provider: P,
}

impl<P> Tool for ScanFactsTool<P>
where
    P: AiScanProvider,
{
    const NAME: &'static str = AI_SCAN_TOOL_NAME;
    type Args = serde_json::Value;
    type Output = serde_json::Value;
    type Error = AiError;

    fn description(&self) -> String {
        "扫描当前系统缓存并返回脱敏扫描事实（规则名、分类、体积、条目数、风险）。仅当用户询问当前系统状态且上下文没有事实数据时调用。该工具只读，不会清理或删除任何文件。".into()
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        })
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        _args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        self.provider
            .scan_facts()
            .await
            .map_err(AiError::Transport)
    }
}

/// 带只读扫描工具的流式 Agent。Rig 负责工具调用 → 等待结果 → 续跑分析，
/// 调用方只需消费同一个流。
pub fn chat_stream_with_scan<P>(
    config: &AiProviderConfig,
    request: AiChatRequest,
    provider: P,
) -> Result<rig::prelude::StreamingResult, AiError>
where
    P: AiScanProvider,
{
    if config.model.trim().is_empty() {
        return Err(AiError::Config("AI 模型不能为空".into()));
    }
    let preamble = system_prompt_from_messages(&request.messages);
    let prompt = request.user_content();
    let http = rig_http_client(config.timeout_ms)?;
    let tool = ScanFactsTool { provider };
    let stream = match config.provider {
        AiProvider::Ollama => {
            let client = ollama::OllamaConfig::new()
                .with_base_url(&config.endpoint)
                .with_api_key(config.api_key.clone())
                .connect(http);
            rig::AgentBuilder::new(client.completion(&config.model))
                .preamble(preamble)
                .temperature(request.temperature.unwrap_or(0.2) as f64)
                .max_tokens(request.max_tokens.unwrap_or(2048) as u64)
                .tool(tool)
                .default_max_turns(AI_SCAN_MAX_TURNS)
                .build()
                .prompt(prompt)
                .stream()
        }
        AiProvider::OpenAiCompatible => {
            let client = openai::OpenAIConfig::new(config.api_key.clone())
                .with_base_url(normalize_openai_base_url(&config.endpoint))
                .connect(http);
            rig::AgentBuilder::new(client.chat(&config.model))
                .preamble(preamble)
                .temperature(request.temperature.unwrap_or(0.2) as f64)
                .max_tokens(request.max_tokens.unwrap_or(2048) as u64)
                .tool(tool)
                .default_max_turns(AI_SCAN_MAX_TURNS)
                .build()
                .prompt(prompt)
                .stream()
        }
    };
    Ok(stream)
}

/// 无工具流式通道：解释等场景使用，模型永远不能触发任何工具。
pub fn chat_stream(
    config: &AiProviderConfig,
    request: AiChatRequest,
) -> Result<rig::prelude::StreamingResult, AiError> {
    if config.model.trim().is_empty() {
        return Err(AiError::Config("AI 模型不能为空".into()));
    }
    let preamble = system_prompt_from_messages(&request.messages);
    let prompt = request.user_content();
    let http = rig_http_client(config.timeout_ms)?;
    let stream = match config.provider {
        AiProvider::Ollama => {
            let client = ollama::OllamaConfig::new()
                .with_base_url(&config.endpoint)
                .with_api_key(config.api_key.clone())
                .connect(http);
            rig::AgentBuilder::new(client.completion(&config.model))
                .preamble(preamble)
                .temperature(request.temperature.unwrap_or(0.2) as f64)
                .max_tokens(request.max_tokens.unwrap_or(2048) as u64)
                .build()
                .prompt(prompt)
                .stream()
        }
        AiProvider::OpenAiCompatible => {
            let client = openai::OpenAIConfig::new(config.api_key.clone())
                .with_base_url(normalize_openai_base_url(&config.endpoint))
                .connect(http);
            rig::AgentBuilder::new(client.chat(&config.model))
                .preamble(preamble)
                .temperature(request.temperature.unwrap_or(0.2) as f64)
                .max_tokens(request.max_tokens.unwrap_or(2048) as u64)
                .build()
                .prompt(prompt)
                .stream()
        }
    };
    Ok(stream)
}

fn rig_http_client(timeout_ms: u64) -> Result<rig::http_client::ReqwestClient, AiError> {
    // 流式与非流式统一分钟级超时：扫描结果分析、长回答都可能需要数分钟。
    // 用户配置可更大；流式的提前终止由 ai_cancel 负责，不依赖 HTTP 超时。
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_millis(timeout_ms.max(AI_TIMEOUT_FLOOR_MS)))
        .build()
        .map(rig::http_client::ReqwestClient::from)
        .map_err(|e| AiError::Config(format!("无法创建 AI HTTP 客户端: {e}")))
}

fn normalize_openai_base_url(endpoint: &str) -> String {
    let endpoint = endpoint.trim().trim_end_matches('/');
    if endpoint.ends_with("/v1") {
        endpoint.to_string()
    } else {
        format!("{endpoint}/v1")
    }
}

fn system_prompt_from_messages(messages: &[AiMessageFront]) -> String {
    messages
        .iter()
        .filter(|m| m.role_str.eq_ignore_ascii_case("system"))
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// 解释命令：固定系统提示，只解释不决策。
/// 与 Go 版本保持一致：AI 只负责解释输出，不参与任何清理决策
pub async fn ai_explain(
    config: &AiProviderConfig,
    context: String,
) -> Result<AiChatResponse, AiError> {
    // 直接使用 vec![] 宏构造
    let messages = vec![
        AiMessageFront {
            role_str: "system".into(),
            content: explain_system_prompt(),
        },
        AiMessageFront {
            role_str: "user".into(),
            content: context,
        },
    ];

    chat(
        config,
        AiChatRequest {
            messages,
            temperature: None,
            max_tokens: None,
        },
    )
    .await
}

/// 系统提示：固定风格，永不偏离"AI 只建议不决策"的安全边界
pub fn explain_system_prompt() -> String {
    "你是 CachePal 的 AI 解释助手。你的任务是仅对扫描结果进行归因、解释和风险描述。\
     \n绝对禁止：\n- 建议执行任何清理操作\n- 直接删除或移动文件\n- 修改系统设置\n- 任何可能导致数据丢失的决策\n\
     \n你的输出格式：\n1. 风险等级分析 (7 级 Risk Model)\n2. 归因说明\n3. 对用户的建议 (仅信息层面，如：'你可以手动检查...')\n4. 无可操作的清理建议"
        .to_string()
}

/// 用于将前端的 AiMessage 转换为 rig 的 JSON 格式
impl From<&AiMessageFront> for serde_json::Value {
    fn from(m: &AiMessageFront) -> Self {
        serde_json::json!({
            "role": m.role_str,
            "content": m.content
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiChatRequest {
    pub messages: Vec<AiMessageFront>,
    #[serde(default)]
    pub temperature: Option<f32>,
    #[serde(default)]
    pub max_tokens: Option<u32>,
}

impl AiChatRequest {
    fn user_content(&self) -> String {
        self.messages
            .iter()
            .filter(|m| !m.role_str.eq_ignore_ascii_case("system"))
            .map(|m| format!("{}: {}", m.role_str, m.content))
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiChatResponse {
    pub text: String,
    pub model: String,
    #[serde(default)]
    pub usage: Option<AiUsage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiUsage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
}

#[derive(Debug)]
pub enum AiError {
    Config(String),
    Transport(String),
    Http(u16, String),
    InvalidResponse(String),
    Cancelled,
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(msg) => write!(f, "AI 配置错误: {msg}"),
            Self::Transport(msg) => write!(f, "AI 连接失败: {msg}"),
            Self::Http(code, msg) => write!(f, "AI 服务返回 {code}: {msg}"),
            Self::InvalidResponse(msg) => write!(f, "AI 响应无法解析: {msg}"),
            Self::Cancelled => write!(f, "AI 请求已取消"),
        }
    }
}

impl std::error::Error for AiError {}

//! AI 底座：统一的 OpenAI-compatible 聊天接口。
//! Ollama 用 `/v1/chat/completions`，OpenAI / 兼容服务也走同一协议。
//! 这里使用 Rig 进行 LLM 调度，统一多模型接口。
//! AI 对话/解释均通过 Rig Agent 实现，输出始终为只读建议。

use rig::providers::{ollama, openai};
use serde::{Deserialize, Serialize};
use std::fmt;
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

fn default_timeout_ms() -> u64 {
    8_000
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

fn rig_http_client(timeout_ms: u64) -> Result<rig::http_client::ReqwestClient, AiError> {
    reqwest::Client::builder()
        .timeout(Duration::from_millis(timeout_ms.max(100)))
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
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(msg) => write!(f, "AI 配置错误: {msg}"),
            Self::Transport(msg) => write!(f, "AI 连接失败: {msg}"),
            Self::Http(code, msg) => write!(f, "AI 服务返回 {code}: {msg}"),
            Self::InvalidResponse(msg) => write!(f, "AI 响应无法解析: {msg}"),
        }
    }
}

impl std::error::Error for AiError {}

//! AI 底座：统一的 OpenAI-compatible 聊天接口。
//! Ollama 用 `/v1/chat/completions`，OpenAI / 兼容服务也走同一协议。
//! 这里只提供传输与协议抽象，不参与清理决策。

use std::fmt;
use std::time::Duration;

use cachepal_core::CoreResult;
use serde::{Deserialize, Serialize};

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiChatRequest {
    pub messages: Vec<AiMessage>,
    #[serde(default)]
    pub temperature: Option<f32>,
    #[serde(default)]
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiUsage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiChatResponse {
    pub text: String,
    pub model: String,
    #[serde(default)]
    pub usage: Option<AiUsage>,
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

#[derive(Serialize)]
struct WireRequest<'a> {
    model: &'a str,
    messages: &'a [AiMessage],
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
}

#[derive(Deserialize)]
struct WireChoice {
    message: WireMessage,
}

#[derive(Deserialize)]
struct WireMessage {
    content: String,
}

#[derive(Deserialize)]
struct WireResponse {
    choices: Vec<WireChoice>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    usage: Option<WireUsage>,
}

#[derive(Deserialize)]
struct WireUsage {
    #[serde(default)]
    prompt_tokens: u64,
    #[serde(default)]
    completion_tokens: u64,
    #[serde(default)]
    total_tokens: u64,
}

fn endpoint_url(config: &AiProviderConfig) -> CoreResult<String> {
    let base = config.endpoint.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err(cachepal_core::CoreError::InvalidInput(
            "AI endpoint 不能为空".into(),
        ));
    }
    if config.model.trim().is_empty() {
        return Err(cachepal_core::CoreError::InvalidInput(
            "AI 模型名不能为空".into(),
        ));
    }
    Ok(format!("{base}/v1/chat/completions"))
}

/// 发送一次聊天请求；UI 侧只拿到纯文本，不接触 HTTP 细节。
pub async fn chat(
    config: &AiProviderConfig,
    request: AiChatRequest,
) -> Result<AiChatResponse, AiError> {
    let url = endpoint_url(config).map_err(|e| AiError::Config(e.to_string()))?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(config.timeout_ms))
        .build()
        .map_err(|e| AiError::Transport(e.to_string()))?;

    let mut req = client.post(url).json(&WireRequest {
        model: &config.model,
        messages: &request.messages,
        temperature: request.temperature,
        max_tokens: request.max_tokens,
    });
    if !config.api_key.is_empty() {
        req = req.bearer_auth(&config.api_key);
    }

    let response = req
        .send()
        .await
        .map_err(|e| AiError::Transport(e.to_string()))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| AiError::Transport(e.to_string()))?;
    if !status.is_success() {
        return Err(AiError::Http(status.as_u16(), body));
    }

    let wire: WireResponse =
        serde_json::from_str(&body).map_err(|e| AiError::InvalidResponse(e.to_string()))?;
    let text = wire
        .choices
        .first()
        .map(|c| c.message.content.clone())
        .unwrap_or_default();
    Ok(AiChatResponse {
        text,
        model: wire.model.unwrap_or_else(|| config.model.clone()),
        usage: wire.usage.map(|u| AiUsage {
            prompt_tokens: u.prompt_tokens,
            completion_tokens: u.completion_tokens,
            total_tokens: u.total_tokens,
        }),
    })
}

/// 缓存解释用的固定系统提示：只解释，不替用户做删除决策。
pub fn explain_system_prompt() -> String {
    [
        "你是 CachePal 的本地缓存解释助手。",
        "只根据用户提供的事实解释缓存是什么、用途、删除风险与保留影响。",
        "不要给出删除建议，不要编造路径之外的信息；回答控制在四句话以内。",
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_is_decision_free() {
        let prompt = explain_system_prompt();
        assert!(prompt.contains("不要给出删除建议"));
    }

    #[test]
    fn endpoint_normalizes_trailing_slash() {
        let config = AiProviderConfig {
            provider: AiProvider::Ollama,
            endpoint: "http://127.0.0.1:11434/".into(),
            model: "qwen3".into(),
            api_key: String::new(),
            timeout_ms: 8_000,
        };
        assert_eq!(
            endpoint_url(&config).unwrap(),
            "http://127.0.0.1:11434/v1/chat/completions"
        );
    }
}

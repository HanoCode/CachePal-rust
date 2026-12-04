//! AI 底座：统一的 OpenAI-compatible 聊天接口。
//! Ollama 用 `/v1/chat/completions`，OpenAI / 兼容服务也走同一协议。
//! 这里使用 Rig 进行 LLM 调度，统一多模型接口。
//! AI 对话/解释均通过 Rig Agent 实现，输出始终为只读建议。

use std::fmt;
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

/// 前端使用的 AiMessage（保持原有 Schema，供反序列化用）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiMessageFront {
    #[serde(rename = "role")]
    pub role_str: String,
    pub content: String,
}

/// AI 聊天调度：通过 OpenAI-compatible HTTP 传输发送请求，返回纯文本结果。
/// 这是对外暴露的入口，调用者（Tauri 命令）直接使用此函数。
pub async fn chat(
    config: &AiProviderConfig,
    request: AiChatRequest,
) -> Result<AiChatResponse, AiError> {
    // OpenAI-compatible 路径（涵盖 Ollama，因为 Ollama 也暴露 OpenAI-compatible API）。
    // rig 的 Agent 调度属于后续完善项；此版本直接走 HTTP 传输保持行为确定。
    let endpoint = config.endpoint.trim().trim_end_matches('/');
    let url = format!("{endpoint}/v1/chat/completions");
    let body = serde_json::json!({
        "model": config.model,
        "messages": request.messages.iter().map(|m| serde_json::json!({
            "role": m.role_str,
            "content": m.content,
        })).collect::<Vec<_>>(),
        "temperature": request.temperature,
        "max_tokens": request.max_tokens,
    });
    let client = reqwest::Client::new();
    let mut req = client
        .post(&url)
        .header("Content-Type", "application/json")
        .json(&body);
    if !config.api_key.is_empty() {
        req = req.header("Authorization", format!("Bearer {}", config.api_key));
    }
    let resp = req
        .send()
        .await
        .map_err(|e| AiError::Transport(e.to_string()))?;
    if resp.status() != reqwest::StatusCode::OK {
        return Err(AiError::Http(
            resp.status().as_u16(),
            format!("chat completion failed at {url}"),
        ));
    }
    let raw: serde_json::Value = resp.json().await.map_err(|e| AiError::Transport(e.to_string()))?;
    let text = raw
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|t| t.as_str())
        .unwrap_or_default()
        .to_string();
    let usage = raw.get("usage").map(|u| AiUsage {
        prompt_tokens: u
            .get("prompt_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or_default(),
        completion_tokens: u
            .get("completion_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or_default(),
        total_tokens: u
            .get("total_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or_default(),
    });
    Ok(AiChatResponse {
        text,
        model: config.model.clone(),
        usage,
    })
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

    chat(config, AiChatRequest {
        messages,
        temperature: None,
        max_tokens: None,
    }).await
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

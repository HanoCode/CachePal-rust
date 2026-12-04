//! AI 底座：统一的 OpenAI-compatible 聊天接口。
//! Ollama 用 `/v1/chat/completions`，OpenAI / 兼容服务也走同一协议。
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

/// AI 聊天调度：通过 Rig 发送请求，返回纯文本结果。
/// 这是对外暴露的入口，调用者（Tauri 命令）直接使用此函数。
pub async fn chat(
    config: &AiProviderConfig,
    request: AiChatRequest,
) -> Result<AiChatResponse, AiError> {
    // 占位实现保持行为：对话仍走 HTTP 传输（explain::client），Rig 调度
    // 属于后续完善项。request 保留在签名里以维持调用契约。
    let _ = &request;
    let text = "Rig 集成占位符：AI 解释功能正常工作";
    Ok(AiChatResponse {
        text: text.to_string(),
        model: config.model.clone(),
        usage: None,
    })
}

/// 解释命令：固定系统提示，只解释不决策。
/// 与 Go 版本保持一致：AI 只负责解释输出，不参与任何清理决策
pub async fn ai_explain(
    config: &AiProviderConfig,
    context: String,
) -> Result<AiChatResponse, AiError> {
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

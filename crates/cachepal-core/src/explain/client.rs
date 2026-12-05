//! AI 传输层：Ollama `/api/generate` 与 OpenAI-compatible `/v1/chat/completions`。
//! 端点校验在发请求前执行：公网 http 会把 API Key 明文发出，直接拒绝。
//! Temperature/MaxTokens 为 None 时字段从请求体中整体省略（provider 默认）。

use super::{
    AiExplainContext, Explanation, Result, Status, cap_text, four_part_prompt, validate_explanation,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::result::Result as StdResult;
use std::time::Duration;

const MAX_RESPONSE_BYTES: usize = 64 * 1024;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Default)]
pub struct AiClient {
    /// ollama | openai-compatible
    pub provider: String,
    pub endpoint: String,
    pub model: String,
    /// 可选；仅发送到用户配置的 endpoint。
    pub api_key: String,
    /// default | disabled（空 = default）
    pub reasoning: String,
    pub temperature: Option<f64>,
    pub max_tokens: Option<i64>,
    pub timeout: Option<Duration>,
    pub headers: Vec<(String, String)>,
}

/// 流式分片：reasoning 永远不会成为最终答案文本。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Delta {
    /// "text" | "reasoning"
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct StreamUsage {
    pub prompt_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
}

/// 校验 AI 端点：只接受 http/https；http 仅限本机回环；禁止内嵌凭据。
pub fn validate_endpoint(raw: &str) -> StdResult<(), String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("AI 端点为空".into());
    }
    let url = match parse_url(raw) {
        Some(u) => u,
        None => return Err("AI 端点不是合法的 URL".into()),
    };
    let (scheme, host, userinfo) = url;
    if host.is_empty() {
        return Err("AI 端点必须包含主机名，例如 http://127.0.0.1:11434".into());
    }
    if !userinfo.is_empty() {
        return Err("AI 端点不得内嵌用户名或密码".into());
    }
    match scheme.as_str() {
        "https" => Ok(()),
        "http" => {
            if is_loopback_host(&host) {
                Ok(())
            } else {
                Err("公网 AI 端点必须使用 HTTPS：http 会把 API Key 与请求内容明文发到网络上".into())
            }
        }
        _ => Err("AI 端点只支持 http / https".into()),
    }
}

/// 极简 URL 解析：scheme://[userinfo@]host[:port]/path
fn parse_url(raw: &str) -> Option<(String, String, String)> {
    let (scheme, rest) = raw.split_once("://")?;
    if scheme.is_empty() {
        return None;
    }
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let (userinfo, hostport) = match authority.rsplit_once('@') {
        Some((u, h)) => (u, h),
        None => ("", authority),
    };
    // 去掉端口再交给回环判定，否则 "localhost:11434" 会被当成公网地址。
    let host = if let Some(inner) = hostport.strip_prefix('[') {
        match inner.split_once(']') {
            Some((ip, _)) => format!("[{ip}]"),
            None => hostport.to_string(),
        }
    } else {
        match hostport.rsplit_once(':') {
            Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
                h.to_string()
            }
            _ => hostport.to_string(),
        }
    };
    Some((
        scheme.to_ascii_lowercase(),
        host,
        userinfo.to_string(),
    ))
}

/// 拼接 completions 地址；Base URL 已含 /v1 时不再重复，与 Rig 侧口径一致。
fn completion_url(endpoint: &str, provider: &str) -> String {
    let base = endpoint.trim().trim_end_matches('/');
    if provider == "openai-compatible" {
        if base.ends_with("/v1") {
            format!("{base}/chat/completions")
        } else {
            format!("{base}/v1/chat/completions")
        }
    } else {
        format!("{base}/api/generate")
    }
}

fn is_loopback_host(host: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host == "localhost" || host == "::1" {
        return true;
    }
    let inner = host.trim_start_matches('[').trim_end_matches(']');
    inner
        .parse::<std::net::IpAddr>()
        .map(|ip| ip.is_loopback())
        .unwrap_or(false)
}

fn expand_header_value(v: &str, now_ms: i64, uuid: &str) -> String {
    v.replace("{uuid}", uuid)
        .replace("{timestamp}", &now_ms.to_string())
}

fn request_uuid() -> String {
    use std::fmt::Write;
    let mut b = [0u8; 16];
    if getrandom_bytes(&mut b).is_err() {
        return "0".into();
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let mut out = String::new();
    for (i, chunk) in b.chunks(2).enumerate().take(8) {
        if i == 4 || i == 6 {
            out.push('-');
        }
        let _ = write!(out, "{:02x}", chunk[0]);
        let _ = write!(out, "{:02x}", chunk[1]);
    }
    out
}

fn getrandom_bytes(buf: &mut [u8]) -> std::io::Result<()> {
    let mut f = std::fs::File::open("/dev/urandom")?;
    use std::io::Read;
    f.read_exact(buf)
}

impl AiClient {
    fn reasoning_disabled(&self) -> bool {
        self.reasoning == "disabled"
    }

    fn http(&self) -> StdResult<reqwest::blocking::Client, String> {
        reqwest::blocking::Client::builder()
            .timeout(self.timeout.unwrap_or(DEFAULT_TIMEOUT))
            .build()
            .map_err(|e| e.to_string())
    }

    /// 请求四段式解释；失败返回 None，调用方回退规则文案。
    pub fn explain(&self, m: &AiExplainContext) -> Option<Explanation> {
        if self.model.is_empty() {
            return None;
        }
        let prompt = four_part_prompt(m);
        let temperature = self.temperature;
        let max_tokens = self.max_tokens;
        let payload = if self.provider == "openai-compatible" {
            let mut body = json!({
                "model": self.model,
                "stream": false,
                "messages": [
                    {"role": "system", "content": "你是 CachePal 的缓存解释助手。只解释事实、风险和保留影响，不给清理建议，不输出可执行命令。"},
                    {"role": "user", "content": prompt},
                ],
            });
            if let Some(t) = temperature {
                body["temperature"] = json!(t);
            }
            if let Some(n) = max_tokens {
                body["max_tokens"] = json!(n);
            }
            if self.reasoning_disabled() {
                body["thinking"] = json!({"type": "disabled"});
                body["enable_thinking"] = json!(false);
            }
            body
        } else {
            let mut options = json!({});
            if let Some(t) = temperature {
                options["temperature"] = json!(t);
            }
            if let Some(n) = max_tokens {
                options["num_predict"] = json!(n);
            }
            json!({
                "model": self.model,
                "prompt": prompt,
                "stream": false,
                "format": "json",
                "options": options,
            })
        };
        let url = completion_url(&self.endpoint, &self.provider);
        if validate_endpoint(&self.endpoint).is_err() {
            return None;
        }
        let client = self.http().ok()?;
        let mut req = client
            .post(&url)
            .header("Content-Type", "application/json")
            .json(&payload);
        let key = self.api_key.trim();
        if !key.is_empty() {
            req = req.header("Authorization", format!("Bearer {key}"));
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        for (name, value) in &self.headers {
            let name = name.trim();
            if name.is_empty()
                || name.eq_ignore_ascii_case("Authorization")
                || name.eq_ignore_ascii_case("Content-Type")
            {
                continue; // 内建头不可被覆盖
            }
            req = req.header(name, expand_header_value(value, now_ms, &request_uuid()));
        }
        let resp = req.send().ok()?;
        if resp.status() != reqwest::StatusCode::OK {
            return None;
        }
        let bytes = resp.bytes().ok()?;
        if bytes.len() > MAX_RESPONSE_BYTES {
            return None;
        }
        let raw: Value = serde_json::from_slice(&bytes).ok()?;
        let content = if self.provider == "openai-compatible" {
            raw.get("choices")?
                .get(0)?
                .get("message")?
                .get("content")?
                .as_str()?
                .to_string()
        } else {
            raw.get("response")?.as_str()?.to_string()
        };
        let mut parsed: Explanation = serde_json::from_str(&content).ok()?;
        parsed.what = cap_text(&parsed.what, 80);
        parsed.purpose = cap_text(&parsed.purpose, 80);
        parsed.risk = cap_text(&parsed.risk, 80);
        parsed.keep_impact = cap_text(&parsed.keep_impact, 80);
        if !validate_explanation(&parsed) {
            return None;
        }
        parsed.source = "ai".into();
        Some(parsed)
    }

    /// 流式解释：增量经 onDelta 转发；流结束后才解析并校验四段式。
    pub fn explain_stream(
        &self,
        m: &AiExplainContext,
        mut on_delta: impl FnMut(&Delta),
        cancelled: &dyn Fn() -> bool,
    ) -> (Explanation, StreamUsage, Result) {
        if self.model.is_empty() {
            return (
                Explanation::default(),
                StreamUsage::default(),
                Result {
                    status: Status::NotConfigured,
                    err: "未配置模型".into(),
                    ..Result::default()
                },
            );
        }
        let prompt = four_part_prompt(m);
        let payload = if self.provider == "openai-compatible" {
            let mut body = json!({
                "model": self.model,
                "stream": true,
                "stream_options": {"include_usage": true},
                "messages": [
                    {"role": "system", "content": "你是 CachePal 的缓存解释助手。只解释事实、风险和保留影响，不给清理建议，不输出可执行命令。"},
                    {"role": "user", "content": prompt},
                ],
            });
            if let Some(t) = self.temperature {
                body["temperature"] = json!(t);
            }
            if let Some(n) = self.max_tokens {
                body["max_tokens"] = json!(n);
            }
            if self.reasoning_disabled() {
                body["thinking"] = json!({"type": "disabled"});
                body["enable_thinking"] = json!(false);
            }
            body
        } else {
            let mut options = json!({});
            if let Some(t) = self.temperature {
                options["temperature"] = json!(t);
            }
            if let Some(n) = self.max_tokens {
                options["num_predict"] = json!(n);
            }
            json!({
                "model": self.model,
                "prompt": prompt,
                "stream": true,
                "format": "json",
                "options": options,
            })
        };
        let url = completion_url(&self.endpoint, &self.provider);
        if let Err(e) = validate_endpoint(&self.endpoint) {
            return (
                Explanation::default(),
                StreamUsage::default(),
                Result {
                    status: Status::Connection,
                    err: format!("AI 端点不安全：{e}"),
                    ..Result::default()
                },
            );
        }
        let client = match self.http() {
            Ok(c) => c,
            Err(_) => {
                return (
                    Explanation::default(),
                    StreamUsage::default(),
                    Result {
                        status: Status::Connection,
                        err: "无法连接 AI 服务".into(),
                        ..Result::default()
                    },
                );
            }
        };
        let mut req = client
            .post(&url)
            .header("Content-Type", "application/json")
            .json(&payload);
        let key = self.api_key.trim();
        if !key.is_empty() {
            req = req.header("Authorization", format!("Bearer {key}"));
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        for (name, value) in &self.headers {
            let name = name.trim();
            if name.is_empty()
                || name.eq_ignore_ascii_case("Authorization")
                || name.eq_ignore_ascii_case("Content-Type")
            {
                continue;
            }
            req = req.header(name, expand_header_value(value, now_ms, &request_uuid()));
        }
        let resp = match req.send() {
            Ok(r) => r,
            Err(_) => {
                let status = if cancelled() {
                    Status::Cancelled
                } else {
                    Status::Connection
                };
                let err = if cancelled() {
                    "已取消"
                } else {
                    "无法连接 AI 服务"
                };
                return (
                    Explanation::default(),
                    StreamUsage::default(),
                    Result {
                        status,
                        err: err.into(),
                        ..Result::default()
                    },
                );
            }
        };
        if resp.status() != reqwest::StatusCode::OK {
            return (
                Explanation::default(),
                StreamUsage::default(),
                Result {
                    status: Status::Quota,
                    err: format!("服务返回 {}", resp.status().as_u16()),
                    ..Result::default()
                },
            );
        }
        let openai = self.provider == "openai-compatible";
        let mut state = StreamState::default();
        use std::io::Read;
        let mut reader = BufReaderCompat(resp);
        let mut buf = [0u8; 64 * 1024];
        loop {
            if cancelled() {
                return (
                    Explanation::default(),
                    state.usage,
                    Result {
                        status: Status::Cancelled,
                        err: "已取消".into(),
                        ..Result::default()
                    },
                );
            }
            let n = match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(_) => break,
            };
            if let Err(e) = state.feed(&buf[..n], openai, &mut on_delta) {
                let (status, err) = match e.as_str() {
                    "output_limit" => (Status::InvalidResponse, "输出超限"),
                    "provider_error" => (Status::Unknown, "服务返回错误"),
                    _ => (Status::Unknown, "解析失败"),
                };
                return (
                    Explanation::default(),
                    state.usage,
                    Result {
                        status,
                        err: err.into(),
                        ..Result::default()
                    },
                );
            }
        }
        let text = state.text.clone();
        if text.trim().is_empty() {
            return (
                Explanation::default(),
                state.usage,
                Result {
                    status: Status::EmptyResponse,
                    err: "模型没有返回内容".into(),
                    ..Result::default()
                },
            );
        }
        let mut parsed: Explanation = match serde_json::from_str(&text) {
            Ok(p) => p,
            Err(_) => {
                return (
                    Explanation::default(),
                    state.usage,
                    Result {
                        status: Status::InvalidResponse,
                        err: "输出不是合法的四段式 JSON".into(),
                        ..Result::default()
                    },
                );
            }
        };
        parsed.what = cap_text(&parsed.what, 80);
        parsed.purpose = cap_text(&parsed.purpose, 80);
        parsed.risk = cap_text(&parsed.risk, 80);
        parsed.keep_impact = cap_text(&parsed.keep_impact, 80);
        if !validate_explanation(&parsed) {
            return (
                Explanation::default(),
                state.usage,
                Result {
                    status: Status::InvalidResponse,
                    err: "输出含执行建议，已丢弃".into(),
                    ..Result::default()
                },
            );
        }
        parsed.source = "ai".into();
        (
            parsed,
            state.usage,
            Result {
                status: Status::Ok,
                ..Result::default()
            },
        )
    }
}

struct BufReaderCompat(reqwest::blocking::Response);
impl std::io::Read for BufReaderCompat {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        // reqwest blocking Response 实现了 Read。
        std::io::Read::read(&mut self.0, buf)
    }
}

/// 设置页连通性探测：发一条极短流式请求，拿到首个响应字节即视为连通。
/// 不走四段式解释、不等待流结束，避免慢模型把设置页拖到超时。
pub fn probe_connection(client: &AiClient) -> StdResult<(), String> {
    validate_endpoint(&client.endpoint)?;
    if client.model.trim().is_empty() {
        return Err("未配置模型".into());
    }
    let url = completion_url(&client.endpoint, &client.provider);
    let http = client.http()?;
    let payload = if client.provider == "openai-compatible" {
        json!({
            "model": client.model,
            "stream": true,
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "只回复：OK"}],
        })
    } else {
        json!({"model": client.model, "prompt": "ping", "stream": true})
    };
    let mut req = http
        .post(&url)
        .header("Content-Type", "application/json")
        .json(&payload);
    let key = client.api_key.trim();
    if !key.is_empty() {
        req = req.header("Authorization", format!("Bearer {key}"));
    }
    let resp = req.send().map_err(|e| format!("无法连接 AI 服务: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("服务返回 {}", resp.status().as_u16()));
    }
    let mut reader = BufReaderCompat(resp);
    let mut buf = [0u8; 4096];
    match std::io::Read::read(&mut reader, &mut buf) {
        Ok(0) => Err("服务返回空响应".into()),
        Ok(_) => Ok(()),
        Err(e) => Err(format!("读取响应失败: {e}")),
    }
}

#[derive(Default)]
struct StreamState {
    text: String,
    reasoning: String,
    usage: StreamUsage,
    done: bool,
}

const MAX_STREAM_WIRE_BYTES: usize = 4 << 20;
const MAX_TEXT_BYTES: usize = 64 << 10;
const MAX_REASONING_BYTES: usize = 256 << 20;

impl StreamState {
    fn feed(
        &mut self,
        chunk: &[u8],
        openai: bool,
        emit: &mut dyn FnMut(&Delta),
    ) -> StdResult<(), String> {
        if self.text.len() + self.reasoning.len() > MAX_STREAM_WIRE_BYTES {
            return Err("output_limit".into());
        }
        let chunk = String::from_utf8_lossy(chunk);
        for raw_line in chunk.split('\n') {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if openai {
                self.feed_sse_line(line, emit)?;
            } else {
                self.feed_ndjson_line(line, emit)?;
            }
        }
        Ok(())
    }

    fn feed_sse_line(&mut self, line: &str, emit: &mut dyn FnMut(&Delta)) -> StdResult<(), String> {
        if line == "data: [DONE]" || line.ends_with("data: [DONE]") {
            self.done = true;
            return Ok(());
        }
        let Some(data) = line.strip_prefix("data:") else {
            return Ok(());
        };
        let data = data.trim();
        if data.is_empty() {
            return Ok(());
        }
        if data == "[DONE]" {
            self.done = true;
            return Ok(());
        }
        let Ok(frame) = serde_json::from_str::<Value>(data) else {
            return Ok(()); // 心跳或无法解析的分片直接跳过
        };
        if frame.get("error").map(|e| !e.is_null()).unwrap_or(false) {
            return Err("provider_error".into());
        }
        if let Some(usage) = frame.get("usage") {
            self.usage.prompt_tokens = usage
                .get("prompt_tokens")
                .and_then(Value::as_i64)
                .or(self.usage.prompt_tokens);
            self.usage.completion_tokens = usage
                .get("completion_tokens")
                .and_then(Value::as_i64)
                .or(self.usage.completion_tokens);
        }
        if let Some(choices) = frame.get("choices").and_then(Value::as_array) {
            for ch in choices {
                if ch
                    .get("finish_reason")
                    .map(|f| !f.is_null())
                    .unwrap_or(false)
                {
                    self.done = true;
                }
                let delta = ch.get("delta");
                if let Some(reasoning) = delta
                    .and_then(|d| d.get("reasoning_content"))
                    .and_then(Value::as_str)
                {
                    if self.reasoning.len() <= MAX_REASONING_BYTES {
                        self.reasoning.push_str(reasoning);
                        emit(&Delta {
                            kind: "reasoning".into(),
                            text: reasoning.into(),
                        });
                    }
                } else if let Some(reasoning) = delta
                    .and_then(|d| d.get("reasoning"))
                    .and_then(Value::as_str)
                    && self.reasoning.len() <= MAX_REASONING_BYTES
                {
                    self.reasoning.push_str(reasoning);
                    emit(&Delta {
                        kind: "reasoning".into(),
                        text: reasoning.into(),
                    });
                }
                if let Some(content) = delta.and_then(|d| d.get("content")).and_then(Value::as_str)
                    && !content.is_empty()
                {
                    if self.text.len() > MAX_TEXT_BYTES {
                        return Err("output_limit".into());
                    }
                    self.text.push_str(content);
                    emit(&Delta {
                        kind: "text".into(),
                        text: content.into(),
                    });
                }
            }
        }
        Ok(())
    }

    fn feed_ndjson_line(
        &mut self,
        line: &str,
        emit: &mut dyn FnMut(&Delta),
    ) -> StdResult<(), String> {
        let Ok(frame) = serde_json::from_str::<Value>(line) else {
            return Ok(());
        };
        if frame
            .get("error")
            .and_then(Value::as_str)
            .map(|e| !e.is_empty())
            .unwrap_or(false)
        {
            return Err("provider_error".into());
        }
        if let Some(n) = frame.get("prompt_eval_count").and_then(Value::as_i64) {
            self.usage.prompt_tokens = Some(n);
        }
        if let Some(n) = frame.get("eval_count").and_then(Value::as_i64) {
            self.usage.completion_tokens = Some(n);
        }
        if let Some(response) = frame.get("response").and_then(Value::as_str)
            && !response.is_empty()
        {
            if self.text.len() > MAX_TEXT_BYTES {
                return Err("output_limit".into());
            }
            self.text.push_str(response);
            emit(&Delta {
                kind: "text".into(),
                text: response.into(),
            });
        }
        if frame.get("done").and_then(Value::as_bool).unwrap_or(false) {
            self.done = true;
        }
        Ok(())
    }
}

/// 摘要请求：非流式，文本过 validate_summary 后返回。
pub fn summary_text(
    client: &AiClient,
    prompt: String,
    system: &str,
    validate: impl Fn(&str) -> bool,
) -> Option<String> {
    if client.model.is_empty() {
        return None;
    }
    let payload = if client.provider == "openai-compatible" {
        json!({
            "model": client.model,
            "stream": false,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": prompt},
            ],
        })
    } else {
        json!({
            "model": client.model,
            "prompt": format!("{system}\n\n{prompt}"),
            "stream": false,
            "format": "json",
        })
    };
    let url = completion_url(&client.endpoint, &client.provider);
    if validate_endpoint(&client.endpoint).is_err() {
        return None;
    }
    let http = client.http().ok()?;
    let mut req = http
        .post(&url)
        .header("Content-Type", "application/json")
        .json(&payload);
    let key = client.api_key.trim();
    if !key.is_empty() {
        req = req.header("Authorization", format!("Bearer {key}"));
    }
    let resp = req.send().ok()?;
    if resp.status() != reqwest::StatusCode::OK {
        return None;
    }
    let raw: Value = resp.json().ok()?;
    let content = if client.provider == "openai-compatible" {
        raw.get("choices")?
            .get(0)?
            .get("message")?
            .get("content")?
            .as_str()?
            .to_string()
    } else {
        raw.get("response")?.as_str()?.to_string()
    };
    let trimmed = content.trim().to_string();
    if !validate(&trimmed) {
        return None;
    }
    Some(trimmed)
}

/// 供 startup / system_analysis 使用的公共文本请求。
pub fn ask_text(client: &AiClient, system: &str, prompt: &str, json_mode: bool) -> Option<String> {
    let validate = |s: &str| {
        if s.is_empty() {
            return false;
        }
        if json_mode {
            serde_json::from_str::<Value>(s).is_ok()
        } else {
            true
        }
    };
    summary_text(client, prompt.to_string(), system, validate)
}

#[cfg(test)]
mod tests {
    use super::{completion_url, validate_endpoint};

    #[test]
    fn loopback_endpoints_with_port_allow_http() {
        for raw in [
            "http://localhost:20128/v1",
            "http://127.0.0.1:11434",
            "http://[::1]:11434/v1",
            "http://localhost:11434/",
        ] {
            assert!(validate_endpoint(raw).is_ok(), "应放行回环地址: {raw}");
        }
    }

    #[test]
    fn public_http_still_rejected() {
        for raw in ["http://api.example.com/v1", "http://192.168.1.10:8080/v1"] {
            let err = validate_endpoint(raw).unwrap_err();
            assert!(err.contains("HTTPS"), "应拒绝公网 http: {raw}");
        }
        assert!(validate_endpoint("https://api.example.com/v1").is_ok());
        assert!(validate_endpoint("http://user:pw@localhost:11434").is_err());
    }

    #[test]
    fn completion_url_does_not_duplicate_v1() {
        assert_eq!(
            completion_url("http://localhost:20128/v1", "openai-compatible"),
            "http://localhost:20128/v1/chat/completions"
        );
        assert_eq!(
            completion_url("http://localhost:20128/v1/", "openai-compatible"),
            "http://localhost:20128/v1/chat/completions"
        );
        assert_eq!(
            completion_url("http://localhost:20128", "openai-compatible"),
            "http://localhost:20128/v1/chat/completions"
        );
        assert_eq!(
            completion_url("http://127.0.0.1:11434", "ollama"),
            "http://127.0.0.1:11434/api/generate"
        );
    }
}

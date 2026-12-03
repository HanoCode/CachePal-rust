//! 服务分派层：前端所有 Wails 风格调用统一从这里进入。
//! 已实现的调用返回 Value，未移植的调用返回 NotImplemented，
//! 前端据此决定使用真实结果还是只读 fixture。

pub mod disk;
pub mod fileanalysis;
pub mod engine;

use cachepal_ai::AiProvider;
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ServiceEnvelope {
    Value { value: Value },
    NotImplemented,
}

impl ServiceEnvelope {
    pub fn value(value: Value) -> Self {
        Self::Value { value }
    }
}

/// 按调用名分派。阶段 B 方法先走真实引擎；其余仍返回 NotImplemented。
pub fn dispatch(call: &str, args: Vec<Value>) -> ServiceEnvelope {
    if call.starts_with("LargeFilesService.") || call.starts_with("DuplicatesService.")
        || call.starts_with("InstallerService.") || call.starts_with("CustomCleanupService.") {
        if let Some(value) = fileanalysis::dispatch(call, args.clone()) {
            return ServiceEnvelope::value(value);
        }
    }
    if call.starts_with("DiskAnalysisService.") {
        if let Some(value) = disk::dispatch(call, args.clone()) {
            return ServiceEnvelope::value(value);
        }
    }
    if let Ok(mut guard) = engine::engine().lock() {
        if let Some(value) = guard.dispatch(call, args.clone()) {
            return ServiceEnvelope::value(value);
        }
    }
    match call {
        "app.metadata" => ServiceEnvelope::value(json!({
            "name": "CachePal",
            "edition": "rust",
            "version": env!("CARGO_PKG_VERSION"),
        })),
        "ai.providers" => ServiceEnvelope::value(json!([
            AiProvider::Ollama,
            AiProvider::OpenAiCompatible,
        ])),
        "core.ping" => ServiceEnvelope::value(json!({
            "ok": true,
            "echo": args.first().cloned().unwrap_or(Value::Null),
        })),
        _ => ServiceEnvelope::NotImplemented,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_calls_are_explicitly_unimplemented() {
        let result = dispatch("Unknown.Service", vec![]);
        let json = serde_json::to_value(result).unwrap();
        assert_eq!(json["kind"], "notImplemented");
    }

    #[test]
    fn implemented_call_returns_value() {
        let result = dispatch("core.ping", vec![json!("hi")]);
        let json = serde_json::to_value(result).unwrap();
        assert_eq!(json["kind"], "value");
        assert_eq!(json["value"]["echo"], "hi");
    }
}

//! MCP 声明只读盘点。
//!
//! 这里只读取 Claude Desktop 的配置结构，不读取 env 的值，也不把结果转换为
//! 清理候选。第一版故意只覆盖这一种配置文件，避免把不同客户端的语义混在一起。

use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerDeclaration {
    pub name: String,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub env_keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpDeclarations {
    pub source: String,
    pub config_path: String,
    pub available: bool,
    pub servers: Vec<McpServerDeclaration>,
    pub error: Option<String>,
}

pub fn claude_desktop_config_path(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    let path = home.join("Library/Application Support/Claude/claude_desktop_config.json");
    #[cfg(target_os = "windows")]
    let path = home.join("AppData/Roaming/Claude/claude_desktop_config.json");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let path = home.join(".config/Claude/claude_desktop_config.json");
    path
}

pub fn scan_claude_desktop(home: &Path) -> McpDeclarations {
    let path = claude_desktop_config_path(home);
    let base = McpDeclarations {
        source: "claude_desktop_config.json".into(),
        config_path: path.to_string_lossy().into_owned(),
        available: false,
        servers: Vec::new(),
        error: None,
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return base;
    };
    let Ok(root) = serde_json::from_str::<Value>(&raw) else {
        return McpDeclarations {
            error: Some("配置文件不是有效 JSON".into()),
            ..base
        };
    };
    let mut out = McpDeclarations {
        available: true,
        ..base
    };
    let Some(servers) = root.get("mcpServers").and_then(Value::as_object) else {
        return out;
    };
    for (name, value) in servers {
        let Some(server) = value.as_object() else {
            continue;
        };
        let command = server
            .get("command")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let args = server
            .get("args")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let mut env_keys: Vec<String> = server
            .get("env")
            .and_then(Value::as_object)
            .map(|env| env.keys().cloned().collect())
            .unwrap_or_default();
        env_keys.sort();
        out.servers.push(McpServerDeclaration {
            name: name.clone(),
            command,
            args,
            env_keys,
        });
    }
    out.servers.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_config_is_available_but_empty() {
        let result = scan_claude_desktop(Path::new("/definitely/missing"));
        assert!(!result.available);
        assert!(result.servers.is_empty());
    }
}

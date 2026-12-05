//! 本地操作台账与声明式权限矩阵。
//!
//! 台账只记录操作元数据，不记录路径中的凭据或文件内容。每条记录独立 JSONL
//! 追加；读取时跳过损坏行，避免一条损坏记录阻塞设置页、CLI 和 MCP。

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    ReadOnly,
    UserConfirm,
    Privileged,
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRule {
    pub operation: String,
    pub mode: PermissionMode,
    pub reversible: bool,
    pub default_enabled: bool,
    pub note: String,
}

pub fn permission_matrix() -> Vec<PermissionRule> {
    vec![
        rule(
            "clean.safe",
            PermissionMode::UserConfirm,
            true,
            true,
            "安全规则可移入隔离区",
        ),
        rule(
            "clean.protected",
            PermissionMode::Disabled,
            false,
            false,
            "保护项不可清理",
        ),
        rule(
            "startup.toggle",
            PermissionMode::UserConfirm,
            true,
            true,
            "仅可切换且状态已知的启动项",
        ),
        rule(
            "process.terminate",
            PermissionMode::UserConfirm,
            false,
            false,
            "需 PID 重校验并拒绝系统/自身/agent 进程",
        ),
        rule(
            "system.optimize",
            PermissionMode::UserConfirm,
            true,
            false,
            "先读后写，逐项可回滚",
        ),
        rule(
            "privacy.clean",
            PermissionMode::UserConfirm,
            true,
            false,
            "敏感数据必须二次确认",
        ),
        rule(
            "mcp.delete",
            PermissionMode::Disabled,
            true,
            false,
            "仅 GUI 显式授权后开放",
        ),
    ]
}

fn rule(
    operation: &str,
    mode: PermissionMode,
    reversible: bool,
    enabled: bool,
    note: &str,
) -> PermissionRule {
    PermissionRule {
        operation: operation.into(),
        mode,
        reversible,
        default_enabled: enabled,
        note: note.into(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditRecord {
    pub id: String,
    pub at: String,
    pub operation: String,
    pub subject: String,
    pub impact: String,
    pub reversible: bool,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn append(path: &Path, mut record: AuditRecord) -> Result<(), String> {
    if record.id.is_empty() {
        record.id = format!(
            "audit-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        );
    }
    if record.at.is_empty() {
        record.at = chrono::Utc::now().to_rfc3339();
    }
    let Some(parent) = path.parent() else {
        return Err("audit path has no parent".into());
    };
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let line = serde_json::to_string(&record).map_err(|e| e.to_string())? + "\n";
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    file.sync_data().map_err(|e| e.to_string())
}

pub fn read(path: &Path) -> Vec<AuditRecord> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

pub fn clear(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn default_path(home: &Path) -> PathBuf {
    home.join(".cachepal/audit/operations.jsonl")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_lines_do_not_hide_valid_records() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audit.jsonl");
        let record = AuditRecord {
            id: "1".into(),
            at: "now".into(),
            operation: "x".into(),
            subject: "y".into(),
            impact: "z".into(),
            reversible: true,
            outcome: "ok".into(),
            error: None,
        };
        append(&path, record).unwrap();
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"broken\n")
            .unwrap();
        assert_eq!(read(&path).len(), 1);
    }
}

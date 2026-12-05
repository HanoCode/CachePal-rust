//! 跨设备只读快照：文件导出/导入，不建立网络面。

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub schema_version: u32,
    pub created_at: String,
    pub source_device: String,
    pub payload: serde_json::Value,
    pub sha256: String,
}

pub fn export(path: &Path, source_device: &str, payload: serde_json::Value) -> Result<(), String> {
    let canonical = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let sha256 = hex(&Sha256::digest(&canonical));
    let snapshot = Snapshot {
        schema_version: 1,
        created_at: chrono::Utc::now().to_rfc3339(),
        source_device: source_device.into(),
        payload,
        sha256,
    };
    let data = serde_json::to_vec_pretty(&snapshot).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

pub fn import(path: &Path) -> Result<Snapshot, String> {
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    let snapshot: Snapshot =
        serde_json::from_slice(&raw).map_err(|e| format!("快照格式无效: {e}"))?;
    if snapshot.schema_version != 1 {
        return Err("不支持的快照版本".into());
    }
    let actual = hex(&Sha256::digest(
        serde_json::to_vec(&snapshot.payload).map_err(|e| e.to_string())?,
    ));
    if actual != snapshot.sha256 {
        return Err("快照校验失败".into());
    }
    Ok(snapshot)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_and_tamper_detection() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("snapshot.json");
        export(&path, "test-device", serde_json::json!({"items": [1, 2]})).unwrap();
        assert_eq!(import(&path).unwrap().source_device, "test-device");
        let mut value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        value["payload"]["items"][0] = serde_json::json!(9);
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(import(&path).is_err());
    }
}

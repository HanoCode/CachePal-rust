//! 读取一个卷的总量/已用/可用字节。
//!
//! 归因账本需要「磁盘到底用了多少」这个分母。失败时返回 ok=false，由上层降级
//! 成「只报已归因部分」，而不是编一个数字。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// 被查询的路径（卷由它推断）。
    pub path: String,
    /// 卷总容量。
    #[serde(rename = "totalBytes")]
    pub total: i64,
    /// 已用字节（Total - 非特权可用块），与 Finder/df 口径一致。
    #[serde(rename = "usedBytes")]
    pub used: i64,
    /// 当前用户可用字节（保留块不计入）。
    #[serde(rename = "freeBytes")]
    pub free: i64,
}

/// 读取 path 所在卷的容量。失败返回 Err（调用方降级为只报已归因部分）。
pub fn read(path: &str) -> Result<Usage, String> {
    let out = crate::executil::run_stdout("df", &["-k", path], std::time::Duration::from_secs(10))
        .map_err(|e| e.to_string())?;
    // df -k 输出：Filesystem 1024-blocks Used Available Capacity Mounted
    let line = out
        .lines()
        .nth(1)
        .ok_or_else(|| "df 输出为空".to_string())?;
    let fields: Vec<&str> = line.split_whitespace().collect();
    if fields.len() < 4 {
        return Err("df 输出格式异常".into());
    }
    let kb = |s: &str| s.parse::<i64>().unwrap_or(0) * 1024;
    let total = kb(fields[1]);
    let used = kb(fields[2]);
    let free = kb(fields[3]);
    if total <= 0 {
        return Err("无法读取卷容量".into());
    }
    Ok(Usage {
        path: path.to_string(),
        total,
        used,
        free,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_root_volume() {
        let u = read("/").expect("根卷应可读");
        assert!(u.total > 0);
        assert!(u.free >= 0);
        assert_eq!(u.path, "/");
    }

    #[test]
    fn read_missing_path_fails_cleanly() {
        assert!(read("/definitely/not/here").is_err());
    }
}

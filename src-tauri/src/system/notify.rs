//! 系统通知。原项目按需启动通知服务；插件在首次调用时才真正发送，
//! 通知不可用时只记日志，绝不阻塞清理流程。

use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

pub fn send(app: &AppHandle, title: &str, body: &str) -> Result<(), String> {
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|e| e.to_string())
}

/// 按原项目文案规则生成「清理完成」通知，尊重 notifyOnComplete。
pub fn clean_done(app: &AppHandle, reclaimed: i64, failed: i64) {
    if !super::prefs::notify_on_complete(app) {
        return;
    }
    let en = super::prefs::language(app) == "en";
    let (title, body) = if failed > 0 {
        if en {
            (
                "Cleanup finished with errors",
                format!("Freed {} · {} failed", human(reclaimed), failed),
            )
        } else {
            (
                "清理完成，但有失败项",
                format!("已释放 {} · 失败 {} 项", human(reclaimed), failed),
            )
        }
    } else if en {
        ("Cleanup finished", format!("Freed {}", human(reclaimed)))
    } else {
        ("清理完成", format!("已释放 {}", human(reclaimed)))
    };
    if let Err(error) = send(app, title, &body) {
        log::warn!("notification_failed error={error}");
    }
}

/// 概览返回时按 lowDiskThresholdGb 提醒，阈值为 0 表示关闭。
pub fn low_disk(app: &tauri::AppHandle, summary: &serde_json::Value) {
    let threshold = super::prefs::low_disk_threshold_gb(app);
    if threshold <= 0.0 {
        return;
    }
    let Some(disk) = summary.get("disk") else {
        return;
    };
    let total = disk.get("totalBytes").and_then(|v| v.as_i64()).unwrap_or(0);
    let free = disk.get("freeBytes").and_then(|v| v.as_i64()).unwrap_or(0);
    if total <= 0 || free as f64 >= threshold * 1024.0 * 1024.0 * 1024.0 {
        return;
    }
    let (title, body) = if super::prefs::language(app) == "en" {
        (
            "Low disk space",
            format!("Only {} free (threshold {threshold:.0} GB)", human(free)),
        )
    } else {
        (
            "磁盘空间不足",
            format!("仅剩 {} 可用（阈值 {threshold:.0} GB）", human(free)),
        )
    };
    if let Err(error) = send(app, title, &body) {
        log::warn!("notification_failed error={error}");
    }
}

pub fn human(bytes: i64) -> String {
    const UNIT: f64 = 1024.0;
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / UNIT;
    let mut unit = 0;
    while value >= UNIT && unit < 5 {
        value /= UNIT;
        unit += 1;
    }
    let symbol = ["KB", "MB", "GB", "TB", "PB"][unit];
    format!("{value:.2} {symbol}")
}

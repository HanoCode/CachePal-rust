//! 后台常驻任务：对齐 Go services 的 4 个 ticker。
//!
//! - auto_clean：每分钟检查，仅 RiskSafe、仅回收站，按 settings 时间表每日一次
//! - autoscan：每小时检查，按频率触发只读扫描，有可回收空间则通知
//! - lowdisk：每 5 分钟读卷容量，低于阈值发归因通知
//! - update：启动 5 秒后检查一次，之后每 24 小时

use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::AppHandle;

use super::notify;

fn settings() -> Value {
    cachepal_services::settings::SettingsService::new().load()
}

fn bool_of(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 启动全部后台循环。Tauri 进程退出即终止。
pub fn start(app: AppHandle) {
    let a = app.clone();
    tauri::async_runtime::spawn(async move { auto_clean_loop(a).await });
    let a = app.clone();
    tauri::async_runtime::spawn(async move { auto_scan_loop(a).await });
    let a = app.clone();
    tauri::async_runtime::spawn(async move { low_disk_loop(a).await });
    tauri::async_runtime::spawn(async move { update_loop(app).await });
}

/// 自动清理：与 Go 一致，只有 autoClean + RiskMax=safe 时执行。
async fn auto_clean_loop(app: AppHandle) {
    let mut last_day = -1i64;
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        let st = settings();
        if !bool_of(&st, "autoClean", false) || str_of(&st, "autoCleanRiskMax") != "safe" {
            continue;
        }
        let day = now_secs() / 86400;
        if day == last_day {
            continue;
        }
        // autoCleanTime 为 HH:MM；换算为当天零点后的秒数。
        let t = str_of(&st, "autoCleanTime");
        let reached = t
            .split_once(':')
            .and_then(|(h, m)| Some(h.parse::<i64>().ok()? * 3600 + m.parse::<i64>().ok()? * 60))
            .map(|target| now_secs() % 86400 >= target)
            .unwrap_or(false);
        if !reached || !schedule_due(str_of(&st, "autoCleanSchedule")) {
            continue;
        }
        last_day = day;
        // 只扫描 + 仅 safe 规则清理；永久删除永不进入定时路径。
        let cachepal_services::ServiceEnvelope::Value { value: summary } =
            cachepal_services::dispatch("TaskService.Scan", vec![])
        else {
            continue;
        };
        let ids: Vec<Value> = summary
            .get("sources")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .flat_map(|s| {
                s.get("items")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
            })
            .filter(|i| i.get("risk").and_then(Value::as_str) == Some("safe"))
            .filter_map(|i| i.get("id").cloned())
            .collect();
        if ids.is_empty() {
            continue;
        }
        let opts = serde_json::json!({
            "confirmMeasureOnly": false, "confirmSensitive": false, "confirmPermanent": false
        });
        if let cachepal_services::ServiceEnvelope::Value { value } =
            cachepal_services::dispatch("TaskService.CleanWith", vec![serde_json::json!(ids), opts])
        {
            notify::clean_done(
                &app,
                value.get("reclaimed").and_then(Value::as_i64).unwrap_or(0),
                value
                    .get("failedCount")
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
            );
        }
    }
}

fn schedule_due(schedule: &str) -> bool {
    let day = now_secs() / 86400;
    match schedule {
        "daily" => true,
        "every3days" => day % 3 == 0,
        "weekly" => day % 7 == 0,
        "monthly" => now_secs() % (30 * 86400) < 86400,
        _ => false,
    }
}

/// 自动扫描：只读；有可回收空间且开启通知时提醒。
async fn auto_scan_loop(app: AppHandle) {
    let mut last = 0i64;
    loop {
        tokio::time::sleep(Duration::from_secs(3600)).await;
        let st = settings();
        if !bool_of(&st, "autoClean", false) || !bool_of(&st, "notifyOnComplete", true) {
            continue;
        }
        let interval_days = match str_of(&st, "autoCleanSchedule") {
            "daily" => 1,
            "monthly" => 30,
            "every3days" => 3,
            _ => 7,
        };
        let now = now_secs();
        if last > 0 && now - last < interval_days * 86400 {
            continue;
        }
        last = now;
        if let cachepal_services::ServiceEnvelope::Value { value } =
            cachepal_services::dispatch("TaskService.Scan", vec![])
        {
            let reclaimable = value
                .get("reclaimableBytes")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            if reclaimable > 0 {
                let (title, body) = if super::prefs::language(&app) == "en" {
                    (
                        "Automatic scan found reclaimable space",
                        format!("{} can be cleaned", notify::human(reclaimable)),
                    )
                } else {
                    (
                        "自动扫描发现可清理空间",
                        format!("可回收 {}", notify::human(reclaimable)),
                    )
                };
                if let Err(e) = notify::send(&app, title, &body) {
                    log::warn!("auto_scan_notify_failed error={e}");
                }
            }
        }
    }
}

/// 低磁盘监视：每 5 分钟读一次卷容量（Overview 返回 disk DTO）。
async fn low_disk_loop(app: AppHandle) {
    loop {
        tokio::time::sleep(Duration::from_secs(300)).await;
        let threshold = settings()
            .get("lowDiskThresholdGb")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        if threshold <= 0.0 {
            continue;
        }
        if let cachepal_services::ServiceEnvelope::Value { value } =
            cachepal_services::dispatch("TaskService.Overview", vec![])
        {
            notify::low_disk(&app, &value);
        }
    }
}

/// 自动更新检查：启动 5 秒后一次，之后每 24 小时。
async fn update_loop(_app: AppHandle) {
    tokio::time::sleep(Duration::from_secs(5)).await;
    loop {
        if bool_of(&settings(), "autoCheckUpdates", false) {
            let _ = cachepal_services::dispatch("UpdateService.Check", vec![]);
        }
        tokio::time::sleep(Duration::from_secs(24 * 3600)).await;
    }
}

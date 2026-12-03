//! 系统级偏好读取。与前端 SettingsService.SaveSettings 共用同一份 store，
//! 避免为托盘/自启再维护一份独立布尔值。

use serde_json::Value;
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

const STORE_PATH: &str = "settings.json";

pub fn save_settings(app: &AppHandle, settings: &Value) -> Result<(), String> {
    let store = app.store(STORE_PATH).map_err(|e| e.to_string())?;
    store.set("settings", settings.clone());
    store.save().map_err(|e| e.to_string())
}

fn field(app: &AppHandle, key: &str) -> Option<Value> {
    let store = app.store(STORE_PATH).ok()?;
    let settings = store.get("settings")?;
    settings.get(key).cloned()
}

pub fn string(app: &AppHandle, key: &str, default: &str) -> String {
    field(app, key)
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| default.to_string())
}

pub fn boolean(app: &AppHandle, key: &str, default: bool) -> bool {
    field(app, key)
        .and_then(|v| v.as_bool())
        .unwrap_or(default)
}

pub fn close_action(app: &AppHandle) -> String {
    string(app, "closeAction", "tray")
}

pub fn auto_start(app: &AppHandle) -> bool {
    boolean(app, "autoStart", false)
}

pub fn notify_on_complete(app: &AppHandle) -> bool {
    boolean(app, "notifyOnComplete", true)
}

pub fn low_disk_threshold_gb(app: &AppHandle) -> f64 {
    field(app, "lowDiskThresholdGb")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
}

pub fn language(app: &AppHandle) -> String {
    string(app, "language", "zh-CN")
}

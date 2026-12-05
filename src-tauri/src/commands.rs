pub(crate) mod app_distribution;
pub(crate) mod error;
pub(crate) mod resident;

use crate::system;
use cachepal_ai::{AiChatRequest, AiChatResponse, AiProviderConfig, chat, explain_system_prompt};
use cachepal_services::{ServiceEnvelope, dispatch};
use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMetadata {
    pub name: &'static str,
    pub edition: &'static str,
    pub version: &'static str,
}

/// 前端 Wails 兼容层调用的统一入口。
#[tauri::command]
pub async fn service_call(
    app: AppHandle,
    call: String,
    args: Option<Vec<Value>>,
) -> ServiceEnvelope {
    let args = args.unwrap_or_default();
    if matches!(
        call.as_str(),
        "DiskAnalysisService.SelectFolder"
            | "LargeFilesService.SelectFolder"
            | "DuplicatesService.SelectFolder"
            | "InstallerService.SelectFolder"
            | "CustomCleanupService.SelectFolders"
    ) {
        let (tx, rx) = tokio::sync::oneshot::channel();
        tauri_plugin_dialog::DialogExt::dialog(&app)
            .file()
            .set_title("选择要分析的文件夹")
            .pick_folder(move |path| {
                let _ = tx.send(path);
            });
        let selected = rx.await.ok().flatten();
        let path = selected
            .and_then(|p| p.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        return ServiceEnvelope::value(Value::String(path));
    }
    // 扫描/清理是 CPU/IO 密集型同步工作。留在 async runtime 会冻结 WebView，
    // 表现为「没有扫描动效」和「取消按钮点了没反应」。统一放到阻塞线程池，
    // 让事件循环继续渲染并让独立取消命令及时送达。
    let call_name = call.clone();
    let dispatch_args = args.clone();
    let result = tauri::async_runtime::spawn_blocking(move || dispatch(&call, dispatch_args))
        .await
        .unwrap_or(ServiceEnvelope::NotImplemented);

    // 设置保存同步到系统偏好：托盘关闭行为、自启、通知阈值都读这一份。
    if call_name == "SettingsService.SaveSettings"
        && let Some(settings) = args.first()
    {
        if let Err(error) = system::prefs::save_settings(&app, settings) {
            log::warn!("settings_sync_failed error={error}");
        }
        system::autostart::sync(&app);
        if let Ok(mut guard) = cachepal_services::engine::engine().lock() {
            guard.apply_settings(settings);
        }
    }

    // 只对真实后端结果发通知；未移植调用仍走 fixture，不制造假通知。
    if matches!(
        call_name.as_str(),
        "TaskService.Clean" | "TaskService.CleanWith" | "CleanWorkbenchService.Clean"
    ) && let ServiceEnvelope::Value { value } = &result
    {
        let reclaimed = value.get("reclaimed").and_then(Value::as_i64).unwrap_or(0);
        let failed = value
            .get("failedCount")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        system::notify::clean_done(&app, reclaimed, failed);
    }

    if call_name == "TaskService.Overview"
        && let ServiceEnvelope::Value { value } = &result
    {
        system::notify::low_disk(&app, value);
    }

    result
}

#[tauri::command]
pub fn app_metadata() -> AppMetadata {
    AppMetadata {
        name: "CachePal",
        edition: "rust",
        version: env!("CARGO_PKG_VERSION"),
    }
}

/// AI 聊天底座。前端传入 provider 配置与消息列表，拿到纯文本结果。
#[tauri::command]
pub async fn ai_chat(
    config: Option<AiProviderConfig>,
    request: AiChatRequest,
) -> Result<AiChatResponse, String> {
    let config = config
        .unwrap_or_else(|| cachepal_services::settings::SettingsService::new().load_ai_config());
    chat(&config, request).await.map_err(|e| e.to_string())
}

/// 缓存解释的便捷命令：套用固定系统提示，只解释不决策。
#[tauri::command]
pub async fn ai_explain(
    config: Option<AiProviderConfig>,
    context: String,
) -> Result<AiChatResponse, String> {
    let config = config
        .unwrap_or_else(|| cachepal_services::settings::SettingsService::new().load_ai_config());
    chat(
        &config,
        AiChatRequest {
            messages: vec![
                cachepal_ai::AiMessageFront {
                    role_str: "system".into(),
                    content: explain_system_prompt(),
                },
                cachepal_ai::AiMessageFront {
                    role_str: "user".into(),
                    content: context,
                },
            ],
            temperature: None,
            max_tokens: None,
        },
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn ai_settings_get() -> AiProviderConfig {
    cachepal_services::settings::SettingsService::new().load_ai_config()
}

#[tauri::command]
pub fn ai_settings_save(config: AiProviderConfig) -> Result<(), String> {
    cachepal_services::settings::SettingsService::new().save_ai_config(&config)
}

/* ── 系统级能力 ─────────────────────────────────────────────────────────── */

#[tauri::command]
pub fn system_notify(app: AppHandle, title: String, body: String) -> Result<(), String> {
    system::notify::send(&app, &title, &body)
}

#[tauri::command]
pub fn system_autostart_enabled(app: AppHandle) -> Result<bool, String> {
    system::autostart::enabled(&app)
}

#[tauri::command]
pub fn system_autostart_set(app: AppHandle, enabled: bool) -> Result<(), String> {
    system::autostart::set(&app, enabled)
}

#[tauri::command]
pub fn system_show_main(app: AppHandle) {
    system::window::show_main(&app);
}

#[tauri::command]
pub fn system_show_panel(app: AppHandle) {
    system::window::show_panel(&app, None);
}

#[tauri::command]
pub fn system_quit(app: AppHandle) {
    system::window::quit(&app);
}

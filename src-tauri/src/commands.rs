pub(crate) mod app_distribution;
pub(crate) mod error;
pub(crate) mod resident;

use crate::system;
use cachepal_ai::{
    AI_SCAN_TOOL_NAME, AiChatRequest, AiChatResponse, AiDelta, AiError, AiProviderConfig, Item,
    MultiTurnStreamItem, StreamEvent, chat, chat_stream, chat_stream_with_scan,
    explain_system_prompt,
};
use cachepal_services::{ServiceEnvelope, dispatch};
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, State, ipc::Channel};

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

/// 每次面板会话一个 ID + 取消标志。关闭面板只取消自己的请求。
#[derive(Default)]
pub struct AiStreamState {
    requests: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

static AI_SEQ: AtomicU64 = AtomicU64::new(0);

impl AiStreamState {
    fn begin(&self) -> String {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or_default();
        let id = format!("ai-{ms}-{}", AI_SEQ.fetch_add(1, Ordering::Relaxed));
        if let Ok(mut map) = self.requests.lock() {
            map.insert(id.clone(), Arc::new(AtomicBool::new(false)));
        }
        id
    }

    fn flag(&self, id: &str) -> Option<Arc<AtomicBool>> {
        self.requests.lock().ok()?.get(id).cloned()
    }

    fn cancel(&self, id: &str) {
        if let Some(flag) = self.flag(id) {
            flag.store(true, Ordering::Release);
        }
    }

    fn finish(&self, id: &str) {
        if let Ok(mut map) = self.requests.lock() {
            map.remove(id);
        }
    }
}

/// AI 扫描工具的实现：复用应用自己的扫描引擎，只返回脱敏事实。
/// 已有事实时直接复用；没有事实时执行一次真实扫描并等待完成。
#[derive(Clone)]
struct AiScanFactsProvider {
    cancelled: Arc<AtomicBool>,
}

impl cachepal_ai::AiScanProvider for AiScanFactsProvider {
    fn scan_facts(&self) -> impl std::future::Future<Output = Result<Value, String>> + Send {
        let cancelled = self.cancelled.clone();
        async move {
            tokio::task::spawn_blocking(move || -> Result<Value, String> {
                let existing = cachepal_services::feature_services::ai_assistant_facts();
                if existing
                    .get("items")
                    .and_then(Value::as_array)
                    .is_some_and(|items| !items.is_empty())
                {
                    return Ok(existing);
                }

                if cachepal_services::engine::scan_progress_snapshot().0 {
                    // 别的页面正在扫描：等它结束，不重复发起第二次扫描。
                    while cachepal_services::engine::scan_progress_snapshot().0 {
                        if cancelled.load(Ordering::Acquire) {
                            dispatch("TaskService.CancelScan", vec![]);
                            return Err("已取消".into());
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                } else {
                    let stop = Arc::new(AtomicBool::new(false));
                    let watch_stop = stop.clone();
                    let watch_cancel = cancelled.clone();
                    let watcher = std::thread::spawn(move || {
                        while !watch_stop.load(Ordering::Acquire) {
                            if watch_cancel.load(Ordering::Acquire) {
                                // CancelScan 在拿引擎锁之前生效，可中断长扫描。
                                dispatch("TaskService.CancelScan", vec![]);
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(250));
                        }
                    });
                    let result = dispatch("TaskService.Scan", vec![]);
                    stop.store(true, Ordering::Release);
                    let _ = watcher.join();

                    if cancelled.load(Ordering::Acquire) {
                        return Err("已取消".into());
                    }
                    match result {
                        ServiceEnvelope::Value { value }
                            if value.get("cancelled").and_then(Value::as_bool) == Some(true) =>
                        {
                            return Err("扫描已取消".into());
                        }
                        ServiceEnvelope::NotImplemented => {
                            return Err("扫描服务未实现".into());
                        }
                        ServiceEnvelope::Value { .. } => {}
                    }
                }

                Ok(cachepal_services::feature_services::ai_assistant_facts())
            })
            .await
            .map_err(|e| e.to_string())?
        }
    }
}

#[tauri::command]
pub fn ai_begin(state: State<'_, AiStreamState>) -> String {
    state.begin()
}

#[tauri::command]
pub fn ai_cancel(id: String, state: State<'_, AiStreamState>) {
    state.cancel(&id);
}

/// Rig 真流式聊天：text/reasoning/status 增量经 Channel 推给前端，最终返回完整文本。
/// 唯一注册的工具是只读扫描；模型无法触发清理、删除或系统修改。
#[tauri::command]
pub async fn ai_chat_stream(
    id: String,
    request: AiChatRequest,
    on_delta: Channel<AiDelta>,
    state: State<'_, AiStreamState>,
) -> Result<AiChatResponse, String> {
    let Some(cancelled) = state.flag(&id) else {
        return Err("未知 AI 会话".into());
    };
    let result = async {
        let config = cachepal_services::settings::SettingsService::new().load_ai_config();
        let provider = AiScanFactsProvider {
            cancelled: cancelled.clone(),
        };
        let mut stream = chat_stream_with_scan(&config, request, provider)?;
        let mut streamed = String::new();
        let mut final_text = String::new();
        while let Some(item) = stream.next().await {
            if cancelled.load(Ordering::Acquire) {
                return Err(AiError::Cancelled);
            }
            match item {
                Ok(MultiTurnStreamItem::StreamAssistantItem(Item::Event(event))) => match event {
                    StreamEvent::Text { text, .. } => {
                        streamed.push_str(&text);
                        if on_delta
                            .send(AiDelta { kind: "text".into(), text })
                            .is_err()
                        {
                            return Err(AiError::Cancelled);
                        }
                    }
                    StreamEvent::Reasoning { text, .. } => {
                        if on_delta
                            .send(AiDelta { kind: "reasoning".into(), text })
                            .is_err()
                        {
                            return Err(AiError::Cancelled);
                        }
                    }
                    _ => {}
                },
                Ok(MultiTurnStreamItem::ToolExecutionStarted { tool_call })
                    if tool_call.function.name.as_str() == AI_SCAN_TOOL_NAME =>
                {
                    if on_delta
                        .send(AiDelta {
                            kind: "status".into(),
                            text: "scan_start".into(),
                        })
                        .is_err()
                    {
                        return Err(AiError::Cancelled);
                    }
                }
                Ok(MultiTurnStreamItem::ToolResult { tool_result })
                    if tool_result.name.as_str() == AI_SCAN_TOOL_NAME && !tool_result.is_error =>
                {
                    if on_delta
                        .send(AiDelta {
                            kind: "status".into(),
                            text: "scan_done".into(),
                        })
                        .is_err()
                    {
                        return Err(AiError::Cancelled);
                    }
                }
                Ok(MultiTurnStreamItem::FinalResponse(response)) => {
                    final_text = response.output().to_string();
                    break;
                }
                Ok(_) => {}
                Err(error) => return Err(AiError::Transport(error.to_string())),
            }
        }
        if cancelled.load(Ordering::Acquire) {
            return Err(AiError::Cancelled);
        }
        let text = if final_text.trim().is_empty() {
            streamed
        } else {
            final_text
        };
        if text.trim().is_empty() {
            return Err(AiError::InvalidResponse("模型没有返回内容".into()));
        }
        Ok(AiChatResponse {
            text,
            model: config.model,
            usage: None,
        })
    }
    .await;
    state.finish(&id);
    result.map_err(|e| e.to_string())
}

/// AI 助手上下文：最近一次扫描的脱敏候选事实，避免把路径交给模型。
#[tauri::command]
pub fn ai_assistant_facts() -> Value {
    cachepal_services::feature_services::ai_assistant_facts()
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

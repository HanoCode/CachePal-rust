//! 系统级能力：托盘、关闭行为、单实例、自启、通知、日志与更新。
//! 复刻顺序以原 CachePal `internal/app/app.go` 为准，CachePal 仅作插件用法参考。

pub mod autostart;
pub mod background;
pub mod notify;
pub mod prefs;
#[cfg(not(target_os = "macos"))]
pub mod tray;
pub mod updater;
pub mod window;

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, WindowEvent};

pub const MAIN_LABEL: &str = "main";
pub const TRAY_LABEL: &str = "tray";

static EXITING: AtomicBool = AtomicBool::new(false);

pub fn mark_exiting() {
    EXITING.store(true, Ordering::Relaxed);
}

pub fn is_exiting() -> bool {
    EXITING.load(Ordering::Relaxed)
}

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    // macOS 菜单栏由 resident 仪表盘负责；不再叠加旧版橙色品牌图标。
    #[cfg(not(target_os = "macos"))]
    {
        tray::install(app)?;
        log::info!("tray_installed id=cachepal frames=8");
    }
    #[cfg(target_os = "macos")]
    log::info!("legacy_tray_skipped reason=menu_bar_dashboard_owns_status_item");
    autostart::sync(app);
    log::info!("system_installed close_action={}", prefs::close_action(app));
    Ok(())
}

pub fn handle_window_event(window: &tauri::Window, event: &WindowEvent) {
    match window.label() {
        MAIN_LABEL => {
            if let WindowEvent::CloseRequested { api, .. } = event
                && !is_exiting()
                && prefs::close_action(window.app_handle()) == "tray"
            {
                api.prevent_close();
                let _ = window.hide();
                log::info!("main_window_hidden reason=close_requested");
            }
        }
        TRAY_LABEL => {
            // 对齐原项目 TrayPanel 的 HideOnFocusLost。
            if matches!(event, WindowEvent::Focused(false)) {
                let app = window.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    let still_unfocused = app
                        .get_webview_window(TRAY_LABEL)
                        .and_then(|w| w.is_focused().ok())
                        .map(|focused| !focused)
                        .unwrap_or(false);
                    if still_unfocused {
                        window::hide_panel(&app);
                    }
                });
            }
        }
        _ => {}
    }
}

//! 主窗口与托盘面板的显隐/定位。

use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use super::{MAIN_LABEL, TRAY_LABEL};

/// 托盘面板尺寸，与原 Wails 的 360x530 保持一致。
const PANEL_WIDTH: f64 = 360.0;

pub fn show_main(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(window) = app.get_webview_window(MAIN_LABEL) {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    });
}

#[cfg(not(target_os = "macos"))]
pub fn main_visible(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN_LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

/// rect 为 Tauri 报出的托盘图标屏幕区域（x, y, width, height，物理像素）。
fn place_panel(window: &WebviewWindow, rect: Option<(f64, f64, f64, f64)>) {
    let Some((x, y, w, h)) = rect else {
        let _ = window.center();
        return;
    };
    let left = x + w / 2.0 - PANEL_WIDTH / 2.0;
    let top = y + h + 4.0;
    let _ = window.set_position(tauri::PhysicalPosition::new(left, top));
}

pub fn show_panel(app: &AppHandle, rect: Option<(f64, f64, f64, f64)>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match app.get_webview_window(TRAY_LABEL) {
            Some(window) => {
                log::debug!("Found tray window, showing panel at rect: {:?}", rect);
                place_panel(&window, rect);
                if let Err(e) = window.show() {
                    log::error!("Failed to show tray window: {}", e);
                } else {
                    log::debug!("Tray window shown successfully");
                }
                if let Err(e) = window.set_focus() {
                    log::warn!("Failed to set focus on tray window: {}", e);
                }
            }
            None => {
                log::error!("Tray window not found! Label: {}", TRAY_LABEL);
            }
        }
    });
}

pub fn hide_panel(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(TRAY_LABEL) {
        let _ = window.hide();
    }
}

#[cfg(not(target_os = "macos"))]
pub fn toggle_panel(app: &AppHandle, rect: Option<(f64, f64, f64, f64)>) {
    log::debug!("toggle_panel called, rect: {:?}", rect);

    let window = app.get_webview_window(TRAY_LABEL);
    log::debug!("tray window exists: {}", window.is_some());

    let visible = window.and_then(|w| w.is_visible().ok()).unwrap_or(false);
    log::debug!("tray window visible: {}", visible);

    if visible {
        hide_panel(app);
        log::info!("tray panel hidden");
    } else {
        show_panel(app, rect);
        log::info!("tray panel shown");
    }
}

/// 托盘动作：显示主窗口并通过原项目同名事件通知前端跳转。
#[cfg(not(target_os = "macos"))]
pub fn navigate(app: &AppHandle, action: &str) {
    show_main(app);
    let _ = app.emit("tray:navigate", action.to_string());
}

pub fn quit(app: &AppHandle) {
    super::mark_exiting();
    app.exit(0);
}

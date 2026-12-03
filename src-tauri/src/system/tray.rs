//! 系统托盘：复刻原项目 app.go 的「左键面板 / 右键原生菜单 / 8 帧呼吸动效」。

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::AppHandle;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

use super::{prefs, window};

/// 原项目 internal/app/tray_frames/frame_00..07.png，8 帧 × 300ms。
static FRAMES: [tauri::image::Image<'static>; 8] = [
    tauri::include_image!("icons/tray/frame_00.png"),
    tauri::include_image!("icons/tray/frame_01.png"),
    tauri::include_image!("icons/tray/frame_02.png"),
    tauri::include_image!("icons/tray/frame_03.png"),
    tauri::include_image!("icons/tray/frame_04.png"),
    tauri::include_image!("icons/tray/frame_05.png"),
    tauri::include_image!("icons/tray/frame_06.png"),
    tauri::include_image!("icons/tray/frame_07.png"),
];

static ANIMATE: AtomicBool = AtomicBool::new(true);

pub fn stop_animation() {
    ANIMATE.store(false, Ordering::Relaxed);
}

fn label(app: &AppHandle, zh: &str, en: &str) -> String {
    if prefs::language(app) == "en" {
        en.to_string()
    } else {
        zh.to_string()
    }
}

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let status1 = MenuItem::with_id(
        app,
        "tray-status-1",
        label(app, "可回收 — · 尚未扫描", "Reclaimable — · not scanned"),
        false,
        None::<&str>,
    )?;
    let status2 = MenuItem::with_id(
        app,
        "tray-status-2",
        label(app, "磁盘容量 —", "Disk capacity —"),
        false,
        None::<&str>,
    )?;
    let open = MenuItem::with_id(
        app,
        "tray.open",
        label(app, "打开主界面", "Open CachePal"),
        true,
        None::<&str>,
    )?;
    let scan = MenuItem::with_id(
        app,
        "tray.scan",
        label(app, "开始扫描", "Start scan"),
        true,
        None::<&str>,
    )?;
    let clean = MenuItem::with_id(
        app,
        "tray.cleanSelected",
        label(app, "清理选中项", "Clean selected"),
        true,
        None::<&str>,
    )?;
    let hub = MenuItem::with_id(
        app,
        "tray.hub",
        label(app, "AI Hub", "AI Hub"),
        true,
        None::<&str>,
    )?;
    let history = MenuItem::with_id(
        app,
        "tray.history",
        label(app, "扫描历史", "Scan history"),
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(
        app,
        "tray.quit",
        label(app, "退出", "Quit"),
        true,
        None::<&str>,
    )?;

    let menu = Menu::new(app)?;
    menu.append(&status1)?;
    menu.append(&status2)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append_items(&[&open, &scan, &clean, &hub, &history])?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&quit)?;

    let tray = TrayIconBuilder::with_id("cachepal")
        .icon(FRAMES[0].clone())
        .tooltip("CachePal")
        .show_menu_on_left_click(false)
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "tray.open" => window::show_main(app),
            "tray.scan" => window::navigate(app, "scan"),
            "tray.cleanSelected" => window::navigate(app, "clean"),
            "tray.hub" => window::navigate(app, "hub"),
            "tray.history" => window::navigate(app, "history"),
            "tray.quit" => window::quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                let app = tray.app_handle().clone();
                let bounds = rect_bounds(&rect);
                tauri::async_runtime::spawn(async move {
                    window::toggle_panel(&app, bounds);
                });
            }
        })
        .build(app)?;
    log::info!("tray_built visible_set={}", tray.set_visible(true).is_ok());

    start_animation(app, tray);
    Ok(())
}

/// 空闲态呼吸动效：主窗口不可见时回到静态首帧，与 app.go 一致。
fn rect_bounds(rect: &tauri::Rect) -> Option<(f64, f64, f64, f64)> {
    let (x, y) = match rect.position {
        tauri::Position::Physical(p) => (p.x as f64, p.y as f64),
        tauri::Position::Logical(p) => (p.x, p.y),
    };
    let (width, height) = match rect.size {
        tauri::Size::Physical(s) => (s.width as f64, s.height as f64),
        tauri::Size::Logical(s) => (s.width, s.height),
    };
    Some((x, y, width, height))
}

fn start_animation(app: &AppHandle, tray: tauri::tray::TrayIcon<tauri::Wry>) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut index = 0usize;
        while ANIMATE.load(Ordering::Relaxed) {
            if window::main_visible(&app) {
                index = (index + 1) % FRAMES.len();
            } else {
                index = 0;
            }
            let icon = FRAMES[index].clone();
            let tray = tray.clone();
            if app
                .run_on_main_thread(move || {
                    let _ = tray.set_icon(Some(icon));
                })
                .is_err()
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    });
}

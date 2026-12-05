mod commands;
mod events;
mod resident;
mod services;
mod system;
mod webview_recovery;

/// 常驻监控模块沿用的主窗口标签；与 CachePal 自身定义保持一致。
pub(crate) const MAIN_WINDOW_LABEL: &str = system::MAIN_LABEL;

/// WebView 恢复后恢复主窗口状态；坏的状态文件不能阻止窗口打开。
fn restore_main_window_state(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        log::warn!("window_state_restore_skipped reason=main_window_missing");
        return;
    };
    if let Err(error) =
        window.restore_state(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
    {
        log::warn!("window_state_restore_failed label={MAIN_WINDOW_LABEL} error={error}");
    }
}

use tauri::{Emitter, Manager};
use tauri_plugin_log::RotationStrategy;
use tauri_plugin_window_state::{StateFlags, WindowExt};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 单实例必须最先注册：第二个进程在初始化任何服务前就退出。
    let builder =
        tauri::Builder::default().plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if args.iter().skip(1).any(|arg| arg == "--tray") {
                system::window::show_panel(app, None);
            } else {
                system::window::show_main(app);
            }
        }));

    let app = builder
        .on_window_event(|window, event| {
            system::handle_window_event(window, event);
            resident::handle_window_event(window, event);
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--tray"]),
        ))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(5 * 1024 * 1024)
                .rotation_strategy(RotationStrategy::KeepSome(3))
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .with_filter(|label| label == system::MAIN_LABEL)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::service_call,
            commands::app_metadata,
            commands::ai_chat,
            commands::ai_explain,
            commands::ai_settings_get,
            commands::ai_settings_save,
            commands::ai_begin,
            commands::ai_cancel,
            commands::ai_chat_stream,
            commands::ai_assistant_facts,
            commands::system_notify,
            commands::system_autostart_enabled,
            commands::system_autostart_set,
            commands::system_show_main,
            commands::system_show_panel,
            commands::system_quit,
            system::updater::update_check,
            system::updater::update_stage,
            system::updater::update_install,
            system::updater::update_can_replace,
            // CachePal 常驻监控：原生托盘、悬浮窗、面板与内存释放。
            commands::resident::monitoring_get_reading,
            commands::resident::monitoring_refresh,
            commands::resident::resident_app_icon,
            commands::resident::monitoring_reset_network_traffic,
            commands::resident::monitoring_release_memory,
            commands::resident::monitoring_quit_application,
            commands::resident::monitoring_force_quit_application,
            commands::resident::memory_release_preferences,
            commands::resident::memory_release_save_preferences,
            commands::resident::memory_release_applications,
            commands::resident::memory_release_open_settings,
            commands::resident::resident_get_preferences,
            commands::resident::resident_default_preferences,
            commands::resident::resident_save_preferences,
            commands::resident::resident_get_catalogue,
            commands::resident::resident_get_panel_page,
            commands::resident::resident_select_panel_page,
            commands::resident::resident_open_panel,
            commands::resident::resident_panel_ready,
            commands::resident::resident_is_panel_visible,
            commands::resident::resident_hide_panel,
            commands::resident::resident_open_main,
            commands::resident::resident_main_ready,
            commands::resident::resident_get_autostart,
            commands::resident::resident_set_autostart,
            commands::resident::resident_quit,
            commands::resident::resident_get_display_status,
            commands::resident::resident_get_taskbar_monitors,
            commands::resident::resident_identify_taskbar_monitors,
            commands::resident::resident_open_taskbar_settings,
            commands::resident::resident_floating_ready,
            commands::resident::resident_floating_layout,
            commands::resident::resident_floating_menu,
            commands::resident::resident_floating_drag,
            commands::resident::resident_floating_page,
        ])
        .setup(|app| {
            app.manage(commands::AiStreamState::default());
            system::install(app.handle())?;

            // CachePal 常驻监控；WebView2 崩溃恢复仅在 Windows 可用。
            resident::install(app.handle())?;
            #[cfg(windows)]
            {
                app.manage(webview_recovery::RecoveryState::default());
                for window in app.webview_windows().values() {
                    webview_recovery::install(window);
                }
            }

            // 确保tray窗口存在
            let tray_window = app.get_webview_window(system::TRAY_LABEL);
            log::info!("Tray window during setup: {}", tray_window.is_some());

            // 后台常驻任务：自动清理 / 自动扫描 / 低磁盘监视 / 自动更新检查。
            system::background::start(app.handle().clone());
            {
                use cachepal_services::disk::EmitFn;
                let handle = app.handle().clone();
                let emit: EmitFn = std::sync::Arc::new(move |name, payload| {
                    let _ = handle.emit(name, payload);
                });
                cachepal_services::disk::set_emit(emit.clone());
                cachepal_services::fileanalysis::set_emit(emit.clone());
                cachepal_services::sysmaint::set_emit(emit.clone());
                cachepal_services::feature_services::set_ai_explain_emit(emit);
            }
            // 阶段 B：把 core 的 typed 事件接到 Tauri emit，前端 Events.On 直接收到。
            {
                use cachepal_services::engine::{self, EmitFn};
                let handle = app.handle().clone();
                let emit: EmitFn = std::sync::Arc::new(move |name, payload| {
                    let _ = handle.emit(name, payload);
                });
                // 锁毒化时仍要注入 emit：否则进度事件永远推不出来，
                // 前端表现为「扫描没有任何动效」且无从排查。
                engine::engine()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .set_emit(emit);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("启动 CachePal 窗口失败");

    app.run(|_app, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            #[cfg(not(target_os = "macos"))]
            system::tray::stop_animation();
            #[cfg(target_os = "macos")]
            resident::panel::shutdown(_app);
            resident::network_traffic::close(_app);
        }
        if matches!(event, tauri::RunEvent::Ready) {
            resident::panel::prewarm(_app);
        }
        #[cfg(target_os = "macos")]
        if matches!(event, tauri::RunEvent::Reopen { .. }) {
            resident::main_window::request(
                _app,
                resident::main_window::Destination::Main,
                "macos_reopen",
            );
        }
        #[cfg(windows)]
        if let tauri::RunEvent::ExitRequested {
            code: None, api, ..
        } = &event
            && _app
                .try_state::<webview_recovery::RecoveryState>()
                .is_some_and(|state| state.recreating())
        {
            api.prevent_exit();
        }
    });
}

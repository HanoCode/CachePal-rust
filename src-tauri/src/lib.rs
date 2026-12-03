mod commands;
mod system;

use tauri::Emitter;
use tauri_plugin_log::RotationStrategy;
use tauri_plugin_window_state::StateFlags;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 单实例必须最先注册：第二个进程在初始化任何服务前就退出。
    let builder = tauri::Builder::default().plugin(tauri_plugin_single_instance::init(
        |app, args, _| {
            if args.iter().skip(1).any(|arg| arg == "--tray") {
                system::window::show_panel(app, None);
            } else {
                system::window::show_main(app);
            }
        },
    ));

    let app = builder
        .on_window_event(system::handle_window_event)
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
        ])
        .setup(|app| {
            system::install(app.handle())?;
            {
                use cachepal_services::disk::EmitFn;
                let handle = app.handle().clone();
                let emit: EmitFn = std::sync::Arc::new(move |name, payload| {
                    let _ = handle.emit(name, payload);
                });
                cachepal_services::disk::set_emit(emit.clone());
                cachepal_services::fileanalysis::set_emit(emit);
            }
            // 阶段 B：把 core 的 typed 事件接到 Tauri emit，前端 Events.On 直接收到。
            {
                use cachepal_services::engine::{self, EmitFn};
                let handle = app.handle().clone();
                let emit: EmitFn = std::sync::Arc::new(move |name, payload| {
                    let _ = handle.emit(name, payload);
                });
                if let Ok(mut guard) = engine::engine().lock() {
                    guard.set_emit(emit);
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("启动 CachePal 窗口失败");

    app.run(|_app, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            system::tray::stop_animation();
        }
    });
}

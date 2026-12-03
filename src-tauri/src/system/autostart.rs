//! 开机自启：真实状态以 OS 为准，设置页只是期望值。

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

use super::prefs;

pub fn enabled(app: &AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

pub fn set(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let launch = app.autolaunch();
    let result = if enabled {
        launch.enable()
    } else {
        launch.disable()
    };
    result.map_err(|e| e.to_string())?;
    log::info!("autostart_updated enabled={enabled}");
    Ok(())
}

/// 每次启动按设置重写一次，修正程序移动后的路径。
pub fn sync(app: &AppHandle) {
    let wanted = prefs::auto_start(app);
    match enabled(app) {
        Ok(current) if current == wanted => {}
        Ok(_) => {
            if let Err(error) = set(app, wanted) {
                log::warn!("autostart_sync_failed error={error}");
            }
        }
        Err(error) => log::warn!("autostart_read_failed error={error}"),
    }
}

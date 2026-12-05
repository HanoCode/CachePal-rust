//! The primary menu-bar entry opens the monitoring panel on a left click.
use crate::resident::panel;
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon};

pub(super) fn click(tray: &TrayIcon, button: MouseButton, state: MouseButtonState) {
    if button == MouseButton::Left && state == MouseButtonState::Up && tray.id() == "resident" {
        if let Err(error) = panel::toggle_from(tray.app_handle(), "resident", None) {
            log::warn!("resident_panel_toggle_failed error={error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_keep_the_expected_signature() {
        let _: fn(&TrayIcon, MouseButton, MouseButtonState) = click;
    }
}

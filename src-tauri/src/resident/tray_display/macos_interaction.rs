//! Menu-bar entries display live readings only; clicks never open a panel.
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon};

/// No click opens a panel. Kept as a typed no-op so the tray event wiring
/// stays explicit and can be removed as a unit once native menus are revised.
pub(super) fn click(_tray: &TrayIcon, _button: MouseButton, _state: MouseButtonState) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_never_request_a_panel() {
        // The function has no side effects; this test only pins its signature.
        let _: fn(&TrayIcon, MouseButton, MouseButtonState) = click;
    }
}

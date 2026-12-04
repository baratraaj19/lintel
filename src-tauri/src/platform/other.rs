//! Fallback for platforms Lintel does not target (Linux). It exists so the crate
//! still builds and its tests still run on a CI machine that is not Windows or
//! macOS. The app itself only supports Windows 10/11 and macOS 14+.

use anyhow::Result;
use tauri::WebviewWindow;

use super::NotchInfo;

pub fn configure(_window: &WebviewWindow) -> Result<()> {
    Ok(())
}

pub fn notch_info(_window: &WebviewWindow) -> NotchInfo {
    NotchInfo::simulated()
}

pub fn set_keyboard_focus(_window: &WebviewWindow, _enabled: bool) -> Result<()> {
    Ok(())
}

pub fn autostart_available() -> bool {
    false
}

pub fn set_autostart(_enabled: bool) -> Result<()> {
    Ok(())
}

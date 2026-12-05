//! Tauri commands. The frontend only sends user intent here and renders snapshots
//! pushed back to it; it never holds state of its own.

use serde_json::Value;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::app;
use crate::modules::ModuleId;
use crate::runtime::{self, SettingsPayload, Snapshot};
use crate::settings::{self, AppSettings};

#[tauri::command]
pub fn lintel_snapshot(app: AppHandle) -> Snapshot {
    runtime::snapshot(&app)
}

#[tauri::command]
pub fn lintel_settings(app: AppHandle) -> SettingsPayload {
    runtime::settings_payload(&app)
}

#[tauri::command]
pub fn lintel_update_setting(
    app: AppHandle,
    key: String,
    value: Value,
) -> Result<SettingsPayload, String> {
    update(&app, &key, value).map_err(|err| err.to_string())
}

fn update(app: &AppHandle, key: &str, value: Value) -> anyhow::Result<SettingsPayload> {
    let runtime = app.state::<runtime::Runtime>();
    {
        let mut settings = settings::write(&runtime.settings);
        settings.apply_value(key, value)?;
        settings.save(&runtime.settings_path)?;
    }

    // Side effects of a setting, applied once, in the right order.
    match key {
        "general.startAtLogin" => {
            let enabled = settings::read(&runtime.settings).general.start_at_login;
            app::apply_autostart(app, enabled);
        }
        "general.screen" => runtime::sync_windows(app)?,
        "general.shortcut" => app::register_shortcut(app),
        _ => {}
    }

    runtime::start_modules(app);
    runtime::apply_geometry(app);
    runtime::emit(app);
    Ok(runtime::settings_payload(app))
}

#[tauri::command]
pub fn lintel_reset_settings(app: AppHandle) -> Result<SettingsPayload, String> {
    reset(&app).map_err(|err| err.to_string())
}

fn reset(app: &AppHandle) -> anyhow::Result<SettingsPayload> {
    let runtime = app.state::<runtime::Runtime>();
    {
        let mut settings = settings::write(&runtime.settings);
        *settings = AppSettings::default();
        settings.normalize();
        settings.save(&runtime.settings_path)?;
    }
    runtime::start_modules(app);
    app::register_shortcut(app);
    runtime::sync_windows(app)?;
    runtime::apply_geometry(app);
    runtime::emit(app);
    Ok(runtime::settings_payload(app))
}

#[tauri::command]
pub fn lintel_expand(app: AppHandle) -> Result<(), String> {
    runtime::expand(&app).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn lintel_collapse(app: AppHandle) -> Result<(), String> {
    runtime::collapse(&app).map_err(|err| err.to_string())
}

/// Called when a text field in the notch gets or loses the keyboard, so the
/// window can be focusable only for as long as it needs to be.
#[tauri::command]
pub fn lintel_keyboard_focus(window: WebviewWindow, enabled: bool) -> Result<(), String> {
    crate::platform::set_keyboard_focus(&window, enabled).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn lintel_dispatch(
    app: AppHandle,
    module: String,
    action: String,
    payload: Value,
) -> Result<(), String> {
    let id = ModuleId::from_key(&module).ok_or_else(|| format!("unknown module '{module}'"))?;
    let runtime = app.state::<runtime::Runtime>();
    let result = runtime
        .modules
        .lock()
        .map_err(|err| err.to_string())?
        .dispatch(id, &action, &payload);
    match result {
        Ok(()) => {
            runtime::emit(&app);
            Ok(())
        }
        Err(err) => Err(err.to_string()),
    }
}

/// Scroll on the pill. Reserved for the volume gesture (Windows can do it per
/// app; macOS cannot without a driver); for now it only logs, so the gesture is
/// wired end to end and does not pretend to do something it cannot.
#[tauri::command]
pub fn lintel_scroll(app: AppHandle, delta: f64) {
    if delta.abs() < f64::EPSILON {
        return;
    }
    log::debug!("pill scroll: {delta:.1}");
    let _ = app;
}

#[tauri::command]
pub fn lintel_set_paused(app: AppHandle, paused: bool) -> Result<(), String> {
    runtime::set_paused(&app, paused).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn lintel_set_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    runtime::set_visible(&app, visible).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn lintel_open_settings(app: AppHandle) -> Result<(), String> {
    app::open_settings(&app).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn lintel_quit(app: AppHandle) {
    app.exit(0);
}

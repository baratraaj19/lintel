//! App wiring: logging, tray icon, global shortcut, settings window, lifecycle.

use std::path::Path;
use std::sync::{Arc, RwLock};

use anyhow::{anyhow, Context, Result};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::platform::{self, NotchInfo};
use crate::runtime::{self, Runtime};
use crate::settings::{self, AppSettings, PlatformSummary, SharedSettings};

fn init_logging() {
    let _ = env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("lintel=info,warn"),
    )
    .try_init();
}

fn platform_summary(notch: NotchInfo, settings_path: &Path) -> PlatformSummary {
    PlatformSummary {
        os: crate::modules::Os::current().as_str().to_string(),
        os_label: if cfg!(target_os = "macos") {
            "macOS 14 or newer".to_string()
        } else if cfg!(target_os = "windows") {
            "Windows 10 / 11".to_string()
        } else {
            "Unsupported platform (development build)".to_string()
        },
        has_hardware_notch: notch.hardware,
        autostart_available: platform::autostart_available(),
        shortcut_default: settings::default_shortcut(),
        settings_path: settings_path.display().to_string(),
    }
}

pub fn run(demo: bool) -> Result<()> {
    init_logging();

    let settings_path = settings::settings_path();
    let (settings, warnings) = match AppSettings::load(&settings_path) {
        Ok((settings, warnings)) => (settings, warnings),
        Err(err) => (
            AppSettings::default(),
            vec![format!(
                "Settings could not be loaded ({err}); defaults are in use."
            )],
        ),
    };

    let shared: SharedSettings = Arc::new(RwLock::new(settings));
    let runtime = Runtime::new(
        shared,
        demo,
        settings_path.clone(),
        warnings,
        platform_summary(NotchInfo::simulated(), &settings_path),
    );

    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        if let Err(err) = runtime::toggle_expanded(app) {
                            log::error!("could not toggle the panel: {err}");
                        }
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            crate::commands::lintel_snapshot,
            crate::commands::lintel_settings,
            crate::commands::lintel_update_setting,
            crate::commands::lintel_reset_settings,
            crate::commands::lintel_expand,
            crate::commands::lintel_collapse,
            crate::commands::lintel_keyboard_focus,
            crate::commands::lintel_dispatch,
            crate::commands::lintel_scroll,
            crate::commands::lintel_set_paused,
            crate::commands::lintel_set_visible,
            crate::commands::lintel_open_settings,
            crate::commands::lintel_quit,
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let handle = app.handle().clone();
            app.manage(runtime);

            setup_tray(&handle).map_err(|err| anyhow!("tray icon: {err}"))?;
            runtime::sync_windows(&handle)?;
            runtime::start_modules(&handle);
            register_shortcut(&handle);
            runtime::emit(&handle);
            runtime::spawn_ticker(handle.clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label().starts_with("notch") {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .context("building the Tauri application")?
        .run(|_app, _event| {});

    Ok(())
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(app, "toggle", "Show / hide notch", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause all features", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Lintel", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle, &settings_item, &pause, &separator, &quit])?;

    let mut builder = TrayIconBuilder::with_id("lintel-tray")
        .tooltip("Lintel")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().0.as_str() {
            "toggle" => {
                if let Err(err) = runtime::toggle_visible(app) {
                    log::error!("could not toggle visibility: {err}");
                }
            }
            "settings" => {
                if let Err(err) = open_settings(app) {
                    log::error!("could not open settings: {err}");
                }
            }
            "pause" => {
                let runtime = app.state::<Runtime>();
                let paused = runtime.ui.lock().map(|ui| ui.paused).unwrap_or(false);
                if let Err(err) = runtime::set_paused(app, !paused) {
                    log::error!("could not change the pause state: {err}");
                }
            }
            "quit" => app.exit(0),
            _ => {}
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

pub fn open_settings(app: &AppHandle) -> Result<()> {
    if let Some(window) = app.get_webview_window("settings") {
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }
    let window =
        WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("settings.html".into()))
            .title("Lintel settings")
            .inner_size(960.0, 720.0)
            .min_inner_size(780.0, 560.0)
            .center()
            .focused(true)
            .build()?;
    window.set_focus()?;
    Ok(())
}

pub fn register_shortcut(app: &AppHandle) {
    let runtime = app.state::<Runtime>();
    let shortcut = settings::read(&runtime.settings).general.shortcut.clone();
    let _ = app.global_shortcut().unregister_all();
    if shortcut.is_empty() {
        return;
    }
    if let Err(err) = app.global_shortcut().register(shortcut.as_str()) {
        runtime.warn(format!(
            "The global shortcut '{shortcut}' could not be registered: {err}"
        ));
    }
}

pub fn apply_autostart(app: &AppHandle, enabled: bool) {
    if !platform::autostart_available() {
        return;
    }
    if let Err(err) = platform::set_autostart(enabled) {
        let runtime = app.state::<Runtime>();
        runtime.warn(format!("Could not change the login item: {err}"));
    }
}

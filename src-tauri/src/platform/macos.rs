//! macOS: an accessory app with a window level above the menu bar.
//!
//! The app runs with `ActivationPolicy::Accessory`, so there is no Dock icon and
//! no menu bar of its own. The notch window joins every Space, ignores Mission
//! Control and never becomes the main window unless a text field asks for it.
//!
//! Notch detection uses `NSScreen.safeAreaInsets` and the two auxiliary top
//! areas, which only return non-zero values around a real camera housing.
//!
//! NOTE: this file is compiled on macOS only and has not been run on a Mac from
//! this machine; see the README for exactly what is verified where.

use anyhow::{anyhow, Result};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSScreen, NSWindow, NSWindowCollectionBehavior};
use tauri::WebviewWindow;

use super::NotchInfo;

/// `NSStatusWindowLevel` is 25; one above it floats over the menu bar.
const ABOVE_MENU_BAR: isize = 26;

fn ns_window(window: &WebviewWindow) -> Result<&'static NSWindow> {
    let pointer = window
        .ns_window()
        .map_err(|err| anyhow!("no NSWindow: {err}"))? as *mut NSWindow;
    if pointer.is_null() {
        return Err(anyhow!("no NSWindow"));
    }
    // AppKit hands out an unretained pointer that lives as long as the window,
    // which is for the lifetime of the app.
    Ok(unsafe { &*pointer })
}

pub fn configure(window: &WebviewWindow) -> Result<()> {
    let ns_window = ns_window(window)?;
    unsafe {
        ns_window.setLevel(ABOVE_MENU_BAR);
        ns_window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        ns_window.setMovable(false);
        ns_window.setOpaque(false);
        ns_window.setHasShadow(false);
        ns_window.setIgnoresMouseEvents(false);
    }
    Ok(())
}

pub fn notch_info(_window: &WebviewWindow) -> NotchInfo {
    let Some(main_thread) = MainThreadMarker::new() else {
        return NotchInfo::simulated();
    };
    let Some(screen) = NSScreen::mainScreen(main_thread) else {
        return NotchInfo::simulated();
    };
    let insets = screen.safeAreaInsets();
    if insets.top <= 0.0 {
        return NotchInfo::simulated();
    }
    let frame = screen.frame();
    let left = screen.auxiliaryTopLeftArea();
    let right = screen.auxiliaryTopRightArea();
    let width = frame.size.width - left.size.width - right.size.width;
    if width <= 0.0 {
        return NotchInfo::simulated();
    }
    NotchInfo {
        hardware: true,
        width,
        height: insets.top,
    }
}

pub fn set_keyboard_focus(window: &WebviewWindow, enabled: bool) -> Result<()> {
    if enabled {
        window.set_focus()?;
    }
    Ok(())
}

pub fn autostart_available() -> bool {
    true
}

fn launch_agent_path() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        std::path::PathBuf::from(home)
            .join("Library/LaunchAgents")
            .join("app.lintel.notch.plist"),
    )
}

/// A per-user LaunchAgent; removing the file is the whole uninstall.
pub fn set_autostart(enabled: bool) -> Result<()> {
    let path = launch_agent_path().ok_or_else(|| anyhow!("no HOME directory"))?;
    if !enabled {
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let exe = std::env::current_exe()?;
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>app.lintel.notch</string>
  <key>ProgramArguments</key><array><string>{}</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#,
        exe.display()
    );
    std::fs::write(&path, plist)?;
    Ok(())
}

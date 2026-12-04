//! Windows: an always-on-top tool window that is not in the taskbar and does not
//! take focus when clicked.
//!
//! `WS_EX_TOOLWINDOW` keeps it out of the taskbar and Alt+Tab. `WS_EX_NOACTIVATE`
//! is what makes a click on the notch land in the webview without pulling the
//! window into the foreground; it is removed again only while a text field has
//! the keyboard, and put back when that field loses it.

use std::os::windows::process::CommandExt;
use std::process::Command;

use anyhow::{anyhow, Result};
use tauri::WebviewWindow;

use super::NotchInfo;

const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_NOACTIVATE: isize = 0x0800_0000;
const HWND_TOPMOST: isize = -1;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOACTIVATE: u32 = 0x0010;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Lintel";

#[link(name = "user32")]
extern "system" {
    fn GetWindowLongPtrW(window: isize, index: i32) -> isize;
    fn SetWindowLongPtrW(window: isize, index: i32, value: isize) -> isize;
    fn SetWindowPos(
        window: isize,
        insert_after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
}

fn raw_hwnd(window: &WebviewWindow) -> Result<isize> {
    let handle = window
        .hwnd()
        .map_err(|err| anyhow!("no window handle: {err}"))?;
    Ok(handle.0 as isize)
}

pub fn configure(window: &WebviewWindow) -> Result<()> {
    let hwnd = raw_hwnd(window)?;
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            style | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        );
        // Re-assert topmost without activating: some shells raise full screen
        // windows above everything when they open.
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
    Ok(())
}

/// Windows always gets a simulated notch: no Windows laptop reports a camera
/// cutout through a public API.
pub fn notch_info(_window: &WebviewWindow) -> NotchInfo {
    NotchInfo::simulated()
}

/// Let the notch take the keyboard only while a text field is focused.
pub fn set_keyboard_focus(window: &WebviewWindow, enabled: bool) -> Result<()> {
    let hwnd = raw_hwnd(window)?;
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = if enabled {
            style & !WS_EX_NOACTIVATE
        } else {
            style | WS_EX_NOACTIVATE
        };
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
    }
    if enabled {
        let _ = window.set_focus();
    }
    Ok(())
}

pub fn autostart_available() -> bool {
    true
}

/// Start at login is a single HKCU Run value, so uninstalling is one command.
pub fn set_autostart(enabled: bool) -> Result<()> {
    let status = if enabled {
        let exe = std::env::current_exe()?;
        Command::new("reg")
            .args(["add", RUN_KEY, "/v", RUN_VALUE, "/t", "REG_SZ", "/d"])
            .arg(format!("\"{}\"", exe.display()))
            .arg("/f")
            .creation_flags(CREATE_NO_WINDOW)
            .status()?
    } else {
        Command::new("reg")
            .args(["delete", RUN_KEY, "/v", RUN_VALUE, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .status()?
    };
    if status.success() {
        Ok(())
    } else {
        Err(anyhow!("reg.exe failed with {status}"))
    }
}

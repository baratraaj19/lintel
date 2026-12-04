//! OS-specific window plumbing.
//!
//! Only the notch window needs anything unusual: it must sit above everything,
//! never appear in the taskbar or Dock, and normally never take keyboard focus.
//! Everything else is ordinary Tauri code that lives in `runtime.rs`.

use serde::Serialize;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod other;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub use other::*;
#[cfg(target_os = "windows")]
pub use windows::*;

/// The camera notch the hardware already has, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotchInfo {
    pub hardware: bool,
    pub width: f64,
    pub height: f64,
}

impl NotchInfo {
    pub const fn simulated() -> Self {
        Self {
            hardware: false,
            width: 0.0,
            height: 0.0,
        }
    }
}

//! Media: now playing from any app.
//!
//! Windows: `GlobalSystemMediaTransportControlsSessionManager` through the
//! `windows` crate.
//! macOS: MediaRemote is closed to third-party apps; the plan is a MediaRemote
//! adapter helper with an AppleScript fallback for Music and Spotify.

use anyhow::Result;

use crate::modules::{Module, ModuleContext, ModuleId};

pub struct MediaModule;

impl MediaModule {
    pub fn new() -> Self {
        Self
    }
}

impl Default for MediaModule {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for MediaModule {
    fn id(&self) -> ModuleId {
        ModuleId::Media
    }

    fn name(&self) -> &'static str {
        "Media"
    }

    fn description(&self) -> &'static str {
        "Now playing from any app: artwork, title, artist, seeking, transport controls and a small level meter."
    }

    fn default_enabled(&self) -> bool {
        true
    }

    fn arrives(&self) -> Option<&'static str> {
        Some("Step 2")
    }

    fn start(&mut self, _ctx: &ModuleContext) -> Result<()> {
        // Step 2: attach to the platform media session and start polling only
        // while the panel or the pill is visible.
        Ok(())
    }

    fn stop(&mut self) {}
}

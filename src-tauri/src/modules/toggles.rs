//! Quick toggles: dark mode, microphone mute, Do Not Disturb, lock, keep awake
//! and a camera mirror preview.
//!
//! Each toggle is implemented per OS and hidden where it cannot work.

use anyhow::Result;

use crate::modules::{Module, ModuleContext, ModuleId};

pub struct TogglesModule;

impl TogglesModule {
    pub fn new() -> Self {
        Self
    }
}

impl Default for TogglesModule {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for TogglesModule {
    fn id(&self) -> ModuleId {
        ModuleId::Toggles
    }

    fn name(&self) -> &'static str {
        "Quick toggles"
    }

    fn description(&self) -> &'static str {
        "Dark mode, microphone mute, Do Not Disturb, lock, keep awake and a camera mirror."
    }

    fn default_enabled(&self) -> bool {
        true
    }

    fn arrives(&self) -> Option<&'static str> {
        Some("Step 7")
    }

    fn start(&mut self, _ctx: &ModuleContext) -> Result<()> {
        Ok(())
    }

    fn stop(&mut self) {}
}

//! Downloads: watch the Downloads folder for files still being written.
//!
//! Partial downloads are recognised by their temporary extension
//! (`.crdownload`, `.part`, `.download`) or by a size that keeps growing.
//! Progress is only claimed when it can actually be worked out.

use anyhow::Result;

use crate::modules::{Module, ModuleContext, ModuleId};

pub struct DownloadsModule;

impl DownloadsModule {
    pub fn new() -> Self {
        Self
    }
}

impl Default for DownloadsModule {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for DownloadsModule {
    fn id(&self) -> ModuleId {
        ModuleId::Downloads
    }

    fn name(&self) -> &'static str {
        "Downloads"
    }

    fn description(&self) -> &'static str {
        "Files arriving in your Downloads folder, with size and progress, plus recently finished files."
    }

    fn default_enabled(&self) -> bool {
        true
    }

    fn arrives(&self) -> Option<&'static str> {
        Some("Step 5")
    }

    fn start(&mut self, _ctx: &ModuleContext) -> Result<()> {
        Ok(())
    }

    fn stop(&mut self) {}
}

//! Scratchpad: quick notes in tabs, autosaved, with a Markdown preview.

use anyhow::Result;

use crate::modules::{Module, ModuleContext, ModuleId};

pub struct ScratchpadModule;

impl ScratchpadModule {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ScratchpadModule {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for ScratchpadModule {
    fn id(&self) -> ModuleId {
        ModuleId::Scratchpad
    }

    fn name(&self) -> &'static str {
        "Scratchpad"
    }

    fn description(&self) -> &'static str {
        "Quick notes in tabs, saved as you type, with a Markdown preview."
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

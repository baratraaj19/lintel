//! Clipboard history: off by default.
//!
//! Text and image items with search, pin and click-to-copy. Concealed items
//! (password managers set the platform "exclude from history" flag) are never
//! stored, on either platform.

use anyhow::Result;

use crate::modules::{Module, ModuleContext, ModuleId};

pub struct ClipboardModule;

impl ClipboardModule {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ClipboardModule {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for ClipboardModule {
    fn id(&self) -> ModuleId {
        ModuleId::Clipboard
    }

    fn name(&self) -> &'static str {
        "Clipboard history"
    }

    fn description(&self) -> &'static str {
        "The last few text and image items, searchable and pinnable. Password-manager copies are never stored."
    }

    fn default_enabled(&self) -> bool {
        false
    }

    fn arrives(&self) -> Option<&'static str> {
        Some("Step 7")
    }

    fn start(&mut self, _ctx: &ModuleContext) -> Result<()> {
        Ok(())
    }

    fn stop(&mut self) {}
}

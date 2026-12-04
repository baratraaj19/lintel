//! Shelf: park a file, some text or a link on the notch and drag it back out.
//!
//! Items are stored as paths, never as copies, so the shelf survives a restart
//! without duplicating anything.

use anyhow::Result;

use crate::modules::{Module, ModuleContext, ModuleId};

pub struct ShelfModule;

impl ShelfModule {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ShelfModule {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for ShelfModule {
    fn id(&self) -> ModuleId {
        ModuleId::Shelf
    }

    fn name(&self) -> &'static str {
        "Shelf"
    }

    fn description(&self) -> &'static str {
        "Drop files, text or links on the notch and drag them back out into any app."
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

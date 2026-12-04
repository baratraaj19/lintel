//! System: battery, CPU, memory and network throughput.
//!
//! Stats come from `sysinfo`; battery state from the platform API. The pill
//! shows a battery activity when charging starts or the level gets low.

use anyhow::Result;

use crate::modules::{Module, ModuleContext, ModuleId};

pub struct SystemModule;

impl SystemModule {
    pub fn new() -> Self {
        Self
    }
}

impl Default for SystemModule {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for SystemModule {
    fn id(&self) -> ModuleId {
        ModuleId::System
    }

    fn name(&self) -> &'static str {
        "System"
    }

    fn description(&self) -> &'static str {
        "Battery level and charging state, plus CPU, memory and network up/down with sparklines."
    }

    fn default_enabled(&self) -> bool {
        true
    }

    fn arrives(&self) -> Option<&'static str> {
        Some("Step 4")
    }

    fn start(&mut self, _ctx: &ModuleContext) -> Result<()> {
        Ok(())
    }

    fn stop(&mut self) {}
}

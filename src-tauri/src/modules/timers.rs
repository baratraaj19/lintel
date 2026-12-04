//! Timers: several countdowns, a stopwatch and Pomodoro.
//!
//! A running countdown claims the pill; a finished one pulses the notch and
//! plays a short sound.

use anyhow::Result;

use crate::modules::{Module, ModuleContext, ModuleId};

pub struct TimersModule;

impl TimersModule {
    pub fn new() -> Self {
        Self
    }
}

impl Default for TimersModule {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for TimersModule {
    fn id(&self) -> ModuleId {
        ModuleId::Timers
    }

    fn name(&self) -> &'static str {
        "Timers"
    }

    fn description(&self) -> &'static str {
        "Countdown timers, a stopwatch and a Pomodoro cycle, with a live countdown on the pill."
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

//! Calendar: today's and tomorrow's events.
//!
//! Sources are ICS/webcal URLs on both platforms (Google, Outlook, iCloud all
//! publish one) and, on macOS, EventKit with permission. A meeting claims the
//! pill a few minutes before it starts.

use anyhow::Result;

use crate::modules::{Module, ModuleContext, ModuleId, Os};

pub struct CalendarModule;

impl CalendarModule {
    pub fn new() -> Self {
        Self
    }
}

impl Default for CalendarModule {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for CalendarModule {
    fn id(&self) -> ModuleId {
        ModuleId::Calendar
    }

    fn name(&self) -> &'static str {
        "Calendar"
    }

    fn description(&self) -> &'static str {
        "Today and tomorrow from any ICS feed, plus EventKit on macOS, with a heads-up before a meeting."
    }

    fn default_enabled(&self) -> bool {
        true
    }

    fn platforms(&self) -> &'static [Os] {
        super::BOTH_OS
    }

    fn arrives(&self) -> Option<&'static str> {
        Some("Step 6")
    }

    fn start(&mut self, _ctx: &ModuleContext) -> Result<()> {
        Ok(())
    }

    fn stop(&mut self) {}
}

//! Coding agents: live Claude Code, Codex and OpenCode sessions.
//!
//! Read-only by default: the modules tail the JSONL transcripts and rollout
//! files the agents already write (`notify` plus a two second fallback poll),
//! reading incrementally from the last byte offset and tolerating a half
//! written final line.

use anyhow::Result;

use crate::modules::{Module, ModuleContext, ModuleId};

pub struct AgentsModule;

impl AgentsModule {
    pub fn new() -> Self {
        Self
    }
}

impl Default for AgentsModule {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for AgentsModule {
    fn id(&self) -> ModuleId {
        ModuleId::Agents
    }

    fn name(&self) -> &'static str {
        "Coding agents"
    }

    fn description(&self) -> &'static str {
        "Claude Code, Codex and OpenCode sessions with state, current action, elapsed time and tokens used."
    }

    fn default_enabled(&self) -> bool {
        true
    }

    fn arrives(&self) -> Option<&'static str> {
        Some("Step 3")
    }

    fn start(&mut self, _ctx: &ModuleContext) -> Result<()> {
        // Step 3: locate the agent state directories for this machine, then
        // watch them (notify + 2 s fallback poll). No agent config is touched.
        Ok(())
    }

    fn stop(&mut self) {}
}

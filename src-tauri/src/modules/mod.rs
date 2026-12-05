//! The module framework.
//!
//! Every feature is a `Module`. The manager owns them, starts and stops them as
//! the user turns them on and off, and collects the live activities they want to
//! put on the pill. Nothing here polls on its own: a module that is stopped holds
//! no thread, no device and no permission.

use std::collections::{BTreeMap, HashSet};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::activity::Activity;
use crate::settings::{AppSettings, SharedSettings};

pub mod agents;
pub mod calendar;
pub mod clipboard;
pub mod downloads;
pub mod media;
pub mod scratchpad;
pub mod shelf;
pub mod system;
pub mod timers;
pub mod toggles;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleId {
    Media,
    Agents,
    Timers,
    Downloads,
    Shelf,
    Calendar,
    Clipboard,
    Scratchpad,
    Toggles,
    System,
}

impl ModuleId {
    pub const ALL: [ModuleId; 10] = [
        Self::Media,
        Self::Agents,
        Self::Timers,
        Self::Downloads,
        Self::Shelf,
        Self::Calendar,
        Self::Clipboard,
        Self::Scratchpad,
        Self::Toggles,
        Self::System,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Media => "media",
            Self::Agents => "agents",
            Self::Timers => "timers",
            Self::Downloads => "downloads",
            Self::Shelf => "shelf",
            Self::Calendar => "calendar",
            Self::Clipboard => "clipboard",
            Self::Scratchpad => "scratchpad",
            Self::Toggles => "toggles",
            Self::System => "system",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|module| module.as_str() == key)
    }

    /// Which tab of the expanded panel the module's content lives in.
    pub const fn tab(self) -> &'static str {
        match self {
            Self::Media => "media",
            Self::Agents => "agents",
            Self::Shelf => "shelf",
            _ => "tools",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Windows,
    Macos,
}

impl Os {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Macos => "macos",
        }
    }

    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Macos
        } else {
            Self::Windows
        }
    }
}

pub const BOTH_OS: &[Os] = &[Os::Windows, Os::Macos];

/// What the UI (and the settings window) needs to know about a module.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleDescriptor {
    pub id: ModuleId,
    pub key: String,
    pub name: String,
    pub description: String,
    pub implemented: bool,
    pub enabled: bool,
    pub running: bool,
    pub default_enabled: bool,
    pub arrives: Option<String>,
    pub platforms: Vec<String>,
    pub tab: String,
}

/// Everything a module may touch. Modules never hold the Tauri window themselves.
#[derive(Clone)]
pub struct ModuleContext {
    // Read by the real implementations from step 2 on; the step 1 placeholders
    // only need to exist so the framework has one context type.
    #[allow(dead_code)]
    pub app: tauri::AppHandle,
    #[allow(dead_code)]
    pub settings: SharedSettings,
}

pub trait Module: Send {
    fn id(&self) -> ModuleId;
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;

    /// Not implemented yet: the module can be started, but does nothing.
    fn implemented(&self) -> bool {
        false
    }

    fn default_enabled(&self) -> bool {
        false
    }

    /// "Step 4" for modules that do not exist yet, so the UI can say so.
    fn arrives(&self) -> Option<&'static str> {
        None
    }

    fn platforms(&self) -> &'static [Os] {
        BOTH_OS
    }

    fn start(&mut self, ctx: &ModuleContext) -> Result<()>;
    fn stop(&mut self);

    /// The module's own snapshot for its panel, serialised as-is.
    fn state(&self) -> Value {
        Value::Null
    }

    fn handle_action(&mut self, action: &str, payload: &Value) -> Result<()> {
        let _ = (action, payload);
        Ok(())
    }

    /// At most one live activity per module; the manager merges them.
    fn live_activity(&self) -> Option<Activity> {
        None
    }
}

pub struct ModuleManager {
    modules: Vec<Box<dyn Module>>,
    running: HashSet<ModuleId>,
}

impl ModuleManager {
    pub fn new() -> Self {
        Self {
            modules: vec![
                Box::new(media::MediaModule::new()),
                Box::new(agents::AgentsModule::new()),
                Box::new(timers::TimersModule::new()),
                Box::new(downloads::DownloadsModule::new()),
                Box::new(shelf::ShelfModule::new()),
                Box::new(calendar::CalendarModule::new()),
                Box::new(clipboard::ClipboardModule::new()),
                Box::new(scratchpad::ScratchpadModule::new()),
                Box::new(toggles::TogglesModule::new()),
                Box::new(system::SystemModule::new()),
            ],
            running: HashSet::new(),
        }
    }

    fn default_enabled(&self, id: ModuleId) -> bool {
        self.modules
            .iter()
            .find(|module| module.id() == id)
            .map(|module| module.default_enabled())
            .unwrap_or(false)
    }

    pub fn is_enabled(&self, settings: &AppSettings, id: ModuleId) -> bool {
        settings.module_enabled(id.as_str(), self.default_enabled(id))
    }

    pub fn descriptors(&self, settings: &AppSettings) -> Vec<ModuleDescriptor> {
        self.modules
            .iter()
            .map(|module| {
                let id = module.id();
                ModuleDescriptor {
                    id,
                    key: id.as_str().to_string(),
                    name: module.name().to_string(),
                    description: module.description().to_string(),
                    implemented: module.implemented(),
                    enabled: self.is_enabled(settings, id),
                    running: self.running.contains(&id),
                    default_enabled: module.default_enabled(),
                    arrives: module.arrives().map(str::to_string),
                    platforms: module
                        .platforms()
                        .iter()
                        .map(|os| os.as_str().to_string())
                        .collect(),
                    tab: id.tab().to_string(),
                }
            })
            .collect()
    }

    /// Apply the settings: start what should run, stop what should not.
    /// Returns human-readable warnings, never fails the whole app for one module.
    pub fn sync(&mut self, ctx: &ModuleContext, settings: &AppSettings) -> Vec<String> {
        let wanted: Vec<(ModuleId, bool, bool)> = self
            .modules
            .iter()
            .map(|module| {
                let id = module.id();
                let supported = module.platforms().contains(&Os::current());
                (id, self.is_enabled(settings, id) && supported, supported)
            })
            .collect();

        let mut warnings = Vec::new();
        for (index, (id, want_running, supported)) in wanted.into_iter().enumerate() {
            if !supported {
                if self.running.remove(&id) {
                    self.modules[index].stop();
                }
                continue;
            }
            if want_running && !self.running.contains(&id) {
                match self.modules[index].start(ctx) {
                    Ok(()) => {
                        self.running.insert(id);
                    }
                    Err(err) => warnings.push(format!("{}: {err}", id.as_str())),
                }
            } else if !want_running && self.running.contains(&id) {
                self.modules[index].stop();
                self.running.remove(&id);
            }
        }
        warnings
    }

    pub fn stop_all(&mut self) {
        for module in self.modules.iter_mut() {
            if self.running.contains(&module.id()) {
                module.stop();
            }
        }
        self.running.clear();
    }

    pub fn activities(&self) -> Vec<Activity> {
        self.modules
            .iter()
            .filter(|module| self.running.contains(&module.id()))
            .filter_map(|module| module.live_activity())
            .collect()
    }

    /// Every running module's own state, keyed by module key, for the panel.
    pub fn states(&self) -> BTreeMap<String, Value> {
        self.modules
            .iter()
            .filter(|module| self.running.contains(&module.id()))
            .map(|module| (module.id().as_str().to_string(), module.state()))
            .collect()
    }

    pub fn dispatch(&mut self, id: ModuleId, action: &str, payload: &Value) -> Result<()> {
        let module = self
            .modules
            .iter_mut()
            .find(|module| module.id() == id)
            .ok_or_else(|| anyhow::anyhow!("unknown module '{id:?}'"))?;
        if !self.running.contains(&id) {
            return Err(anyhow::anyhow!("module '{}' is not running", id.as_str()));
        }
        module.handle_action(action, payload)
    }
}

impl Default for ModuleManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_module_has_a_unique_key() {
        let manager = ModuleManager::new();
        let settings = AppSettings::default();
        let descriptors = manager.descriptors(&settings);
        assert_eq!(descriptors.len(), ModuleId::ALL.len());
        let mut keys: Vec<String> = descriptors.iter().map(|d| d.key.clone()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), ModuleId::ALL.len());
    }

    #[test]
    fn tabs_are_the_five_panel_tabs() {
        let allowed = ["media", "agents", "shelf", "tools"];
        for id in ModuleId::ALL {
            assert!(allowed.contains(&id.tab()), "unexpected tab for {id:?}");
        }
    }
}

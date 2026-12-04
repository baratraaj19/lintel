//! Settings model, on-disk persistence and the schema the settings window renders.
//!
//! Everything the user can change lives in `AppSettings`. The settings window does
//! not know any setting by name: the Rust side describes pages, sections and fields
//! (`SettingsSchema`) and the frontend renders whatever it is given.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use anyhow::{anyhow, Context, Result};
use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::activity::{default_priority, ActivityKind};
use crate::modules::ModuleDescriptor;

pub type SharedSettings = Arc<RwLock<AppSettings>>;

/// Lock helpers that survive a poisoned lock instead of panicking inside the UI loop.
pub fn read(settings: &SharedSettings) -> RwLockReadGuard<'_, AppSettings> {
    settings.read().unwrap_or_else(|poison| poison.into_inner())
}

pub fn write(settings: &SharedSettings) -> RwLockWriteGuard<'_, AppSettings> {
    settings
        .write()
        .unwrap_or_else(|poison| poison.into_inner())
}

/// `%APPDATA%\Lintel` on Windows, `~/Library/Application Support/Lintel` on macOS.
pub fn config_dir() -> PathBuf {
    BaseDirs::new()
        .map(|dirs| dirs.config_dir().join("Lintel"))
        .unwrap_or_else(|| PathBuf::from(".lintel"))
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdleStyle {
    /// A small black pill at the top of the screen.
    #[default]
    Pill,
    /// Nothing visible until something happens or the shortcut is pressed.
    Hidden,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenChoice {
    /// The main screen (the one holding the menu bar / taskbar).
    #[default]
    Primary,
    /// The screen the pointer is on.
    Active,
    /// Draw a notch on every screen.
    All,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimationSpeed {
    Gentle,
    #[default]
    Normal,
    Snappy,
}

pub fn default_shortcut() -> String {
    if cfg!(target_os = "macos") {
        "Cmd+Option+Space".to_string()
    } else {
        "Ctrl+Alt+Space".to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    pub start_at_login: bool,
    pub screen: ScreenChoice,
    pub idle_style: IdleStyle,
    pub shortcut: String,
    pub animation_speed: AnimationSpeed,
    pub reduced_motion: bool,
    pub hover_delay_ms: u32,
    pub close_delay_ms: u32,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            start_at_login: false,
            screen: ScreenChoice::Primary,
            idle_style: IdleStyle::Pill,
            shortcut: default_shortcut(),
            animation_speed: AnimationSpeed::Normal,
            reduced_motion: false,
            hover_delay_ms: 320,
            close_delay_ms: 380,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LiveActivitySettings {
    /// Highest priority first.
    pub priority: Vec<ActivityKind>,
    pub rotate_seconds: u32,
    /// Show two activities side by side instead of rotating a single one in.
    pub show_two: bool,
}

impl Default for LiveActivitySettings {
    fn default() -> Self {
        Self {
            priority: default_priority(),
            rotate_seconds: 6,
            show_two: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModuleSettings {
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub general: GeneralSettings,
    pub live_activity: LiveActivitySettings,
    /// Only settings the user has actually touched are stored here; the defaults
    /// come from each module, so enabling a module in a later version is not
    /// fighting a stale `false` written by an older one.
    pub modules: BTreeMap<String, ModuleSettings>,
}

impl AppSettings {
    /// Load settings, tolerating a missing file. A corrupt file is moved aside
    /// rather than deleted so nothing the user typed is silently destroyed.
    pub fn load(path: &Path) -> Result<(Self, Vec<String>)> {
        let mut warnings = Vec::new();
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Ok((Self::default(), warnings))
            }
            Err(err) => {
                return Err(err).with_context(|| format!("reading {}", path.display()));
            }
        };
        let mut settings: Self = match serde_json::from_str(&text) {
            Ok(settings) => settings,
            Err(err) => {
                let backup = path.with_file_name("settings.invalid.json");
                let _ = fs::rename(path, &backup);
                warnings.push(format!(
                    "settings.json could not be read ({err}). It was moved to {} and defaults are in use.",
                    backup.display()
                ));
                Self::default()
            }
        };
        settings.normalize();
        Ok((settings, warnings))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(self)?;
        let tmp = path.with_file_name("settings.json.tmp");
        fs::write(&tmp, text).with_context(|| format!("writing {}", tmp.display()))?;
        fs::rename(&tmp, path).with_context(|| format!("replacing {}", path.display()))?;
        Ok(())
    }

    /// Apply a `dotted.key` patch coming from the settings window.
    pub fn apply_value(&mut self, key: &str, value: Value) -> Result<()> {
        if key.is_empty() || key.split('.').any(str::is_empty) {
            return Err(anyhow!("invalid settings key '{key}'"));
        }
        let mut root = serde_json::to_value(&*self)?;
        let segments: Vec<&str> = key.split('.').collect();
        // The serialized model is the list of valid paths, so anything missing
        // from it is a typo. Without this check `general.nonsense` would be
        // written to the settings file and silently ignored. Module entries are
        // the exception: any module id may be stored, even one this build does
        // not know yet.
        if segments[0] != "modules" {
            let mut node = &root;
            for segment in segments.iter().copied() {
                node = node
                    .get(segment)
                    .ok_or_else(|| anyhow!("unknown settings key '{key}'"))?;
            }
        } else if root.get("modules").is_none() {
            return Err(anyhow!("unknown settings group '{key}'"));
        }
        set_path(&mut root, &segments, value)?;
        let mut next: Self = serde_json::from_value(root)
            .with_context(|| format!("'{key}' rejected by the settings model"))?;
        next.normalize();
        *self = next;
        Ok(())
    }

    pub fn normalize(&mut self) {
        self.general.hover_delay_ms = self.general.hover_delay_ms.min(3_000);
        self.general.close_delay_ms = self.general.close_delay_ms.min(5_000);
        self.live_activity.rotate_seconds = self.live_activity.rotate_seconds.clamp(2, 60);
        self.general.shortcut = self.general.shortcut.trim().to_string();

        // Every kind must appear exactly once, in an order the user chose.
        let mut seen = Vec::new();
        for kind in self.live_activity.priority.iter().copied() {
            if !seen.contains(&kind) {
                seen.push(kind);
            }
        }
        for kind in default_priority() {
            if !seen.contains(&kind) {
                seen.push(kind);
            }
        }
        self.live_activity.priority = seen;
    }

    pub fn module_enabled(&self, id: &str, default: bool) -> bool {
        self.modules
            .get(id)
            .map(|settings| settings.enabled)
            .unwrap_or(default)
    }
}

fn set_path(node: &mut Value, segments: &[&str], value: Value) -> Result<()> {
    let object = node
        .as_object_mut()
        .ok_or_else(|| anyhow!("'{}' is not a settings group", segments[0]))?;
    if segments.len() == 1 {
        object.insert(segments[0].to_string(), value);
        return Ok(());
    }
    let child = object
        .entry(segments[0].to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    set_path(child, &segments[1..], value)
}

// ---------------------------------------------------------------------------
// Settings schema (what the settings window draws)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldKind {
    Bool,
    Select,
    Text,
    Number,
    Priority,
    Permissions,
    Action,
    Note,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldOption {
    pub value: String,
    pub label: String,
}

impl FieldOption {
    fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingField {
    pub key: String,
    pub label: String,
    pub kind: FieldKind,
    pub help: Option<String>,
    pub value: Value,
    pub options: Vec<FieldOption>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
}

impl SettingField {
    fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        kind: FieldKind,
        value: Value,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            kind,
            help: None,
            value,
            options: Vec::new(),
            min: None,
            max: None,
            step: None,
        }
    }

    fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    fn options(mut self, options: Vec<FieldOption>) -> Self {
        self.options = options;
        self
    }

    fn range(mut self, min: f64, max: f64, step: f64) -> Self {
        self.min = Some(min);
        self.max = Some(max);
        self.step = Some(step);
        self
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSection {
    pub title: String,
    pub fields: Vec<SettingField>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPage {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub sections: Vec<SettingsSection>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformSummary {
    pub os: String,
    pub os_label: String,
    pub has_hardware_notch: bool,
    pub autostart_available: bool,
    pub shortcut_default: String,
    pub settings_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionInfo {
    pub id: String,
    pub title: String,
    pub why: String,
    pub module: String,
    pub platforms: Vec<String>,
    pub requested_when: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSchema {
    pub pages: Vec<SettingsPage>,
    pub platform: PlatformSummary,
    pub warnings: Vec<String>,
    pub version: String,
}

impl AppSettings {
    pub fn schema(
        &self,
        modules: &[ModuleDescriptor],
        platform: PlatformSummary,
        warnings: Vec<String>,
    ) -> SettingsSchema {
        let mut pages = vec![self.general_page(), self.live_activity_page()];

        for module in modules {
            pages.push(module_page(module));
        }

        pages.push(self.permissions_page(modules));
        pages.push(SettingsPage {
            id: "about".into(),
            title: "About".into(),
            subtitle: "Lintel 0.1.0 — an original notch hub for Windows and macOS.".into(),
            sections: vec![SettingsSection {
                title: "Details".into(),
                fields: vec![
                    SettingField::new(
                        "about.platform",
                        "Platform",
                        FieldKind::Note,
                        json!(platform.os_label),
                    ),
                    SettingField::new(
                        "about.settings",
                        "Settings file",
                        FieldKind::Note,
                        json!(platform.settings_path),
                    ),
                    SettingField::new(
                        "about.privacy",
                        "Privacy",
                        FieldKind::Note,
                        json!("No telemetry, no accounts. Lintel only reaches the network for features you turn on (lyrics and ICS calendar feeds)."),
                    ),
                ],
            }],
        });

        SettingsSchema {
            pages,
            platform,
            warnings,
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    fn general_page(&self) -> SettingsPage {
        let general = &self.general;
        SettingsPage {
            id: "general".into(),
            title: "General".into(),
            subtitle: "Where the notch lives and how it moves.".into(),
            sections: vec![
                SettingsSection {
                    title: "Startup".into(),
                    fields: vec![
                        SettingField::new(
                            "general.startAtLogin",
                            "Start at login",
                            FieldKind::Bool,
                            json!(general.start_at_login),
                        )
                        .help("Adds Lintel to your user login items. Nothing is installed system-wide."),
                        SettingField::new(
                            "general.screen",
                            "Screen",
                            FieldKind::Select,
                            json!(general.screen),
                        )
                        .options(vec![
                            FieldOption::new("primary", "Main screen"),
                            FieldOption::new("active", "Screen with the pointer"),
                            FieldOption::new("all", "All screens"),
                        ]),
                    ],
                },
                SettingsSection {
                    title: "Notch".into(),
                    fields: vec![
                        SettingField::new(
                            "general.idleStyle",
                            "When idle",
                            FieldKind::Select,
                            json!(general.idle_style),
                        )
                        .options(vec![
                            FieldOption::new("pill", "Show a small pill"),
                            FieldOption::new("hidden", "Hide completely"),
                        ]),
                        SettingField::new(
                            "general.hoverDelayMs",
                            "Hover delay before expanding",
                            FieldKind::Number,
                            json!(general.hover_delay_ms),
                        )
                        .range(0.0, 1500.0, 20.0)
                        .help("Milliseconds the pointer must rest on the notch."),
                        SettingField::new(
                            "general.closeDelayMs",
                            "Delay before collapsing",
                            FieldKind::Number,
                            json!(general.close_delay_ms),
                        )
                        .range(0.0, 2000.0, 20.0)
                        .help("Milliseconds after the pointer leaves."),
                    ],
                },
                SettingsSection {
                    title: "Keyboard".into(),
                    fields: vec![SettingField::new(
                        "general.shortcut",
                        "Global shortcut",
                        FieldKind::Text,
                        json!(general.shortcut),
                    )
                    .help(format!(
                        "Toggles the expanded panel. Default: {}",
                        default_shortcut()
                    ))],
                },
                SettingsSection {
                    title: "Motion".into(),
                    fields: vec![
                        SettingField::new(
                            "general.animationSpeed",
                            "Animation speed",
                            FieldKind::Select,
                            json!(general.animation_speed),
                        )
                        .options(vec![
                            FieldOption::new("gentle", "Gentle"),
                            FieldOption::new("normal", "Normal"),
                            FieldOption::new("snappy", "Snappy"),
                        ]),
                        SettingField::new(
                            "general.reducedMotion",
                            "Reduced motion",
                            FieldKind::Bool,
                            json!(general.reduced_motion),
                        )
                        .help("Skips the spring transitions and the live waveform animation."),
                    ],
                },
                SettingsSection {
                    title: "Reset".into(),
                    fields: vec![SettingField::new(
                        "action.reset",
                        "Reset every setting",
                        FieldKind::Action,
                        json!("reset"),
                    )
                    .help("Deletes nothing else: the next save rewrites settings.json with defaults.")],
                },
            ],
        }
    }

    fn live_activity_page(&self) -> SettingsPage {
        let live = &self.live_activity;
        SettingsPage {
            id: "live-activity".into(),
            title: "Live activity".into(),
            subtitle: "What the pill shows, and in which order when several things happen at once."
                .into(),
            sections: vec![SettingsSection {
                title: "Priority".into(),
                fields: vec![
                    SettingField::new(
                        "liveActivity.priority",
                        "Order",
                        FieldKind::Priority,
                        json!(live.priority),
                    )
                    .help("Highest first. Use the arrows to reorder."),
                    SettingField::new(
                        "liveActivity.showTwo",
                        "Show two activities side by side",
                        FieldKind::Bool,
                        json!(live.show_two),
                    ),
                    SettingField::new(
                        "liveActivity.rotateSeconds",
                        "Rotate every (seconds)",
                        FieldKind::Number,
                        json!(live.rotate_seconds),
                    )
                    .range(2.0, 60.0, 1.0),
                ],
            }],
        }
    }

    fn permissions_page(&self, modules: &[ModuleDescriptor]) -> SettingsPage {
        let permissions = permission_catalogue(modules);
        SettingsPage {
            id: "permissions".into(),
            title: "Permissions".into(),
            subtitle: "Every OS permission Lintel can ask for, why, and when.".into(),
            sections: vec![
                SettingsSection {
                    title: "Permissions".into(),
                    fields: vec![SettingField::new(
                        "permissions.list",
                        "Permissions",
                        FieldKind::Permissions,
                        json!(permissions),
                    )],
                },
                SettingsSection {
                    title: "Rules".into(),
                    fields: vec![SettingField::new(
                        "permissions.rules",
                        "",
                        FieldKind::Note,
                        json!("A module that is turned off starts no threads, opens no devices and asks for no permission. Turning a module off again releases whatever it held."),
                    )],
                },
            ],
        }
    }
}

fn module_page(module: &ModuleDescriptor) -> SettingsPage {
    let enabled_key = format!("modules.{}.enabled", module.key);
    let status_key = format!("modules.{}.status", module.key);
    let platforms_key = format!("modules.{}.platforms", module.key);

    let status = match (&module.arrives, module.implemented) {
        (Some(arrives), false) => format!(
            "Not built yet — arrives in {arrives}. Turning it on today starts a placeholder that does nothing and asks for no permission."
        ),
        (_, true) if module.running => "Running now.".to_string(),
        (_, true) if module.enabled => "Enabled, but not running on this system.".to_string(),
        _ => "Installed and off. Nothing runs until it is turned on.".to_string(),
    };

    SettingsPage {
        id: module.key.clone(),
        title: module.name.clone(),
        subtitle: module.description.clone(),
        sections: vec![SettingsSection {
            title: "Module".into(),
            fields: vec![
                SettingField::new(
                    enabled_key,
                    "Turn this module on",
                    FieldKind::Bool,
                    json!(module.enabled),
                ),
                SettingField::new(status_key, "Status", FieldKind::Note, json!(status)),
                SettingField::new(
                    platforms_key,
                    "Platforms",
                    FieldKind::Note,
                    json!(module.platforms.join(" · ")),
                ),
            ],
        }],
    }
}

fn permission_catalogue(modules: &[ModuleDescriptor]) -> Vec<PermissionInfo> {
    fn status(modules: &[ModuleDescriptor], module_id: &str) -> String {
        match modules
            .iter()
            .find(|module| module.id.as_str() == module_id)
        {
            Some(module) if module.implemented && module.enabled => "asksWhenUsed".into(),
            _ => "inactive".into(),
        }
    }

    let windows = vec!["windows".to_string()];
    let macos = vec!["macos".to_string()];
    let both = vec!["windows".to_string(), "macos".to_string()];

    vec![
        PermissionInfo {
            id: "notifications".into(),
            title: "Notifications".into(),
            why: "Tell you when a coding agent needs you, a timer ends, or a download finishes."
                .into(),
            module: "agents, timers, downloads".into(),
            platforms: both.clone(),
            requested_when: "The first time a module wants to show a notification.".into(),
            status: status(modules, "agents"),
        },
        PermissionInfo {
            id: "calendar".into(),
            title: "Calendar".into(),
            why: "Read today's and tomorrow's events. ICS/webcal URLs need no permission; the macOS calendar database does.".into(),
            module: "calendar".into(),
            platforms: macos.clone(),
            requested_when: "Only if you choose EventKit instead of an ICS URL.".into(),
            status: status(modules, "calendar"),
        },
        PermissionInfo {
            id: "camera".into(),
            title: "Camera".into(),
            why: "Show the front camera in the panel. Nothing starts until you click the mirror toggle.".into(),
            module: "toggles".into(),
            platforms: both.clone(),
            requested_when: "The first time you click the camera mirror toggle.".into(),
            status: status(modules, "toggles"),
        },
        PermissionInfo {
            id: "microphone".into(),
            title: "Microphone".into(),
            why: "Mute and unmute the default input device.".into(),
            module: "toggles".into(),
            platforms: both.clone(),
            requested_when: "When the mute toggle is used for the first time.".into(),
            status: status(modules, "toggles"),
        },
        PermissionInfo {
            id: "accessibility".into(),
            title: "Accessibility (macOS)".into(),
            why: "Send the system keyboard shortcuts behind Do Not Disturb, dark mode and sleep control.".into(),
            module: "toggles".into(),
            platforms: macos.clone(),
            requested_when: "The first time one of those toggles is used.".into(),
            status: status(modules, "toggles"),
        },
        PermissionInfo {
            id: "automation".into(),
            title: "Automation (macOS)".into(),
            why: "Ask Music or Spotify for the current track when the MediaRemote bridge is unavailable.".into(),
            module: "media".into(),
            platforms: macos.clone(),
            requested_when: "The first time the media module polls a player.".into(),
            status: status(modules, "media"),
        },
        PermissionInfo {
            id: "clipboard-read".into(),
            title: "Clipboard history".into(),
            why: "Keep the last few text and image items so you can paste them again. Concealed items from password managers are never stored.".into(),
            module: "clipboard".into(),
            platforms: both.clone(),
            requested_when: "Only if you turn clipboard history on.".into(),
            status: status(modules, "clipboard"),
        },
        PermissionInfo {
            id: "session-logs".into(),
            title: "Read coding-agent logs".into(),
            why: "Follow the transcript files Claude Code, Codex and OpenCode already write. Lintel never writes to them.".into(),
            module: "agents".into(),
            platforms: both.clone(),
            requested_when: "No OS prompt: these are your own files, read-only.".into(),
            status: status(modules, "agents"),
        },
        PermissionInfo {
            id: "smtc".into(),
            title: "Media sessions (Windows)".into(),
            why: "Read now-playing metadata and send play/pause/next to any player.".into(),
            module: "media".into(),
            platforms: windows,
            requested_when: "No OS prompt: Windows exposes this to desktop apps.".into(),
            status: status(modules, "media"),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_a_nested_key() {
        let mut settings = AppSettings::default();
        settings
            .apply_value("general.hoverDelayMs", json!(600))
            .expect("patch applies");
        assert_eq!(settings.general.hover_delay_ms, 600);

        settings
            .apply_value("modules.clipboard.enabled", json!(true))
            .expect("module patch applies");
        assert!(settings.module_enabled("clipboard", false));
    }

    #[test]
    fn clamps_out_of_range_values() {
        let mut settings = AppSettings::default();
        settings
            .apply_value("liveActivity.rotateSeconds", json!(500))
            .expect("patch applies");
        assert_eq!(settings.live_activity.rotate_seconds, 60);
    }

    #[test]
    fn default_priority_matches_the_spec() {
        let priority = default_priority();
        assert_eq!(priority.first(), Some(&ActivityKind::AgentNeedsYou));
        assert_eq!(priority.last(), Some(&ActivityKind::BatteryLow));
    }

    #[test]
    fn priority_is_completed_and_deduplicated() {
        let mut settings = AppSettings::default();
        settings.live_activity.priority = vec![ActivityKind::BatteryLow, ActivityKind::BatteryLow];
        settings.normalize();
        assert_eq!(
            settings.live_activity.priority.len(),
            ActivityKind::all().len()
        );
        assert_eq!(settings.live_activity.priority[0], ActivityKind::BatteryLow);
    }

    #[test]
    fn rejects_unknown_groups() {
        let mut settings = AppSettings::default();
        assert!(settings.apply_value("nonsense.key", json!(1)).is_err());
    }
}

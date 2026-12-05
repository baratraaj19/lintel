//! Runtime state: window layout on every selected screen, the tick loop that
//! pushes snapshots to the frontend, module lifecycle and the settings payload.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::activity::{self, Activity};
use crate::modules::{ModuleContext, ModuleDescriptor, ModuleManager};
use crate::platform::{self, NotchInfo};
use crate::settings::{
    self, AppSettings, IdleStyle, PlatformSummary, ScreenChoice, SettingsSchema, SharedSettings,
};

pub const SNAPSHOT_EVENT: &str = "lintel:snapshot";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NotchSize {
    #[default]
    Idle,
    Live,
    Expanded,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiState {
    pub size: NotchSize,
    pub paused: bool,
    pub hidden: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            size: NotchSize::Idle,
            paused: false,
            hidden: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TabInfo {
    pub id: &'static str,
    pub label: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub size: NotchSize,
    pub paused: bool,
    pub hidden: bool,
    pub demo: bool,
    pub window_count: usize,
    pub activities: Vec<Activity>,
    pub visible: Vec<Activity>,
    pub modules: Vec<ModuleDescriptor>,
    /// What each running module knows, keyed by module key ("media" and so on).
    pub states: BTreeMap<String, serde_json::Value>,
    pub settings: AppSettings,
    pub platform: PlatformSummary,
    pub notch: NotchInfo,
    pub tabs: Vec<TabInfo>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPayload {
    pub schema: SettingsSchema,
    pub snapshot: Snapshot,
}

/// A screen, reduced to what layout needs. Kept independent of `tauri::Monitor`
/// so it can be stored and cloned freely.
#[derive(Debug, Clone)]
pub struct ScreenGeom {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

pub struct Runtime {
    pub settings: SharedSettings,
    pub modules: Mutex<ModuleManager>,
    pub ui: Mutex<UiState>,
    pub demo: bool,
    pub ticks: AtomicU64,
    /// Whether the bare Escape shortcut is currently claimed (only while the
    /// panel is open; see `crate::app::sync_escape`).
    pub escape_claimed: AtomicBool,
    pub last_emit: Mutex<String>,
    pub warnings: Mutex<Vec<String>>,
    pub settings_path: PathBuf,
    pub notch: Mutex<NotchInfo>,
    pub platform: Mutex<PlatformSummary>,
    pub screens: Mutex<Vec<(String, ScreenGeom)>>,
}

impl Runtime {
    pub fn new(
        settings: SharedSettings,
        demo: bool,
        settings_path: PathBuf,
        warnings: Vec<String>,
        platform: PlatformSummary,
    ) -> Self {
        Self {
            settings,
            modules: Mutex::new(ModuleManager::new()),
            ui: Mutex::new(UiState::default()),
            demo,
            ticks: AtomicU64::new(0),
            escape_claimed: AtomicBool::new(false),
            last_emit: Mutex::new(String::new()),
            warnings: Mutex::new(warnings),
            settings_path,
            notch: Mutex::new(NotchInfo::simulated()),
            platform: Mutex::new(platform),
            screens: Mutex::new(Vec::new()),
        }
    }

    pub fn warn(&self, message: impl Into<String>) {
        let message = message.into();
        log::warn!("{message}");
        let mut warnings = lock(&self.warnings);
        if !warnings.iter().any(|existing| existing == &message) {
            warnings.push(message);
        }
    }

    pub fn warnings(&self) -> Vec<String> {
        lock(&self.warnings).clone()
    }
}

pub fn tabs() -> Vec<TabInfo> {
    vec![
        TabInfo {
            id: "home",
            label: "Home",
        },
        TabInfo {
            id: "media",
            label: "Media",
        },
        TabInfo {
            id: "agents",
            label: "Agents",
        },
        TabInfo {
            id: "tools",
            label: "Tools",
        },
        TabInfo {
            id: "shelf",
            label: "Shelf",
        },
    ]
}

fn screen_from_monitor(monitor: &tauri::Monitor) -> ScreenGeom {
    ScreenGeom {
        x: monitor.position().x,
        y: monitor.position().y,
        width: monitor.size().width,
        height: monitor.size().height,
        scale: monitor.scale_factor(),
    }
}

fn primary_screen(app: &AppHandle) -> Option<ScreenGeom> {
    app.primary_monitor()
        .ok()
        .flatten()
        .as_ref()
        .map(screen_from_monitor)
}

fn target_screens(app: &AppHandle, choice: ScreenChoice) -> Vec<ScreenGeom> {
    let available = app.available_monitors().unwrap_or_default();
    match choice {
        ScreenChoice::All => available.iter().map(screen_from_monitor).collect(),
        ScreenChoice::Primary => primary_screen(app).into_iter().collect(),
        ScreenChoice::Active => {
            let found = app.cursor_position().ok().and_then(|point| {
                available
                    .iter()
                    .find(|monitor| {
                        let position = monitor.position();
                        let size = monitor.size();
                        let x = f64::from(position.x);
                        let y = f64::from(position.y);
                        point.x >= x
                            && point.y >= y
                            && point.x < x + f64::from(size.width)
                            && point.y < y + f64::from(size.height)
                    })
                    .map(screen_from_monitor)
            });
            found.or_else(|| primary_screen(app)).into_iter().collect()
        }
    }
}

/// Logical size of the notch window in each state. The window is a little wider
/// and taller than the pill so the spring animation and the shadow have room.
pub fn logical_size(size: NotchSize, notch: NotchInfo) -> (f64, f64) {
    let notch_width = if notch.hardware {
        notch.width.max(0.0)
    } else {
        0.0
    };
    match size {
        NotchSize::Idle => (168.0f64.max(notch_width + 56.0), 36.0),
        NotchSize::Live => (520.0f64.max(notch_width + 300.0), 52.0),
        // 20px under the panel is left transparent for its drop shadow.
        NotchSize::Expanded => (700.0f64.max(notch_width + 480.0), 660.0),
    }
}

fn should_show(size: NotchSize, style: IdleStyle, hidden: bool) -> bool {
    !hidden && !(size == NotchSize::Idle && style == IdleStyle::Hidden)
}

fn apply_geometry_to(
    window: &WebviewWindow,
    screen: &ScreenGeom,
    size: NotchSize,
    notch: NotchInfo,
) {
    let (logical_width, logical_height) = logical_size(size, notch);
    let scale = if screen.scale > 0.0 {
        screen.scale
    } else {
        1.0
    };
    let width = ((logical_width * scale).round() as i64).clamp(1, i64::from(screen.width)) as u32;
    let height =
        ((logical_height * scale).round() as i64).clamp(1, i64::from(screen.height)) as u32;
    let x = screen.x + ((i64::from(screen.width) - i64::from(width)) / 2).max(0) as i32;
    let _ = window.set_position(PhysicalPosition::new(x, screen.y));
    let _ = window.set_size(PhysicalSize::new(width, height));
}

fn create_notch_window(app: &AppHandle, label: &str) -> Result<WebviewWindow> {
    let window =
        tauri::WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::App("index.html".into()))
            .title("Lintel")
            .inner_size(200.0, 48.0)
            .position(0.0, 0.0)
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
            .focused(false)
            .visible(false)
            .build()?;
    platform::configure(&window)?;
    Ok(window)
}

/// Create, position and hide/show one notch window per selected screen.
/// Safe to call after a settings change: extra windows are destroyed.
pub fn sync_windows(app: &AppHandle) -> Result<()> {
    let runtime = app.state::<Runtime>();
    let settings = settings::read(&runtime.settings).clone();
    let ui = lock(&runtime.ui).clone();
    let mut screens = target_screens(app, settings.general.screen);
    if screens.is_empty() {
        if let Some(primary) = primary_screen(app) {
            screens.push(primary);
        }
    }

    let mut used: Vec<(String, ScreenGeom)> = Vec::new();
    let mut notch = *lock(&runtime.notch);

    for (index, screen) in screens.into_iter().enumerate() {
        let label = if index == 0 {
            "notch".to_string()
        } else {
            format!("notch-{index}")
        };
        let window = match app.get_webview_window(&label) {
            Some(window) => window,
            None => create_notch_window(app, &label)?,
        };
        if index == 0 {
            notch = platform::notch_info(&window);
            *lock(&runtime.notch) = notch;
        }
        apply_geometry_to(&window, &screen, ui.size, notch);
        if should_show(ui.size, settings.general.idle_style, ui.hidden) {
            let _ = window.show();
        } else {
            let _ = window.hide();
        }
        used.push((label, screen));
    }

    for label in app.webview_windows().keys() {
        if label.starts_with("notch") && !used.iter().any(|(kept, _)| kept == label) {
            if let Some(window) = app.get_webview_window(label) {
                let _ = window.destroy();
            }
        }
    }

    *lock(&runtime.screens) = used;
    lock(&runtime.platform).has_hardware_notch = notch.hardware;
    Ok(())
}

/// Re-apply the size and position of every notch window for the current state.
pub fn apply_geometry(app: &AppHandle) {
    let runtime = app.state::<Runtime>();
    let ui = lock(&runtime.ui).clone();
    let settings = settings::read(&runtime.settings).clone();
    let notch = *lock(&runtime.notch);
    let screens = lock(&runtime.screens).clone();
    let visible = should_show(ui.size, settings.general.idle_style, ui.hidden);

    for (label, screen) in screens {
        if let Some(window) = app.get_webview_window(&label) {
            apply_geometry_to(&window, &screen, ui.size, notch);
            if visible {
                let _ = window.show();
            } else {
                let _ = window.hide();
            }
        }
    }
}

fn collect_activities(app: &AppHandle) -> (Vec<Activity>, Vec<Activity>) {
    let runtime = app.state::<Runtime>();
    let mut activities = if runtime.demo {
        activity::demo(runtime.ticks.load(Ordering::Relaxed))
    } else {
        lock(&runtime.modules).activities()
    };
    let settings = settings::read(&runtime.settings);
    activity::sort_by_priority(&mut activities, &settings.live_activity.priority);
    let rotate_seconds = u64::from(settings.live_activity.rotate_seconds.max(2));
    let rotation = runtime.ticks.load(Ordering::Relaxed) / (rotate_seconds * 10);
    let visible = activity::visible(&activities, settings.live_activity.show_two, rotation);
    (activities, visible)
}

pub fn snapshot(app: &AppHandle) -> Snapshot {
    let runtime = app.state::<Runtime>();
    let settings = settings::read(&runtime.settings).clone();
    let ui = lock(&runtime.ui).clone();
    let (modules, states) = {
        let manager = lock(&runtime.modules);
        (manager.descriptors(&settings), manager.states())
    };
    let window_count = lock(&runtime.screens).len();
    let (activities, visible) = collect_activities(app);
    let platform = lock(&runtime.platform).clone();
    let notch = *lock(&runtime.notch);

    Snapshot {
        size: ui.size,
        paused: ui.paused,
        hidden: ui.hidden,
        demo: runtime.demo,
        window_count,
        activities,
        visible,
        modules,
        states,
        settings,
        platform,
        notch,
        tabs: tabs(),
    }
}

fn emit_snapshot(app: &AppHandle, snapshot: Snapshot) {
    let payload = match serde_json::to_string(&snapshot) {
        Ok(payload) => payload,
        Err(err) => {
            log::error!("could not serialize the snapshot: {err}");
            return;
        }
    };
    let runtime = app.state::<Runtime>();
    {
        let mut last = lock(&runtime.last_emit);
        if *last == payload {
            return;
        }
        *last = payload;
    }
    if let Err(err) = app.emit(SNAPSHOT_EVENT, snapshot) {
        log::error!("could not emit the snapshot: {err}");
    }
}

pub fn emit(app: &AppHandle) {
    let snapshot = snapshot(app);
    emit_snapshot(app, snapshot);
}

/// Idle and live follow what is happening; only the expanded state is the
/// user's to decide. Called from the tick loop.
fn reconcile_size(app: &AppHandle) {
    let runtime = app.state::<Runtime>();
    let ui = lock(&runtime.ui).clone();
    if ui.size == NotchSize::Expanded {
        return;
    }
    let (activities, _) = collect_activities(app);
    let desired = if activities.is_empty() {
        NotchSize::Idle
    } else {
        NotchSize::Live
    };
    if desired != ui.size {
        lock(&runtime.ui).size = desired;
        apply_geometry(app);
    }
}

pub fn spawn_ticker(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("lintel-ticker".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(100));
            {
                let runtime = app.state::<Runtime>();
                runtime.ticks.fetch_add(1, Ordering::Relaxed);
            }
            reconcile_size(&app);
            emit(&app);
        });
    if let Err(err) = spawned {
        log::error!("could not start the tick loop: {err}");
    }
}

pub fn is_expanded(app: &AppHandle) -> bool {
    let runtime = app.state::<Runtime>();
    let size = lock(&runtime.ui).size;
    size == NotchSize::Expanded
}

pub fn expand(app: &AppHandle) -> Result<()> {
    let runtime = app.state::<Runtime>();
    lock(&runtime.ui).size = NotchSize::Expanded;
    apply_geometry(app);
    crate::app::sync_escape(app);
    emit(app);
    Ok(())
}

pub fn collapse(app: &AppHandle) -> Result<()> {
    let runtime = app.state::<Runtime>();
    let (activities, _) = collect_activities(app);
    lock(&runtime.ui).size = if activities.is_empty() {
        NotchSize::Idle
    } else {
        NotchSize::Live
    };
    apply_geometry(app);
    crate::app::sync_escape(app);
    emit(app);
    Ok(())
}

pub fn toggle_expanded(app: &AppHandle) -> Result<()> {
    let runtime = app.state::<Runtime>();
    if lock(&runtime.ui).size == NotchSize::Expanded {
        collapse(app)
    } else {
        expand(app)
    }
}

pub fn set_paused(app: &AppHandle, paused: bool) -> Result<()> {
    let runtime = app.state::<Runtime>();
    {
        let mut ui = lock(&runtime.ui);
        if ui.paused == paused {
            return Ok(());
        }
        ui.paused = paused;
    }
    if paused {
        lock(&runtime.modules).stop_all();
    } else {
        start_modules(app);
    }
    reconcile_size(app);
    emit(app);
    Ok(())
}

pub fn set_visible(app: &AppHandle, visible: bool) -> Result<()> {
    let runtime = app.state::<Runtime>();
    lock(&runtime.ui).hidden = !visible;
    if !visible {
        // Hiding the notch closes the panel with it, so nothing keeps the
        // Escape shortcut claimed while the panel cannot be seen.
        let (activities, _) = collect_activities(app);
        lock(&runtime.ui).size = if activities.is_empty() {
            NotchSize::Idle
        } else {
            NotchSize::Live
        };
    }
    apply_geometry(app);
    crate::app::sync_escape(app);
    emit(app);
    Ok(())
}

pub fn toggle_visible(app: &AppHandle) -> Result<()> {
    let runtime = app.state::<Runtime>();
    let shown = !lock(&runtime.ui).hidden;
    set_visible(app, !shown)
}

/// Start every module the settings ask for (and that this OS supports).
pub fn start_modules(app: &AppHandle) {
    let runtime = app.state::<Runtime>();
    if lock(&runtime.ui).paused {
        return;
    }
    let settings = settings::read(&runtime.settings).clone();
    let context = ModuleContext {
        app: app.clone(),
        settings: runtime.settings.clone(),
    };
    let warnings = lock(&runtime.modules).sync(&context, &settings);
    for warning in warnings {
        runtime.warn(warning);
    }
}

pub fn settings_payload(app: &AppHandle) -> SettingsPayload {
    let snapshot = snapshot(app);
    let runtime = app.state::<Runtime>();
    let schema = settings::read(&runtime.settings).schema(
        &snapshot.modules,
        snapshot.platform.clone(),
        runtime.warnings(),
    );
    SettingsPayload { schema, snapshot }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_grow_with_the_state() {
        let notch = NotchInfo::simulated();
        let idle = logical_size(NotchSize::Idle, notch);
        let live = logical_size(NotchSize::Live, notch);
        let expanded = logical_size(NotchSize::Expanded, notch);
        assert!(idle.0 < live.0 && live.0 < expanded.0);
        assert!(idle.1 < live.1 && live.1 < expanded.1);
    }

    #[test]
    fn a_hardware_notch_widens_the_pill() {
        let notch = NotchInfo {
            hardware: true,
            width: 210.0,
            height: 32.0,
        };
        let idle = logical_size(NotchSize::Idle, notch);
        assert!(idle.0 >= 266.0);
    }

    #[test]
    fn hidden_idle_style_hides_the_pill_but_not_the_panel() {
        assert!(!should_show(NotchSize::Idle, IdleStyle::Hidden, false));
        assert!(should_show(NotchSize::Live, IdleStyle::Hidden, false));
        assert!(should_show(NotchSize::Expanded, IdleStyle::Hidden, false));
        assert!(!should_show(NotchSize::Expanded, IdleStyle::Pill, true));
    }
}

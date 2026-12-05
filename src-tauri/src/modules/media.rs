//! Media: now playing from any app, with transport controls.
//!
//! Windows reads `GlobalSystemMediaTransportControlsSessionManager`, the same
//! system media session the volume flyout and the hardware media keys use, so
//! every app that shows up there shows up here: Spotify, browsers, VLC, the
//! Groove style players and so on.
//!
//! macOS has no public now-playing API for a third-party app (MediaRemote is
//! private and entitlement-gated), so this drives Music and Spotify over
//! AppleScript. The first time Lintel asks one of them for the current track
//! macOS shows its Automation prompt; until it is allowed that player is simply
//! reported as unavailable.
//!
//! Both backends run on one background thread while the module is on: it owns
//! the session (which is thread-affine on Windows), samples about once a second
//! and applies transport commands the UI sends. Nothing here polls while the
//! module is off.
//!
//! A Windows sample is a handful of WinRT calls. A macOS sample is a read of the
//! small file a long-lived AppleScript keeps rewriting: `osascript` is started
//! once per module run and stays up, because creating a process a second (plus a
//! `pgrep` to find the player, before this) is a lot of work for a progress bar.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::activity::{Accent, Activity, ActivityKind, Segment};
use crate::modules::{Module, ModuleContext, ModuleId};

/// How long the loop sleeps between passes over the command channel.
const TICK: Duration = Duration::from_millis(125);
/// One sample per this many passes, so the track does not go stale by a second.
const TICKS_PER_SAMPLE: u32 = 8;

/// What the panel and the pill get to show. Serialised straight to the webview.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    /// A session exists and reports a track.
    pub available: bool,
    /// The player's own name, as the OS knows it.
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub can_toggle: bool,
    pub can_next: bool,
    pub can_previous: bool,
}

impl NowPlaying {
    /// 0.0..=1.0 for the progress bar, when the track has a length.
    pub fn progress(&self) -> Option<f32> {
        if self.duration_ms <= 0 {
            return None;
        }
        let ratio = self.position_ms as f32 / self.duration_ms as f32;
        Some(ratio.clamp(0.0, 1.0))
    }
}

/// `m:ss`, or `h:mm:ss` for anything over an hour.
pub fn clock(milliseconds: i64) -> String {
    let total = (milliseconds.max(0) / 1000) as u64;
    let (hours, minutes, seconds) = (total / 3600, (total / 60) % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The only three things the UI can ask the player to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Toggle,
    Next,
    Previous,
}

impl Command {
    fn parse(action: &str) -> Option<Self> {
        match action {
            "toggle" | "play_pause" => Some(Self::Toggle),
            "next" => Some(Self::Next),
            "previous" => Some(Self::Previous),
            _ => None,
        }
    }
}

/// One platform's player, owned by the polling thread.
trait Backend {
    fn sample(&mut self) -> NowPlaying;
    fn control(&mut self, command: Command) -> Result<()>;
}

#[cfg(target_os = "windows")]
use windows_backend::WindowsBackend as Platform;

#[cfg(target_os = "macos")]
use macos_backend::MacBackend as Platform;

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
use other_backend::UnsupportedBackend as Platform;

pub struct MediaModule {
    state: Arc<Mutex<NowPlaying>>,
    commands: Mutex<Option<Sender<Command>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    running: Arc<AtomicBool>,
}

impl MediaModule {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(NowPlaying::default())),
            commands: Mutex::new(None),
            worker: Mutex::new(None),
            running: Arc::new(AtomicBool::new(false)),
        }
    }

    fn sample(&self) -> NowPlaying {
        self.state
            .lock()
            .map(|state| state.clone())
            .unwrap_or_default()
    }

    fn send(&self, command: Command) -> Result<()> {
        let guard = self
            .commands
            .lock()
            .map_err(|err| anyhow::anyhow!("the media worker is gone: {err}"))?;
        match guard.as_ref() {
            Some(sender) => sender
                .send(command)
                .map_err(|_| anyhow::anyhow!("the media worker stopped")),
            None => Err(anyhow::anyhow!("the media module is not running")),
        }
    }
}

impl Default for MediaModule {
    fn default() -> Self {
        Self::new()
    }
}

/// The polling thread: sample now and then, apply transport commands at once.
fn run(commands: Receiver<Command>, state: Arc<Mutex<NowPlaying>>, running: Arc<AtomicBool>) {
    let mut backend = Platform::new();
    let mut tick: u32 = 0;

    while running.load(Ordering::Relaxed) {
        loop {
            match commands.try_recv() {
                Ok(command) => {
                    if let Err(err) = backend.control(command) {
                        log::debug!("media transport command failed: {err}");
                    }
                    // Show the result straight away instead of a second later.
                    tick = 0;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }

        if tick == 0 {
            let latest = backend.sample();
            if let Ok(mut guard) = state.lock() {
                if *guard != latest {
                    *guard = latest;
                }
            }
        }
        tick = (tick + 1) % TICKS_PER_SAMPLE;
        std::thread::sleep(TICK);
    }
}

impl Module for MediaModule {
    fn id(&self) -> ModuleId {
        ModuleId::Media
    }

    fn name(&self) -> &'static str {
        "Media"
    }

    fn description(&self) -> &'static str {
        "Now playing from any app: title, artist, position, transport controls and a level meter on the pill."
    }

    fn implemented(&self) -> bool {
        true
    }

    fn default_enabled(&self) -> bool {
        true
    }

    fn start(&mut self, _ctx: &ModuleContext) -> Result<()> {
        if let Ok(worker) = self.worker.lock() {
            if worker.is_some() {
                return Ok(());
            }
        }
        let (sender, receiver) = mpsc::channel();
        self.running.store(true, Ordering::Relaxed);
        let running = Arc::clone(&self.running);
        let state = Arc::clone(&self.state);
        let handle = std::thread::Builder::new()
            .name("lintel-media".into())
            .spawn(move || run(receiver, state, running))?;
        if let Ok(mut worker) = self.worker.lock() {
            *worker = Some(handle);
        }
        if let Ok(mut commands) = self.commands.lock() {
            *commands = Some(sender);
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Ok(mut commands) = self.commands.lock() {
            commands.take();
        }
        if let Ok(mut worker) = self.worker.lock() {
            if let Some(handle) = worker.take() {
                let _ = handle.join();
            }
        }
        if let Ok(mut state) = self.state.lock() {
            *state = NowPlaying::default();
        }
    }

    fn state(&self) -> Value {
        serde_json::to_value(self.sample()).unwrap_or(Value::Null)
    }

    fn handle_action(&mut self, action: &str, _payload: &Value) -> Result<()> {
        let command = Command::parse(action)
            .ok_or_else(|| anyhow::anyhow!("unknown media action '{action}'"))?;
        self.send(command)
    }

    fn live_activity(&self) -> Option<Activity> {
        let now = self.sample();
        if !now.available || !now.playing || now.title.is_empty() {
            return None;
        }
        let elapsed = clock(now.position_ms);
        let remaining = clock(now.duration_ms.saturating_sub(now.position_ms));
        let meta = if now.artist.is_empty() {
            now.source.clone()
        } else if now.source.is_empty() {
            now.artist.clone()
        } else {
            format!("{} · {}", now.artist, now.source)
        };
        let mut right = Segment::new("clock", elapsed)
            .meta(format!("-{remaining}"))
            .accent(Accent::Blue);
        if let Some(progress) = now.progress() {
            right = right.progress(progress);
        }
        Some(Activity::new(
            "media",
            ActivityKind::MediaPlaying,
            Segment::new("music", now.title.clone())
                .meta(meta)
                .accent(Accent::Blue),
            right,
        ))
    }
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
mod windows_backend {
    use std::future::Future;
    use std::task::{Context, Poll};

    use anyhow::{anyhow, Result};
    use windows::core::Result as WinResult;
    use windows::Foundation::TimeSpan;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as SessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
    };

    use super::{Backend, Command, NowPlaying};

    const COINIT_MULTITHREADED: u32 = 0x0;
    /// Already initialised on this thread with another apartment model. Not an
    /// error: the media session works either way.
    const RPC_E_CHANGED_MODE: i32 = -2147417850;
    /// WinRT returns times in 100 ns ticks.
    const TICKS_TO_MS: i64 = 10_000;

    // `RoInitialize` lives in combase.lib, which is not in every Windows SDK
    // install the runners ship; `CoInitializeEx` is the same apartment
    // initialisation and ole32.lib is always there.
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut core::ffi::c_void, coinit: u32) -> i32;
    }

    static WINRT_READY: std::sync::Once = std::sync::Once::new();

    fn ensure_winrt() {
        WINRT_READY.call_once(|| unsafe {
            let result = CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED);
            if result < 0 && result != RPC_E_CHANGED_MODE {
                log::warn!("COM could not be initialised for the media session: 0x{result:08x}");
            }
        });
    }

    /// A waker that never wakes anyone: these WinRT calls are polled from a
    /// sleeping loop, so "not ready yet" only has to mean "try again shortly".
    fn noop_waker() -> std::task::Waker {
        fn noop(_: *const ()) {}
        fn clone(_: *const ()) -> std::task::RawWaker {
            std::task::RawWaker::new(std::ptr::null(), &VTABLE)
        }
        static VTABLE: std::task::RawWakerVTable =
            std::task::RawWakerVTable::new(clone, noop, noop, noop);
        unsafe { std::task::Waker::from_raw(std::task::RawWaker::new(std::ptr::null(), &VTABLE)) }
    }

    /// Run a WinRT async operation to completion without an async runtime.
    /// Gives up after three seconds so a wedged provider cannot stall the poll.
    fn resolve<T, F>(operation: F) -> Option<T>
    where
        F: std::future::IntoFuture<Output = WinResult<T>>,
    {
        let waker = noop_waker();
        let mut context = Context::from_waker(&waker);
        let mut future = std::pin::pin!(operation.into_future());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(value) => return value.ok(),
                Poll::Pending => {
                    if std::time::Instant::now() >= deadline {
                        return None;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
            }
        }
    }

    /// `resolve` plus the error the caller wants to see.
    fn await_it<T, F>(operation: WinResult<F>) -> Result<T>
    where
        F: std::future::IntoFuture<Output = WinResult<T>>,
    {
        let operation = operation.map_err(|err| anyhow!("{err}"))?;
        resolve(operation).ok_or_else(|| anyhow!("the media session did not answer"))
    }

    fn text(value: WinResult<windows::core::HSTRING>) -> String {
        value.map(|text| text.to_string_lossy()).unwrap_or_default()
    }

    /// `SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify` is a lot to put in a
    /// subtitle, so keep the last part of the package id.
    fn source_label(app_id: &str) -> String {
        let tail = app_id.rsplit('!').next().unwrap_or(app_id);
        let tail = tail.trim();
        if tail.is_empty() {
            "Playing".to_string()
        } else {
            tail.to_string()
        }
    }

    pub(super) struct WindowsBackend {
        manager: Option<SessionManager>,
    }

    impl WindowsBackend {
        pub(super) fn new() -> Self {
            Self { manager: None }
        }

        fn manager(&mut self) -> Option<SessionManager> {
            if self.manager.is_none() {
                ensure_winrt();
                self.manager = resolve(SessionManager::RequestAsync().ok()?);
            }
            self.manager.clone()
        }

        fn session(&mut self) -> Option<Session> {
            self.manager()?.GetCurrentSession().ok()
        }
    }

    impl Backend for WindowsBackend {
        fn sample(&mut self) -> NowPlaying {
            let Some(session) = self.session() else {
                return NowPlaying::default();
            };
            let properties = match session.TryGetMediaPropertiesAsync() {
                Ok(operation) => match resolve(operation) {
                    Some(properties) => properties,
                    None => return NowPlaying::default(),
                },
                Err(err) => {
                    log::debug!("the media session has no properties: {err}");
                    return NowPlaying::default();
                }
            };

            let mut now = NowPlaying {
                available: true,
                source: source_label(&text(session.SourceAppUserModelId())),
                title: text(properties.Title()),
                artist: text(properties.Artist()),
                album: text(properties.AlbumTitle()),
                ..NowPlaying::default()
            };

            if let Ok(info) = session.GetPlaybackInfo() {
                now.playing = info
                    .PlaybackStatus()
                    .map(|status| status == PlaybackStatus::Playing)
                    .unwrap_or(false);
                if let Ok(controls) = info.Controls() {
                    now.can_toggle = controls.IsPlayPauseToggleEnabled().unwrap_or(false)
                        || controls.IsPlayEnabled().unwrap_or(false)
                        || controls.IsPauseEnabled().unwrap_or(false);
                    now.can_next = controls.IsNextEnabled().unwrap_or(false);
                    now.can_previous = controls.IsPreviousEnabled().unwrap_or(false);
                }
            }

            if let Ok(timeline) = session.GetTimelineProperties() {
                let ticks =
                    |value: WinResult<TimeSpan>| value.map(|span| span.Duration).unwrap_or(0);
                let start = ticks(timeline.StartTime());
                let end = ticks(timeline.EndTime());
                let position = ticks(timeline.Position());
                now.duration_ms = ((end - start) / TICKS_TO_MS).max(0);
                now.position_ms =
                    ((position - start) / TICKS_TO_MS).clamp(0, now.duration_ms.max(0));
            }

            if now.title.is_empty() {
                // A session can exist before it knows what it is playing.
                now.available = false;
            }
            now
        }

        fn control(&mut self, command: Command) -> Result<()> {
            let session = self
                .session()
                .ok_or_else(|| anyhow!("no app is playing media"))?;
            match command {
                Command::Toggle => await_it(session.TryTogglePlayPauseAsync()).map(|_| ()),
                Command::Next => await_it(session.TrySkipNextAsync()).map(|_| ()),
                Command::Previous => await_it(session.TrySkipPreviousAsync()).map(|_| ()),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// macOS
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod macos_backend {
    use std::fs;
    use std::path::PathBuf;
    use std::process::{Child, Command as Process, Stdio};
    use std::time::{Duration, Instant};

    use anyhow::{anyhow, Result};

    use super::{Backend, Command, NowPlaying};

    /// The two players that answer AppleScript. Everything else on a Mac is
    /// behind the private MediaRemote framework.
    const SPOTIFY: &str = "Spotify";
    const MUSIC: &str = "Music";

    /// One long-lived AppleScript. Every second it asks whichever player is
    /// running for its track, writes one record to a file and sleeps again; the
    /// Rust side only reads that file, so a sample costs no process at all.
    /// AppleScript cannot print mid-script, which is why the handover is a file
    /// rather than stdout.
    ///
    /// A record is `source \t state \t title \t artist \t album \t duration \t
    /// position`, or `none` when neither player has a track.
    const SCRIPT: &str = r#"
set outPath to "{path}"
repeat
  set rec to "none"
  try
    if application "Spotify" is running then
      tell application "Spotify"
        set stateText to (player state as text)
        if stateText is not "stopped" then
          set rec to "Spotify" & tab & stateText & tab & (name of current track) & tab & (artist of current track) & tab & (album of current track) & tab & (duration of current track) & tab & (player position)
        end if
      end tell
    end if
  end try
  if rec is "none" then
    try
      if application "Music" is running then
        tell application "Music"
          set stateText to (player state as text)
          if stateText is not "stopped" then
            set rec to "Music" & tab & stateText & tab & (name of current track) & tab & (artist of current track) & tab & (album of current track) & tab & (duration of current track) & tab & (player position)
          end if
        end tell
      end if
    end try
  end if
  try
    set handle to open for access (POSIX file outPath) with write permission
    set eof handle to 0
    write rec to handle
    close access handle
  end try
  delay 1
end repeat
"#;

    /// A number from the record, in milliseconds.
    fn millis(value: &str, unit_ms: f64) -> i64 {
        (value.trim().parse::<f64>().unwrap_or(0.0) * unit_ms).round() as i64
    }

    /// One watcher record as a state. `None` means the file was caught
    /// mid-write, in which case the caller keeps the previous sample.
    fn parse(record: &str) -> Option<NowPlaying> {
        let record = record.trim();
        if record.is_empty() {
            return None;
        }
        if record == "none" {
            return Some(NowPlaying::default());
        }
        let fields: Vec<&str> = record.split('\t').collect();
        if fields.len() < 7 {
            return None;
        }
        let source = fields[0].trim();
        // Spotify reports the track length in milliseconds and the position in
        // seconds; Music reports both in seconds.
        let duration_unit = if source == SPOTIFY { 1.0 } else { 1000.0 };
        let duration = millis(fields[5], duration_unit).max(0);
        let position = millis(fields[6], 1000.0).clamp(0, duration);
        let title = fields[2].trim().to_string();
        Some(NowPlaying {
            available: !title.is_empty(),
            source: source.to_string(),
            title,
            artist: fields[3].trim().to_string(),
            album: fields[4].trim().to_string(),
            playing: fields[1].trim().eq_ignore_ascii_case("playing"),
            position_ms: position,
            duration_ms: duration,
            can_toggle: true,
            can_next: true,
            can_previous: true,
        })
    }

    /// The one `osascript` process, restarted only if it dies.
    struct Watcher {
        child: Option<Child>,
        path: PathBuf,
        spawned: Option<Instant>,
    }

    impl Watcher {
        fn new() -> Self {
            // Per process, so two runs cannot read each other's records.
            let path =
                std::env::temp_dir().join(format!("lintel-now-playing-{}.tsv", std::process::id()));
            Self {
                child: None,
                path,
                spawned: None,
            }
        }

        /// Whether the watcher is still running, forgetting it if it is not.
        fn alive(&mut self) -> bool {
            if let Some(child) = self.child.as_mut() {
                match child.try_wait() {
                    Ok(None) => return true,
                    Ok(Some(status)) => log::warn!("the now-playing watcher exited: {status}"),
                    Err(err) => log::warn!("the now-playing watcher cannot be checked: {err}"),
                }
                self.child = None;
            }
            false
        }

        fn ensure(&mut self) {
            if self.alive() {
                return;
            }
            // A script that dies straight away would otherwise be respawned on
            // every sample, which is the cost this design exists to avoid.
            if let Some(spawned) = self.spawned {
                if spawned.elapsed() < Duration::from_secs(10) {
                    return;
                }
            }
            self.spawned = Some(Instant::now());
            let script = SCRIPT.replace("{path}", &self.path.to_string_lossy());
            match Process::new("osascript")
                .args(["-e", &script])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(child) => self.child = Some(child),
                Err(err) => log::warn!("osascript could not be started: {err}"),
            }
        }
    }

    pub(super) struct MacBackend {
        watcher: Watcher,
        last: NowPlaying,
        warned: bool,
    }

    impl MacBackend {
        pub(super) fn new() -> Self {
            Self {
                watcher: Watcher::new(),
                last: NowPlaying::default(),
                warned: false,
            }
        }
    }

    impl Backend for MacBackend {
        fn sample(&mut self) -> NowPlaying {
            self.watcher.ensure();
            if self.watcher.child.is_none() {
                self.last = NowPlaying::default();
                return self.last.clone();
            }
            match fs::read_to_string(&self.watcher.path) {
                Ok(record) => {
                    // A partial record leaves the previous sample in place.
                    if let Some(now) = parse(&record) {
                        self.last = now;
                    }
                }
                Err(err) => {
                    if !self.warned {
                        self.warned = true;
                        log::debug!("the now-playing watcher has not written yet: {err}");
                    }
                }
            }
            self.last.clone()
        }

        fn control(&mut self, command: Command) -> Result<()> {
            // One `osascript` per click, not per sample, is fine.
            let player = match self.last.source.as_str() {
                SPOTIFY => SPOTIFY,
                MUSIC => MUSIC,
                _ => return Err(anyhow!("no app is playing media")),
            };
            let verb = match command {
                Command::Toggle => "playpause",
                Command::Next => "next track",
                Command::Previous => "previous track",
            };
            let script = format!("tell application \"{player}\" to {verb}");
            let output = Process::new("osascript")
                .args(["-e", &script])
                .output()
                .map_err(|err| anyhow!("osascript could not run: {err}"))?;
            if output.status.success() {
                Ok(())
            } else {
                Err(anyhow!(
                    "AppleScript could not reach {player}: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ))
            }
        }
    }

    /// Stopping the module drops the backend, which is where the watcher dies.
    impl Drop for MacBackend {
        fn drop(&mut self) {
            if let Some(mut child) = self.watcher.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            let _ = fs::remove_file(&self.watcher.path);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_spotify_record_keeps_each_unit() {
            let record =
                "Spotify\tplaying\tAlright\tKendrick Lamar\tTo Pimp a Butterfly\t219000\t61.5";
            let now = parse(record).expect("a full record parses");
            assert_eq!(now.source, "Spotify");
            assert_eq!(now.title, "Alright");
            assert_eq!(now.artist, "Kendrick Lamar");
            assert!(now.playing);
            assert_eq!(now.duration_ms, 219_000);
            assert_eq!(now.position_ms, 61_500);
        }

        #[test]
        fn a_music_record_is_in_seconds() {
            let record = "Music\tpaused\tMint\tKaty Perry\tSingle\t219\t12.25";
            let now = parse(record).expect("a full record parses");
            assert_eq!(now.duration_ms, 219_000);
            assert_eq!(now.position_ms, 12_250);
            assert!(!now.playing);
        }

        #[test]
        fn silence_and_partial_records() {
            assert!(!parse("none").expect("none is a state").available);
            assert!(parse("").is_none());
            assert!(parse("Music\tplaying\tOnly three fields").is_none());
        }
    }
}

// ---------------------------------------------------------------------------
// Anything else
// ---------------------------------------------------------------------------

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod other_backend {
    use anyhow::{anyhow, Result};

    use super::{Backend, Command, NowPlaying};

    pub(super) struct UnsupportedBackend;

    impl UnsupportedBackend {
        pub(super) fn new() -> Self {
            Self
        }
    }

    impl Backend for UnsupportedBackend {
        fn sample(&mut self) -> NowPlaying {
            NowPlaying::default()
        }

        fn control(&mut self, _command: Command) -> Result<()> {
            Err(anyhow!("this platform has no media session"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clocks_read_like_a_player() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(67_000), "1:07");
        assert_eq!(clock(3_723_000), "1:02:03");
        assert_eq!(clock(-5), "0:00");
    }

    #[test]
    fn progress_is_a_fraction_of_the_track() {
        let now = NowPlaying {
            position_ms: 30_000,
            duration_ms: 120_000,
            ..NowPlaying::default()
        };
        assert_eq!(now.progress(), Some(0.25));
        let unknown = NowPlaying::default();
        assert_eq!(unknown.progress(), None);
    }

    #[test]
    fn actions_map_to_the_three_commands() {
        assert_eq!(Command::parse("toggle"), Some(Command::Toggle));
        assert_eq!(Command::parse("play_pause"), Some(Command::Toggle));
        assert_eq!(Command::parse("next"), Some(Command::Next));
        assert_eq!(Command::parse("previous"), Some(Command::Previous));
        assert_eq!(Command::parse("seek"), None);
    }

    #[test]
    fn the_module_starts_off() {
        let module = MediaModule::new();
        assert!(!module.sample().available);
    }
}

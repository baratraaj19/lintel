// A stand-in for Tauri's IPC, so the real notch frontend (src/notch.ts) can run
// in a plain browser tab. It answers the commands the notch calls, keeps a mock
// snapshot in the same shape the Rust side serialises, and pushes updates over
// the same `lintel:snapshot` event.
//
// Nothing here ships in the app: `preview.html` is generated from this folder.

import type { Activity, MediaState, ModuleDescriptor, NotchSize, Snapshot } from "../src/types";

const TRACK = {
  source: "Spotify",
  title: "Alright",
  artist: "Kendrick Lamar",
  album: "To Pimp a Butterfly",
  durationMs: 219_000,
};

const TABS = [
  { id: "home", label: "Home" },
  { id: "media", label: "Media" },
  { id: "agents", label: "Agents" },
  { id: "tools", label: "Tools" },
  { id: "shelf", label: "Shelf" },
];

function module(
  id: string,
  name: string,
  description: string,
  tab: string,
  implemented: boolean,
  arrives: string | null,
  enabled = true,
): ModuleDescriptor {
  return {
    id,
    key: id,
    name,
    description,
    implemented,
    enabled,
    running: implemented && enabled,
    defaultEnabled: enabled,
    arrives,
    platforms: ["windows", "macos"],
    tab,
  };
}

const MODULES: ModuleDescriptor[] = [
  module(
    "media",
    "Media",
    "Now playing from any app: title, artist, position, transport controls and a level meter on the pill.",
    "media",
    true,
    null,
  ),
  module(
    "agents",
    "Coding agents",
    "Claude Code, Codex and OpenCode sessions with state, current action, elapsed time and tokens used.",
    "agents",
    false,
    "Step 3",
  ),
  module(
    "timers",
    "Timers",
    "Countdown timers, a stopwatch and a Pomodoro cycle, with a live countdown on the pill.",
    "tools",
    false,
    "Step 4",
  ),
  module(
    "downloads",
    "Downloads",
    "Files arriving in your Downloads folder, with size and progress, plus recently finished files.",
    "tools",
    false,
    "Step 5",
  ),
  module(
    "shelf",
    "Shelf",
    "Drop files, text or links on the notch and drag them back out into any app.",
    "shelf",
    false,
    "Step 5",
  ),
  module(
    "calendar",
    "Calendar",
    "Today and tomorrow from any ICS feed, plus EventKit on macOS, with a heads-up before a meeting.",
    "tools",
    false,
    "Step 6",
  ),
  module(
    "clipboard",
    "Clipboard history",
    "The last few text and image items, searchable and pinnable. Password-manager copies are never stored.",
    "tools",
    false,
    "Step 7",
    false,
  ),
  module(
    "scratchpad",
    "Scratchpad",
    "Quick notes in tabs, saved as you type, with a Markdown preview.",
    "tools",
    false,
    "Step 7",
  ),
  module(
    "toggles",
    "Quick toggles",
    "Dark mode, microphone mute, Do Not Disturb, lock, keep awake and a camera mirror.",
    "tools",
    false,
    "Step 7",
  ),
  module(
    "system",
    "System",
    "Battery level and charging state, plus CPU, memory and network up/down with sparklines.",
    "tools",
    false,
    "Step 4",
  ),
];

const TIMER = { label: "Focus", meta: "Pomodoro 2 of 4", positionMs: 1_122_000, durationMs: 1_500_000 };

const state = {
  size: "expanded" as NotchSize,
  paused: false,
  playing: true,
  positionMs: 63_000,
  pulse: false,
};

/** The same `m:ss` the panel uses. */
function clock(milliseconds: number): string {
  const total = Math.max(0, Math.floor(milliseconds / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  const ss = String(seconds).padStart(2, "0");
  return hours > 0 ? `${hours}:${String(minutes).padStart(2, "0")}:${ss}` : `${minutes}:${ss}`;
}

function mediaState(): MediaState {
  return {
    available: true,
    source: TRACK.source,
    title: TRACK.title,
    artist: TRACK.artist,
    album: TRACK.album,
    playing: state.playing,
    positionMs: state.positionMs,
    durationMs: TRACK.durationMs,
    canToggle: true,
    canNext: true,
    canPrevious: true,
  };
}

/** What the Rust module puts on the pill: only while something is playing. */
function activities(): Activity[] {
  if (state.paused || !state.playing) return [];
  return [
    {
      id: "media",
      kind: "mediaPlaying",
      left: {
        icon: "music",
        text: TRACK.title,
        meta: `${TRACK.artist} · ${TRACK.source}`,
        progress: null,
        bars: null,
        accent: "blue",
      },
      right: {
        icon: "clock",
        text: clock(state.positionMs),
        meta: `-${clock(TRACK.durationMs - state.positionMs)}`,
        progress: state.positionMs / TRACK.durationMs,
        bars: null,
        accent: "blue",
      },
      pulse: state.pulse,
      joinUrl: null,
    },
    {
      id: "timer",
      kind: "timerRunning",
      left: {
        icon: "timer",
        text: TIMER.label,
        meta: TIMER.meta,
        progress: null,
        bars: null,
        accent: "orange",
      },
      right: {
        icon: "clock",
        text: clock(TIMER.positionMs),
        meta: `-${clock(TIMER.durationMs - TIMER.positionMs)}`,
        progress: TIMER.positionMs / TIMER.durationMs,
        bars: null,
        accent: "orange",
      },
      pulse: false,
      joinUrl: null,
    },
  ];
}

export function snapshot(): Snapshot {
  const live = activities();
  return {
    size: state.size,
    paused: state.paused,
    hidden: false,
    demo: false,
    windowCount: 1,
    activities: live,
    visible: live.slice(0, 2),
    modules: MODULES.map((entry) => ({ ...entry, running: entry.implemented && !state.paused })),
    states: { media: mediaState() },
    settings: {
      general: {
        startAtLogin: false,
        screen: "primary",
        idleStyle: "dot",
        shortcut: "Ctrl+Alt+Space",
        animationSpeed: "normal",
        reducedMotion: false,
        hoverDelayMs: 180,
        closeDelayMs: 260,
      },
      liveActivity: { priority: ["media", "timers"], rotateSeconds: 6, showTwo: true },
      modules: {},
    },
    platform: {
      os: "windows",
      osLabel: "Windows 11",
      hasHardwareNotch: false,
      autostartAvailable: true,
      shortcutDefault: "Ctrl+Alt+Space",
      settingsPath: "preview",
    },
    notch: { hardware: false, width: 0, height: 0 },
    tabs: TABS,
  };
}

// ---------------------------------------------------------------------------
// The IPC shim
// ---------------------------------------------------------------------------

let nextId = 1;
const listeners = new Map<string, number>();

function transformCallback(callback: (event: unknown) => void): number {
  const id = nextId++;
  (window as unknown as Record<string, unknown>)[`_${id}`] = callback;
  return id;
}

function emit(): void {
  const id = listeners.get("lintel:snapshot");
  if (id === undefined) return;
  const handler = (window as unknown as Record<string, (event: unknown) => void>)[`_${id}`];
  handler?.({ event: "lintel:snapshot", id, payload: snapshot() });
}

export function setSize(size: NotchSize): void {
  if (state.size === size) return;
  state.size = size;
  emit();
}

export function pulse(): void {
  state.pulse = true;
  emit();
  state.pulse = false;
}

export function togglePlayback(): void {
  state.playing = !state.playing;
  emit();
}

export function togglePaused(): void {
  state.paused = !state.paused;
  emit();
}

async function invoke(command: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (command) {
    case "lintel_snapshot":
      return snapshot();
    case "lintel_expand":
      setSize("expanded");
      return null;
    case "lintel_collapse":
      setSize(activities().length > 0 ? "live" : "idle");
      return null;
    case "lintel_set_paused":
      state.paused = Boolean(args?.paused);
      emit();
      return null;
    case "lintel_dispatch":
      if (args?.module === "media") togglePlayback();
      return null;
    case "plugin:event|listen":
      listeners.set(String(args?.event), Number(args?.handler));
      return nextId++;
    case "plugin:event|unlisten":
      return null;
    default:
      return null;
  }
}

(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke, transformCallback };

// A real player advances on its own; this keeps the progress bar alive.
window.setInterval(() => {
  if (!state.playing || state.paused) return;
  // Loop, so the progress bar keeps moving while you watch the preview.
  state.positionMs = state.positionMs + 1000 >= TRACK.durationMs ? 0 : state.positionMs + 1000;
  emit();
}, 1000);

export const host = { setSize, pulse, togglePlayback, togglePaused, snapshot };

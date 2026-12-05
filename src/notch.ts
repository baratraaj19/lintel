import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Activity, MediaState, ModuleDescriptor, Segment, Snapshot } from "./types";

const notch = must<HTMLElement>("notch");
const shell = must<HTMLElement>("shell");
const live = must<HTMLElement>("live");
const panel = must<HTMLElement>("panel");
const tabsHost = must<HTMLElement>("tabs");
const body = must<HTMLElement>("panel-body");
const shellClock = must<HTMLElement>("shell-clock");
const panelClock = must<HTMLElement>("panel-clock");

let snapshot: Snapshot | null = null;
let activeTab = "home";
let hoverTimer: number | undefined;
let leaveTimer: number | undefined;
let lastLiveKey = "";
let lastPanelKey = "";

function must<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) throw new Error(`missing element #${id}`);
  return element as T;
}

// ---------------------------------------------------------------------------
// Icons: small hand-drawn strokes, one family.
// ---------------------------------------------------------------------------

const GLYPHS: Record<string, string> = {
  home: '<path d="M4 11.5 12 5l8 6.5"/><path d="M6.5 10.5V19h11v-8.5"/>',
  music:
    '<path d="M9 17V6l8-2v11"/><circle cx="7" cy="17" r="2.2"/><circle cx="15" cy="16" r="2.2"/>',
  waveform: '<path d="M4 12h2M9 8v8M14 5v14M19 10v4"/>',
  timer:
    '<circle cx="12" cy="13.5" r="6.5"/><path d="M12 10v3.5l2.4 1.8"/><path d="M9.5 3h5"/>',
  clock: '<circle cx="12" cy="12" r="7.5"/><path d="M12 8.5V12l2.6 1.6"/>',
  download: '<path d="M12 4v10"/><path d="M8 11l4 4 4-4"/><path d="M5 19h14"/>',
  check: '<path d="M5 13l4 4L19 7"/>',
  agent:
    '<rect x="4" y="7.5" width="16" height="11" rx="3"/><path d="M12 4v3.5"/><circle cx="9" cy="12.5" r="1" fill="currentColor" stroke="none"/><circle cx="15" cy="12.5" r="1" fill="currentColor" stroke="none"/>',
  message: '<path d="M4 5h16v11H9l-5 4z"/>',
  calendar:
    '<rect x="4" y="6" width="16" height="14" rx="2.5"/><path d="M4 10.5h16M9 4v3.5M15 4v3.5"/>',
  video: '<rect x="3" y="7" width="12.5" height="10" rx="2.5"/><path d="M15.5 11l5.5-3v8l-5.5-3z"/>',
  battery:
    '<rect x="3" y="8.5" width="16" height="7" rx="2"/><path d="M21 11v2"/><rect x="5.5" y="10.5" width="5" height="3" rx="1" fill="currentColor" stroke="none"/>',
  level: '<path d="M4 18V9M9 18V5M14 18v-6M19 18V7"/>',
  percent: '<path d="M6 18L18 6"/><circle cx="7.5" cy="7.5" r="2"/><circle cx="16.5" cy="16.5" r="2"/>',
  beam: '<path d="M4 8h16"/><path d="M6 8v11M18 8v11"/>',
  box: '<path d="M4 8.5 12 5l8 3.5v7L12 19l-8-3.5z"/><path d="M4 8.5 12 12l8-3.5M12 12v7"/>',
  sliders: '<path d="M4 8h10M18 8h2M4 16h4M12 16h8"/><circle cx="16" cy="8" r="2"/><circle cx="10" cy="16" r="2"/>',
  settings:
    '<circle cx="12" cy="12" r="2.6"/><path d="M12 4v2.2M12 17.8V20M4.9 8l1.9 1.1M17.2 14.9 19.1 16M4.9 16l1.9-1.1M17.2 9.1 19.1 8"/>',
  power: '<path d="M12 4v7"/><path d="M7.5 7a6.5 6.5 0 1 0 9 0"/>',
  play: '<path d="M8 5.5 18 12 8 18.5z" fill="currentColor" stroke="none"/>',
  pause:
    '<rect x="7" y="5.5" width="3.4" height="13" rx="1.2" fill="currentColor" stroke="none"/><rect x="13.6" y="5.5" width="3.4" height="13" rx="1.2" fill="currentColor" stroke="none"/>',
  previous: '<path d="M7 5.5v13"/><path d="M18.5 5.5 9 12l9.5 6.5z" fill="currentColor" stroke="none"/>',
  next: '<path d="M17 5.5v13"/><path d="M5.5 5.5 15 12l-9.5 6.5z" fill="currentColor" stroke="none"/>',
  chevron: '<path d="M9.5 5.5 16 12l-6.5 6.5"/>',
  dot: '<circle cx="12" cy="12" r="2" fill="currentColor" stroke="none"/>',
};

function svg(name: string): string {
  const paths = GLYPHS[name] ?? GLYPHS.beam;
  return `<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">${paths}</svg>`;
}

const TAB_ICONS: Record<string, string> = {
  home: "home",
  media: "music",
  agents: "agent",
  tools: "sliders",
  shelf: "box",
};

const MODULE_ICONS: Record<string, string> = {
  media: "music",
  agents: "agent",
  timers: "timer",
  downloads: "download",
  shelf: "box",
  calendar: "calendar",
  clipboard: "message",
  scratchpad: "beam",
  toggles: "power",
  system: "level",
};

// ---------------------------------------------------------------------------
// Small DOM helpers
// ---------------------------------------------------------------------------

function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className?: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function formatTime(date: Date): string {
  return date.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
}

function formatDate(date: Date): string {
  return date.toLocaleDateString(undefined, {
    weekday: "long",
    day: "numeric",
    month: "long",
  });
}

/** The same `m:ss` the Rust side puts on the pill. */
function formatClock(milliseconds: number): string {
  const total = Math.max(0, Math.floor(milliseconds / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  const ss = String(seconds).padStart(2, "0");
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, "0")}:${ss}`
    : `${minutes}:${ss}`;
}

// ---------------------------------------------------------------------------
// Live activity rendering
// ---------------------------------------------------------------------------

function segmentView(segment: Segment): HTMLElement {
  const wrap = element("div", "seg");
  wrap.dataset.accent = segment.accent;

  const icon = element("span", "seg-icon");
  icon.innerHTML = svg(segment.icon);
  wrap.append(icon);

  const copy = element("span", "seg-copy");
  copy.append(element("span", "seg-title", segment.text));
  if (segment.meta) copy.append(element("span", "seg-meta", segment.meta));
  wrap.append(copy);

  if (segment.bars && segment.bars.length > 0) {
    const bars = element("span", "bars");
    bars.setAttribute("aria-hidden", "true");
    segment.bars.forEach((value, index) => {
      const bar = element("i");
      bar.style.setProperty("--v", String(Math.min(1, Math.max(0.15, value))));
      bar.style.setProperty("--i", String(index));
      bars.append(bar);
    });
    wrap.append(bars);
  }

  if (typeof segment.progress === "number") {
    const progress = element("span", "seg-progress");
    const fill = element("i");
    fill.style.width = `${Math.round(segment.progress * 100)}%`;
    progress.append(fill);
    wrap.append(progress);
  }

  return wrap;
}

function activityKey(activity: Activity): string {
  return [
    activity.id,
    activity.left.text,
    activity.left.meta ?? "",
    activity.right.text,
    activity.right.meta ?? "",
    activity.right.progress ?? "",
  ].join("|");
}

function renderLive(snap: Snapshot): void {
  const key = `${snap.size}|${snap.paused}|${snap.visible.map(activityKey).join("~")}`;
  if (key === lastLiveKey) return;
  lastLiveKey = key;

  live.replaceChildren();
  const [primary, secondary] = snap.visible;
  if (primary) live.append(segmentView(primary.left));
  if (secondary) live.append(segmentView(secondary.left));

  const pulse = snap.visible.some((activity) => activity.pulse);
  shell.classList.toggle("pulse", pulse);
  if (pulse) {
    window.setTimeout(() => shell.classList.remove("pulse"), 1800);
  }
}

// ---------------------------------------------------------------------------
// Panel building blocks
// ---------------------------------------------------------------------------

function badge(text: string, state: string): HTMLElement {
  const node = element("span", "badge", text);
  node.dataset.state = state;
  return node;
}

function section(title: string, trailing?: HTMLElement): HTMLElement {
  const node = element("div", "section");
  node.append(element("span", undefined, title));
  if (trailing) node.append(trailing);
  return node;
}

function card(...children: HTMLElement[]): HTMLElement {
  const node = element("div", "card");
  node.append(...children);
  return node;
}

function chevron(): HTMLElement {
  const node = element("span", "chevron");
  node.innerHTML = svg("chevron");
  return node;
}

interface RowOptions {
  icon: string;
  title: string;
  sub?: string;
  accent?: string;
  trailing?: HTMLElement;
  onClick?: () => void;
}

function row(options: RowOptions): HTMLElement {
  const node = options.onClick
    ? element("button", "row")
    : element("div", "row");
  if (node instanceof HTMLButtonElement) {
    node.type = "button";
  }
  if (options.onClick) {
    node.dataset.interactive = "true";
    node.addEventListener("click", options.onClick);
  }

  const icon = element("span", "row-icon");
  icon.dataset.accent = options.accent ?? "neutral";
  icon.innerHTML = svg(options.icon);
  node.append(icon);

  const copy = element("div", "row-copy");
  copy.append(element("div", "row-title", options.title));
  if (options.sub) copy.append(element("div", "row-sub", options.sub));
  node.append(copy);

  if (options.trailing) node.append(options.trailing);
  return node;
}

function moduleRow(module: ModuleDescriptor): HTMLElement {
  const state = !module.implemented
    ? badge(module.arrives ?? "Planned", "soon")
    : !module.enabled
      ? badge("Off", "off")
      : badge(module.running ? "Running" : "On", module.running ? "running" : "off");
  const accent = module.running ? "green" : module.enabled ? "blue" : "neutral";
  return row({
    icon: MODULE_ICONS[module.key] ?? "beam",
    title: module.name,
    sub: module.description,
    accent,
    trailing: state,
  });
}

// ---------------------------------------------------------------------------
// Home
// ---------------------------------------------------------------------------

function homeView(snap: Snapshot): DocumentFragment {
  const fragment = document.createDocumentFragment();

  if (snap.demo) {
    fragment.append(element("div", "demo-flag", "Demo mode · activities are simulated"));
  }

  const hero = element("div", "hero");
  const time = element("div", "hero-time", formatTime(new Date()));
  time.id = "home-time";
  hero.append(time);
  const meta = element("div", "hero-meta");
  meta.append(element("div", undefined, formatDate(new Date())));
  meta.append(
    element(
      "div",
      undefined,
      snap.notch.hardware
        ? `${snap.platform.osLabel} · hardware notch`
        : `${snap.platform.osLabel} · simulated notch`,
    ),
  );
  hero.append(meta);
  fragment.append(hero);

  fragment.append(
    section(
      "Live activity",
      badge(
        snap.paused ? "Paused" : `${snap.activities.length} active`,
        snap.paused || snap.activities.length === 0 ? "off" : "running",
      ),
    ),
  );

  const activityRows: HTMLElement[] = [];
  if (snap.activities.length === 0) {
    const note = element(
      "p",
      "card-note",
      snap.paused
        ? "Everything is paused from the tray menu. Turn it back on there or in Settings."
        : "Nothing live right now. Media, timers, downloads and agents appear here as they happen.",
    );
    fragment.append(card(note));
  } else {
    for (const activity of snap.activities) {
      const detail = [activity.left.meta, activity.right.text]
        .filter((part): part is string => Boolean(part))
        .join(" · ");
      activityRows.push(
        row({
          icon: activity.left.icon,
          title: activity.left.text,
          sub: detail || undefined,
          accent: activity.left.accent === "neutral" ? "blue" : activity.left.accent,
        }),
      );
    }
    fragment.append(card(...activityRows));
  }

  const enabled = snap.modules.filter((module) => module.enabled);
  fragment.append(
    section("Modules", badge(`${enabled.length} of ${snap.modules.length} on`, "off")),
  );
  fragment.append(
    card(
      row({
        icon: snap.paused ? "play" : "pause",
        title: snap.paused ? "Resume everything" : "Pause everything",
        sub: snap.paused
          ? "Start the modules again"
          : "Stop every module; nothing runs while paused",
        accent: snap.paused ? "green" : "neutral",
        trailing: chevron(),
        onClick: () => {
          void invoke("lintel_set_paused", { paused: !snap.paused }).catch(() => undefined);
        },
      }),
      row({
        icon: "beam",
        title: "Registration",
        sub: `${snap.settings.general.shortcut} toggles the panel · drawn on ${snap.windowCount} ${
          snap.windowCount === 1 ? "screen" : "screens"
        }`,
      }),
    ),
  );

  return fragment;
}

// ---------------------------------------------------------------------------
// Media
// ---------------------------------------------------------------------------

function transportButton(
  icon: string,
  label: string,
  action: string,
  enabled: boolean,
  primary = false,
): HTMLButtonElement {
  const button = element("button", primary ? "primary" : undefined);
  button.type = "button";
  button.title = label;
  button.setAttribute("aria-label", label);
  button.disabled = !enabled;
  button.innerHTML = svg(icon);
  button.addEventListener("click", () => {
    void invoke("lintel_dispatch", { module: "media", action, payload: {} }).catch(
      () => undefined,
    );
  });
  return button;
}

function nowPlaying(media: MediaState): HTMLElement {
  const head = element("div", "now-head");

  const artwork = element("div", "artwork");
  artwork.innerHTML = svg("music");
  head.append(artwork);

  const copy = element("div", "now-copy");
  copy.append(element("div", "now-title", media.title || "Unknown track"));
  const sub = [media.artist, media.album].filter(Boolean).join(" · ") || media.source;
  copy.append(element("div", "now-sub", sub));
  head.append(copy);

  const node = card(head);

  if (media.durationMs > 0) {
    const track = element("div", "now-track");
    const progress = element("div", "progress");
    const fill = element("i");
    fill.style.width = `${Math.round((media.positionMs / media.durationMs) * 100)}%`;
    progress.append(fill);
    track.append(progress);

    const times = element("div", "times");
    times.append(element("span", undefined, formatClock(media.positionMs)));
    times.append(
      element("span", undefined, `-${formatClock(media.durationMs - media.positionMs)}`),
    );
    track.append(times);
    node.append(track);
  }

  const transport = element("div", "transport");
  transport.append(
    transportButton("previous", "Previous track", "previous", media.canPrevious),
    transportButton(
      media.playing ? "pause" : "play",
      media.playing ? "Pause" : "Play",
      "toggle",
      media.canToggle,
      true,
    ),
    transportButton("next", "Next track", "next", media.canNext),
  );
  node.append(transport);
  return node;
}

function mediaView(snap: Snapshot): DocumentFragment {
  const fragment = document.createDocumentFragment();
  const media = snap.states.media;
  const playing = Boolean(media && media.available);

  fragment.append(
    section("Now playing", playing ? badge(media?.source ?? "", "running") : undefined),
  );

  if (playing && media) {
    fragment.append(nowPlaying(media));
  } else {
    fragment.append(
      card(
        element(
          "p",
          "card-note",
          "Nothing is playing. Start a track in any player and it shows up here; Windows reports every app that publishes a media session, macOS reports Music and Spotify.",
        ),
      ),
    );
  }

  const module = snap.modules.find((candidate) => candidate.key === "media");
  if (module) {
    fragment.append(section("Module"));
    fragment.append(card(moduleRow(module)));
  }
  return fragment;
}

// ---------------------------------------------------------------------------
// Everything else: the module list for the tab
// ---------------------------------------------------------------------------

function tabModules(snap: Snapshot, tab: string): ModuleDescriptor[] {
  return snap.modules.filter((module) => module.tab === tab);
}

function modulesView(snap: Snapshot, tab: string): DocumentFragment {
  const fragment = document.createDocumentFragment();
  const modules = tabModules(snap, tab);
  const label = snap.tabs.find((candidate) => candidate.id === tab)?.label ?? "Modules";

  fragment.append(section(label));
  if (modules.length === 0) {
    fragment.append(card(element("p", "card-note", "Nothing lives in this tab yet.")));
    return fragment;
  }
  fragment.append(card(...modules.map(moduleRow)));

  const pending = modules.filter((module) => !module.implemented);
  if (pending.length > 0) {
    fragment.append(
      card(
        element(
          "p",
          "card-note",
          "Modules marked with a step are not built yet. Nothing runs and no permission is requested for them.",
        ),
      ),
    );
  }
  return fragment;
}

// ---------------------------------------------------------------------------
// Panel
// ---------------------------------------------------------------------------

function renderPanel(snap: Snapshot): void {
  const key = [
    activeTab,
    snap.size,
    snap.paused,
    snap.demo,
    snap.visible.map(activityKey).join("~"),
    snap.activities.map(activityKey).join("~"),
    snap.modules.map((module) => `${module.key}:${module.enabled}:${module.running}`).join(","),
    snap.windowCount,
    snap.settings.general.shortcut,
    JSON.stringify(snap.states),
  ].join("|");
  if (key === lastPanelKey) return;
  lastPanelKey = key;

  const scroll = body.scrollTop;
  body.replaceChildren();
  if (activeTab === "home") {
    body.append(homeView(snap));
  } else if (activeTab === "media") {
    body.append(mediaView(snap));
  } else {
    body.append(modulesView(snap, activeTab));
  }
  body.scrollTop = scroll;
}

function renderTabs(snap: Snapshot): void {
  if (tabsHost.childElementCount !== snap.tabs.length) {
    tabsHost.replaceChildren();
    for (const tab of snap.tabs) {
      const button = element("button", "tab");
      button.type = "button";
      button.setAttribute("role", "tab");
      button.title = tab.label;
      button.setAttribute("aria-label", tab.label);
      button.innerHTML = svg(TAB_ICONS[tab.id] ?? "beam");
      button.addEventListener("click", () => {
        activeTab = tab.id;
        lastPanelKey = "";
        if (snapshot) {
          renderTabs(snapshot);
          renderPanel(snapshot);
        }
      });
      tabsHost.append(button);
    }
  }
  for (const [index, tab] of snap.tabs.entries()) {
    const button = tabsHost.children[index] as HTMLButtonElement;
    button.setAttribute("aria-selected", String(tab.id === activeTab));
  }
}

function apply(snap: Snapshot): void {
  snapshot = snap;
  notch.dataset.size = snap.size;
  notch.dataset.motion = snap.settings.general.reducedMotion
    ? "reduced"
    : snap.settings.general.animationSpeed;

  renderLive(snap);
  renderTabs(snap);
  renderPanel(snap);

  const now = formatTime(new Date());
  shellClock.textContent = now;
  panelClock.textContent = now;
}

// ---------------------------------------------------------------------------
// Interaction
// ---------------------------------------------------------------------------

function expand(): void {
  window.clearTimeout(hoverTimer);
  void invoke("lintel_expand").catch(() => undefined);
}

function collapse(): void {
  window.clearTimeout(leaveTimer);
  void invoke("lintel_collapse").catch(() => undefined);
}

function scheduleExpand(): void {
  if (!snapshot || snapshot.size === "expanded") return;
  window.clearTimeout(hoverTimer);
  const delay = snapshot.settings.general.hoverDelayMs;
  hoverTimer = window.setTimeout(expand, Math.max(delay, 0));
}

function scheduleCollapse(): void {
  if (!snapshot || snapshot.size !== "expanded") return;
  window.clearTimeout(leaveTimer);
  const delay = snapshot.settings.general.closeDelayMs;
  leaveTimer = window.setTimeout(collapse, Math.max(delay, 0));
}

function cancelCollapse(): void {
  window.clearTimeout(leaveTimer);
}

const interactive = [shell, panel];
for (const target of interactive) {
  target.addEventListener("pointerenter", () => {
    cancelCollapse();
    scheduleExpand();
  });
  target.addEventListener("pointerleave", (event) => {
    window.clearTimeout(hoverTimer);
    const next = event.relatedTarget as Node | null;
    if (next && interactive.some((node) => node.contains(next))) return;
    scheduleCollapse();
  });
}

shell.addEventListener("click", (event) => {
  const target = event.target as HTMLElement | null;
  if (target && target.closest("button")) return;
  if (!snapshot) return;
  window.clearTimeout(hoverTimer);
  if (snapshot.size === "expanded") collapse();
  else expand();
});

shell.addEventListener(
  "wheel",
  (event) => {
    if (!snapshot) return;
    if (snapshot.size !== "expanded" && event.deltaY > 0) {
      expand();
      return;
    }
    void invoke("lintel_scroll", { delta: -event.deltaY }).catch(() => undefined);
  },
  { passive: true },
);

window.addEventListener("keydown", (event) => {
  if (event.key === "Escape") collapse();
});

// Text fields are the only thing allowed to pull the keyboard into the notch.
window.addEventListener("focusin", (event) => {
  const target = event.target as HTMLElement | null;
  if (target && /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName)) {
    void invoke("lintel_keyboard_focus", { enabled: true }).catch(() => undefined);
  }
});
window.addEventListener("focusout", () => {
  void invoke("lintel_keyboard_focus", { enabled: false }).catch(() => undefined);
});

document.getElementById("open-settings")?.addEventListener("click", () => {
  void invoke("lintel_open_settings").catch(() => undefined);
});

document.getElementById("quit")?.addEventListener("click", () => {
  void invoke("lintel_quit").catch(() => undefined);
});

// ---------------------------------------------------------------------------
// Boot
// ---------------------------------------------------------------------------

for (const icon of document.querySelectorAll<HTMLElement>(".foot-icon")) {
  icon.innerHTML = svg(icon.dataset.icon ?? "beam");
}

window.setInterval(() => {
  const now = formatTime(new Date());
  shellClock.textContent = now;
  panelClock.textContent = now;
  const homeTime = document.getElementById("home-time");
  if (homeTime) homeTime.textContent = now;
}, 1000);

void listen<Snapshot>("lintel:snapshot", (event) => apply(event.payload));
void invoke<Snapshot>("lintel_snapshot")
  .then(apply)
  .catch((error: unknown) => {
    body.textContent = `Lintel could not read its state: ${String(error)}`;
  });

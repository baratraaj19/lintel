import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Activity, ModuleDescriptor, Segment, Snapshot } from "./types";

const notch = must<HTMLElement>("notch");
const shell = must<HTMLElement>("shell");
const live = must<HTMLElement>("live");
const panel = must<HTMLElement>("panel");
const tabsHost = must<HTMLElement>("tabs");
const body = must<HTMLElement>("panel-body");
const status = must<HTMLElement>("panel-status");
const shellClock = must<HTMLElement>("shell-clock");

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
};

function glyph(name: string): string {
  const body = GLYPHS[name] ?? GLYPHS.beam;
  return `<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">${body}</svg>`;
}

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

// ---------------------------------------------------------------------------
// Live activity rendering
// ---------------------------------------------------------------------------

function segmentView(segment: Segment): HTMLElement {
  const wrap = element("div", "seg");
  wrap.dataset.accent = segment.accent;

  const icon = element("span", "seg-icon");
  icon.innerHTML = glyph(segment.icon);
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
// Panel rendering
// ---------------------------------------------------------------------------

function badge(text: string, state: string): HTMLElement {
  const node = element("span", "badge", text);
  node.dataset.state = state;
  return node;
}

function moduleCard(module: ModuleDescriptor): HTMLElement {
  const card = element("div", "card");
  const head = element("div", "card-head");
  head.append(element("h3", undefined, module.name));

  if (!module.implemented) {
    head.append(badge(module.arrives ?? "Planned", "soon"));
  } else if (module.enabled) {
    head.append(badge(module.running ? "Running" : "On", module.running ? "running" : "off"));
  } else {
    head.append(badge("Off", "off"));
  }
  card.append(head);
  card.append(element("p", undefined, module.description));

  if (!module.implemented && module.arrives) {
    const note = element(
      "p",
      "muted",
      `Not built yet — arrives in ${module.arrives}. Nothing is running and no permission is requested.`,
    );
    note.style.marginTop = "8px";
    card.append(note);
  }
  return card;
}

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

  const activityCard = element("div", "card");
  const activityHead = element("div", "card-head");
  activityHead.append(element("h3", undefined, "Live activity"));
  activityHead.append(
    badge(
      snap.paused ? "Paused" : `${snap.activities.length} active`,
      snap.paused ? "off" : snap.activities.length > 0 ? "running" : "off",
    ),
  );
  activityCard.append(activityHead);

  if (snap.activities.length === 0) {
    activityCard.append(
      element(
        "p",
        undefined,
        snap.paused
          ? "Everything is paused from the tray menu. Turn it back on there or in Settings."
          : "Nothing live right now. Media, timers, downloads and agents will appear here as they happen.",
      ),
    );
  } else {
    snap.activities.forEach((activity, index) => {
      const row = element("div", "activity-row");
      row.append(element("span", "activity-rank", String(index + 1)));
      const kind = element("span", "activity-kind", activity.left.text);
      const detail = [activity.left.meta, activity.right.text]
        .filter((part): part is string => Boolean(part))
        .join(" · ");
      if (detail) kind.append(element("small", undefined, detail));
      row.append(kind);
      row.dataset.accent = activity.left.accent;
      activityCard.append(row);
    });
  }
  fragment.append(activityCard);

  const enabled = snap.modules.filter((module) => module.enabled);
  const moduleCardElement = element("div", "card");
  const moduleHead = element("div", "card-head");
  moduleHead.append(element("h3", undefined, "Modules"));
  moduleHead.append(badge(`${enabled.length} of ${snap.modules.length} on`, "off"));
  moduleCardElement.append(moduleHead);
  moduleCardElement.append(
    element(
      "p",
      undefined,
      enabled.length === 0
        ? "No module is on. Enable them on their own page in Settings. A module that is off uses no CPU and asks for no permission."
        : enabled.map((module) => module.name).join(" · "),
    ),
  );
  fragment.append(moduleCardElement);

  const shortcutCard = element("div", "card");
  const shortcutHead = element("div", "card-head");
  shortcutHead.append(element("h3", undefined, "Shortcut and screens"));
  shortcutCard.append(shortcutHead);
  shortcutCard.append(
    element(
      "p",
      undefined,
      `${snap.settings.general.shortcut} toggles this panel · notch drawn on ${snap.windowCount} ${
        snap.windowCount === 1 ? "screen" : "screens"
      }`,
    ),
  );
  fragment.append(shortcutCard);

  return fragment;
}

function tabModules(snap: Snapshot, tab: string): ModuleDescriptor[] {
  return snap.modules.filter((module) => module.tab === tab);
}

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
  ].join("|");
  if (key === lastPanelKey) return;
  lastPanelKey = key;

  body.replaceChildren();
  if (activeTab === "home") {
    body.append(homeView(snap));
  } else {
    const modules = tabModules(snap, activeTab);
    if (modules.length === 0) {
      body.append(element("div", "empty", "Nothing lives in this tab yet."));
    } else {
      for (const module of modules) body.append(moduleCard(module));
    }
  }

  status.textContent = snap.paused
    ? "Paused — no module is running"
    : `Notch on ${snap.windowCount} ${snap.windowCount === 1 ? "screen" : "screens"} · ${
        snap.platform.hasHardwareNotch ? "hardware notch" : "simulated notch"
      }`;
}

function renderTabs(snap: Snapshot): void {
  if (tabsHost.childElementCount === snap.tabs.length) {
    for (const [index, tab] of snap.tabs.entries()) {
      const button = tabsHost.children[index] as HTMLButtonElement;
      button.setAttribute("aria-selected", String(tab.id === activeTab));
    }
    return;
  }
  tabsHost.replaceChildren();
  for (const tab of snap.tabs) {
    const button = element("button", "tab", tab.label);
    button.type = "button";
    button.setAttribute("role", "tab");
    button.setAttribute("aria-selected", String(tab.id === activeTab));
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

function apply(snap: Snapshot): void {
  snapshot = snap;
  notch.dataset.size = snap.size;
  notch.dataset.motion = snap.settings.general.reducedMotion
    ? "reduced"
    : snap.settings.general.animationSpeed;

  renderLive(snap);
  renderTabs(snap);
  renderPanel(snap);

  const pause = document.getElementById("pause");
  if (pause) pause.textContent = snap.paused ? "Resume" : "Pause";
  shellClock.textContent = formatTime(new Date());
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

document.getElementById("pause")?.addEventListener("click", () => {
  if (!snapshot) return;
  void invoke("lintel_set_paused", { paused: !snapshot.paused }).catch(() => undefined);
});

document.getElementById("open-settings")?.addEventListener("click", () => {
  void invoke("lintel_open_settings").catch(() => undefined);
});

// ---------------------------------------------------------------------------
// Boot
// ---------------------------------------------------------------------------

window.setInterval(() => {
  const now = new Date();
  shellClock.textContent = formatTime(now);
  const homeTime = document.getElementById("home-time");
  if (homeTime) homeTime.textContent = formatTime(now);
}, 1000);

void listen<Snapshot>("lintel:snapshot", (event) => apply(event.payload));
void invoke<Snapshot>("lintel_snapshot")
  .then(apply)
  .catch((error: unknown) => {
    body.textContent = `Lintel could not read its state: ${String(error)}`;
  });

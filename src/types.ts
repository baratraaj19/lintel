// Types mirroring what the Rust side serialises. The frontend renders these and
// never derives state of its own.

export type NotchSize = "idle" | "live" | "expanded";
export type Accent = "neutral" | "blue" | "orange" | "green" | "red";
export type FieldKind =
  | "bool"
  | "select"
  | "text"
  | "number"
  | "priority"
  | "permissions"
  | "action"
  | "note";

export interface Segment {
  icon: string;
  text: string;
  meta: string | null;
  progress: number | null;
  bars: number[] | null;
  accent: Accent;
}

export interface Activity {
  id: string;
  kind: string;
  left: Segment;
  right: Segment;
  pulse: boolean;
  joinUrl: string | null;
}

/** `states.media` from the Rust media module. */
export interface MediaState {
  available: boolean;
  source: string;
  title: string;
  artist: string;
  album: string;
  playing: boolean;
  positionMs: number;
  durationMs: number;
  canToggle: boolean;
  canNext: boolean;
  canPrevious: boolean;
}

export interface ModuleDescriptor {
  id: string;
  key: string;
  name: string;
  description: string;
  implemented: boolean;
  enabled: boolean;
  running: boolean;
  defaultEnabled: boolean;
  arrives: string | null;
  platforms: string[];
  tab: string;
}

export interface GeneralSettings {
  startAtLogin: boolean;
  screen: string;
  idleStyle: string;
  shortcut: string;
  animationSpeed: string;
  reducedMotion: boolean;
  hoverDelayMs: number;
  closeDelayMs: number;
}

export interface LiveActivitySettings {
  priority: string[];
  rotateSeconds: number;
  showTwo: boolean;
}

export interface AppSettings {
  general: GeneralSettings;
  liveActivity: LiveActivitySettings;
  modules: Record<string, { enabled: boolean }>;
}

export interface PlatformSummary {
  os: string;
  osLabel: string;
  hasHardwareNotch: boolean;
  autostartAvailable: boolean;
  shortcutDefault: string;
  settingsPath: string;
}

export interface NotchInfo {
  hardware: boolean;
  width: number;
  height: number;
}

export interface TabInfo {
  id: string;
  label: string;
}

export interface Snapshot {
  size: NotchSize;
  paused: boolean;
  hidden: boolean;
  demo: boolean;
  windowCount: number;
  activities: Activity[];
  visible: Activity[];
  modules: ModuleDescriptor[];
  /** Every running module's own state, keyed by module key. */
  states: Record<string, MediaState>;
  settings: AppSettings;
  platform: PlatformSummary;
  notch: NotchInfo;
  tabs: TabInfo[];
}

export interface FieldOption {
  value: string;
  label: string;
}

export interface SettingField {
  key: string;
  label: string;
  kind: FieldKind;
  help: string | null;
  value: unknown;
  options: FieldOption[];
  min: number | null;
  max: number | null;
  step: number | null;
}

export interface SettingsSection {
  title: string;
  fields: SettingField[];
}

export interface SettingsPage {
  id: string;
  title: string;
  subtitle: string;
  sections: SettingsSection[];
}

export interface PermissionInfo {
  id: string;
  title: string;
  why: string;
  module: string;
  platforms: string[];
  requestedWhen: string;
  status: string;
}

export interface SettingsSchema {
  pages: SettingsPage[];
  platform: PlatformSummary;
  warnings: string[];
  version: string;
}

export interface SettingsPayload {
  schema: SettingsSchema;
  snapshot: Snapshot;
}

export const ACTIVITY_LABELS: Record<string, string> = {
  agentNeedsYou: "An agent needs you",
  timerFinished: "A timer finished",
  calendarSoon: "A meeting starts soon",
  downloadFinished: "A download finished",
  timerRunning: "A timer is running",
  mediaPlaying: "Music is playing",
  downloadProgress: "A download is in progress",
  batteryLow: "The battery is low",
};

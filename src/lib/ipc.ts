import { Channel, invoke } from "@tauri-apps/api/core";
import type { Layout, ShapeMode } from "../island/mode";
import type { ColorChoice } from "./palette";

// Typed wrappers for Rust commands (src-tauri/src/*.rs).
export const getIslandLayout = () => invoke<Layout>("get_island_layout");
export const setIslandMode = (mode: ShapeMode) => invoke<void>("set_island_mode", { mode });
/** Full lyrics open: the expanded panel is `Layout.lyrics` wider, Rust widens its hit area to match. */
export const setLyricsOpen = (on: boolean) => invoke<void>("set_lyrics_open", { on });
export const setCalendarOpen = (on: boolean) => invoke<void>("set_calendar_open", { on });

export type ShelfItem = {
  id: number;
  path: string;
  name: string;
  size: number | null;
  isDir: boolean;
  addedAt: number;
  exists: boolean;
};

export const shelf = {
  list: () => invoke<ShelfItem[]>("shelf_list"),
  add: (paths: string[]) => invoke<ShelfItem[]>("shelf_add", { paths }),
  remove: (id: number) => invoke<ShelfItem[]>("shelf_remove", { id }),
  clear: () => invoke<ShelfItem[]>("shelf_clear"),
  reveal: (id: number) => invoke<void>("shelf_reveal", { id }),
  thumbnail: (id: number, size: number) => invoke<string>("shelf_thumbnail", { id, size }),
  dragOut: (ids: number[]) => invoke<void>("shelf_drag_out", { ids }),
};

export type Theme = "dark" | "light";

export type Scale = "auto" | "100" | "115" | "130" | "150";
export type NotchStyle = "notch" | "floating";

export type Settings = {
  scale: Scale;
  notchStyle: NotchStyle;
  /** Liquid-glass look instead of a solid gradient. */
  glass: boolean;
  /** 0..1: how much of the island colour tints the glass. */
  glassTint: number;
  radius: number;
  opacity: number;
  theme: Theme;
  animations: boolean;
  shortcut: string;
  quickPasteShortcut: string;
  launchAtStartup: boolean;
  clipboardEnabled: boolean;
  clipboardImages: boolean;
  clipboardMaxItems: number;
  musicEnabled: boolean;
  weatherEnabled: boolean;
  weatherUnit: "c" | "f";
  weatherAutoLocation: boolean;
  weatherPlace: Place | null;
  language: "en" | "id";
  hudEnabled: boolean;
  mascotEnabled: boolean;
  colorFollowMusic: boolean;
  colorPreset: ColorChoice;
  /** The two stops for colorPreset "custom", as #rrggbb. */
  colorCustom: [string, string];
  lyricsEnabled: boolean;
  /** Monitor name; "" = primary. */
  monitor: string;
  /** -1 far left, 0 centre, 1 far right. */
  positionOffset: number;
  /** Files dropped on the notch are converted instead of shelved as-is. */
  convertEnabled: boolean;
  convertTarget: ConvertTarget;
  /** Other apps' Windows notifications in the notch. */
  notifyEnabled: boolean;
  notifyHideBody: boolean;
  notifyMutedApps: string[];
  /** Which look the island and Settings use; V1 stays selectable. */
  uiVersion: "v1" | "v2";
  /** Auto-hide: at rest only a thin tab shows at the screen edge; hover opens the island. */
  autoHide: boolean;
};

/** "noIdentity": the sparse package isn't registered (see README → Notifikasi). */
export type NotifyStatus = "off" | "noIdentity" | "unknown" | "denied" | "allowed";
export type Notice = { id: number; app: string; title: string; body: string; icon: string | null; at: number; whatsapp: boolean };

export const NOTIFY_EVENT = "notify://new";
export const NOTIFY_STATUS_EVENT = "notify://status";

export const notifyApi = {
  get: () => invoke<{ status: NotifyStatus; items: Notice[] }>("notify_get"),
  requestAccess: () => invoke<void>("notify_request_access"),
  dismiss: (id: number) => invoke<void>("notify_dismiss", { id }),
  /** Opens the WhatsApp chat or group the notification came from. */
  open: (id: number) => invoke<void>("notify_open", { id }),
  clear: () => invoke<void>("notify_clear"),
  openSettings: () => invoke<void>("open_notification_settings"),
};

/** `date`: local calendar day, YYYY-MM-DD. */
export type Task = { id: number; date: string; title: string; done: boolean; time: string | null };

export const tasksApi = {
  list: (from: string, to: string) => invoke<Task[]>("tasks_list", { from, to }),
  add: (date: string, title: string, time: string | null) => invoke<void>("tasks_add", { date, title, time }),
  takeDue: (date: string, time: string) => invoke<Task[]>("tasks_take_due", { date, time }),
  setDone: (id: number, done: boolean) => invoke<void>("tasks_set_done", { id, done }),
  remove: (id: number) => invoke<void>("tasks_delete", { id }),
};

export type ConvertTarget = "png" | "jpg" | "bmp" | "tiff" | "pdf";
/** One dropped file: where its converted copy went, or why it couldn't be converted. */
export type ConvertOutcome = { source: string; output: string | null; error: string | null };

/** How far `paths[index]` is: 0..1, or null = working, amount unknown (Word documents). */
export type ConvertProgress = { index: number; progress: number | null };

export const convertApi = {
  run: (paths: string[], target: ConvertTarget, onProgress: (p: ConvertProgress) => void) => {
    const channel = new Channel<ConvertProgress>();
    channel.onmessage = onProgress;
    return invoke<ConvertOutcome[]>("convert_files", { paths, target, onProgress: channel });
  },
  /** Move a result waiting in the notch next to its original; returns the saved path. */
  save: (pending: string, source: string) => invoke<string>("convert_save", { pending, source }),
  discard: (pending: string) => invoke<void>("convert_discard", { pending }),
};

export type Place = { name: string; region: string; lat: number; lon: number };

type Range = [number, number];
export type SettingsLimits = Record<
  "glassTint" | "radius" | "opacity" | "clipboardMaxItems",
  Range
>;

export const SETTINGS_EVENT = "settings://changed";

export const settingsApi = {
  get: () => invoke<Settings>("get_settings"),
  limits: () => invoke<SettingsLimits>("get_settings_limits"),
  update: (settings: Settings) => invoke<Settings>("update_settings", { settings }),
  reset: () => invoke<Settings>("reset_settings"),
  open: () => invoke<void>("open_settings"),
  monitors: () => invoke<string[]>("list_monitors"),
};

export type ClipKind = "text" | "url" | "image";
export type ClipItem = { id: number; kind: ClipKind; text: string; pinned: boolean; createdAt: number };

export const UPDATE_EVENT = "update://available";
export const updateApi = {
  check: () => invoke<{ version: string } | null>("update_check"),
  install: () => invoke<void>("update_install"),
};

export const CLIPBOARD_EVENT = "clipboard://changed";
/** Payload of CLIPBOARD_EVENT: what was just copied, or null for list edits. */
export type Captured = { kind: ClipKind; preview: string } | null;

export const clipboardApi = {
  list: (query: string) => invoke<ClipItem[]>("clipboard_list", { query }),
  copy: (id: number) => invoke<void>("clipboard_copy", { id }),
  dragOut: (id: number) => invoke<void>("clipboard_drag_out", { id }),
  ocr: (id: number) => invoke<void>("clipboard_ocr", { id }),
  quickPaste: (id: number) => invoke<void>("clipboard_quick_paste", { id }),
  quickCancel: () => invoke<void>("clipboard_quick_cancel"),
  pin: (id: number, pinned: boolean) => invoke<void>("clipboard_pin", { id, pinned }),
  remove: (id: number) => invoke<void>("clipboard_delete", { id }),
  clear: (includePinned: boolean) => invoke<void>("clipboard_clear", { includePinned }),
  image: (id: number) => invoke<string>("clipboard_image", { id }),
};

export type NowPlaying = {
  app: string;
  title: string;
  artist: string;
  album: string;
  playing: boolean;
  canPlayPause: boolean;
  canNext: boolean;
  canPrevious: boolean;
  positionMs: number;
  durationMs: number;
  positionAt: number;
  trackKey: string;
};

export const MEDIA_EVENT = "media://changed";

export const mediaApi = {
  get: () => invoke<NowPlaying | null>("media_get"),
  cover: (trackKey: string) => invoke<string | null>("media_cover", { trackKey }),
  control: (action: "toggle" | "next" | "previous") => invoke<void>("media_control", { action }),
};

export type WeatherReport = {
  place: Place;
  auto: boolean;
  current: { tempC: number; feelsC: number; code: number; isDay: boolean; windKmh: number; humidity: number };
  daily: { date: string; code: number; maxC: number; minC: number }[];
  fetchedAt: number;
};
export type WeatherProblem =
  | { kind: "disabled" }
  | { kind: "locationOff" }
  | { kind: "locationFailed"; message: string }
  | { kind: "needsPlace" }
  | { kind: "network"; message: string };
export type WeatherView = { report: WeatherReport | null; problem: WeatherProblem | null; refreshing: boolean };

export const WEATHER_EVENT = "weather://changed";

export const weatherApi = {
  get: () => invoke<WeatherView>("weather_get"),
  refresh: () => invoke<WeatherView>("weather_refresh"),
  search: (query: string) => invoke<Place[]>("weather_search", { query }),
  openLocationSettings: () => invoke<void>("open_location_settings"),
};

export type Volume = { level: number; muted: boolean };

export const HUD_EVENT = "hud://changed";
export type Hud =
  | { kind: "capsLock"; on: boolean }
  | { kind: "volume"; level: number; muted: boolean }
  | { kind: "brightness"; level: number }
  | { kind: "bluetoothPower"; on: boolean }
  | { kind: "bluetoothDevice"; name: string; connected: boolean }
  | { kind: "wifiPower"; on: boolean }
  | { kind: "wifiNetwork"; connected: boolean; ssid: string };

export const volumeApi = {
  get: () => invoke<Volume>("volume_get"),
  set: (v: { level?: number; muted?: boolean }) => invoke<Volume>("volume_set", v),
};

/** `words` only when the source times each word (enhanced LRC). */
export type LyricLine = { timeMs: number; text: string; words?: { timeMs: number; text: string }[] };
export type LyricsSource = "local" | "lrclib";
export type Lyrics =
  | { status: "found"; source: LyricsSource; synced: LyricLine[]; plain: string }
  | { status: "instrumental"; source: LyricsSource }
  | { status: "notFound" }
  | { status: "disabled" };

export const lyricsApi = {
  get: (title: string, artist: string, album: string, durationMs: number) =>
    invoke<Lyrics>("lyrics_get", { title, artist, album, durationMs }),
  openFolder: () => invoke<void>("open_lyrics_folder"),
};

/** Claude Code sessions reported by its hooks (src-tauri/src/claude.rs). */
export type ClaudeSession = {
  id: string;
  cwd: string;
  state: "working" | "waiting" | "idle";
  tool: string | null;
  prompt: string;
  updated: number;
};
export type ClaudeQuestion = {
  question: string;
  header?: string;
  options: { label: string; description?: string }[];
  multiSelect?: boolean;
};
/** A permission prompt, or Claude's multiple-choice question (`questions`), waiting for an answer in the notch. */
export type ClaudeRequest = { id: number; session: string; cwd: string; tool: string; detail: string; questions: ClaudeQuestion[] | null; at: number };
export type ClaudeState = { sessions: ClaudeSession[]; requests: ClaudeRequest[] };

export const CLAUDE_EVENT = "claude://changed";

export const claudeApi = {
  state: () => invoke<ClaudeState>("claude_state"),
  decide: (id: number, decision: "allow" | "deny" | "terminal") => invoke<void>("claude_decide", { id, decision }),
  /** Question text → chosen label(s), comma-joined for multi-select. */
  answer: (id: number, answers: Record<string, string>) => invoke<void>("claude_answer", { id, answers }),
  hooksInstalled: () => invoke<boolean>("claude_hooks_installed"),
  installHooks: (on: boolean) => invoke<boolean>("claude_hooks_install", { on }),
};

import { useEffect, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { CLIPBOARD_EVENT, clipboardApi, convertApi, tasksApi, HUD_EVENT, UPDATE_EVENT, setCalendarOpen, setLyricsOpen, settingsApi, type Captured, type Hud, type Notice } from "../lib/ipc";
import { LangProvider, useLocale, useT } from "../lib/i18n";
import { useSettings } from "../lib/useSettings";
import { useMedia } from "../lib/useMedia";
import { useLyrics } from "../lib/useLyrics";
import { useWeather } from "../lib/useWeather";
import { useCoverTint } from "../lib/useCoverTint";
import { islandColors } from "../lib/palette";
import { temp, describe } from "../lib/weather";
import { Clipboard } from "../clipboard/Clipboard";
import { DONE_LABEL, PHASE_LABEL, Timer } from "../timer/Timer";
import { chime, clock, left, useTimer } from "../timer/useTimer";
import { baseName, Claude, ClaudePill, useClaude } from "../claude/Claude";
import { CompactNowPlaying, Music } from "../music/Music";
import { Weather } from "../weather/Weather";
import { WeatherIcon } from "../weather/WeatherIcon";
import { Shelf, useShelf } from "../shelf/Shelf";
import { Convert, toItems, type ConvertItem } from "../convert/Convert";
import { Notifications, NoticePill } from "../notify/Notifications";
import { Calendar, iso, showToday } from "../calendar/Calendar";
import { useNotify } from "../lib/useNotify";
import { IslandShape } from "./IslandShape";
import { Rail, type View } from "./Rail";
import { KebyBadge, MascotProvider, V2Provider, WanderingKeby } from "./Keby";
import { KebyLamp, useLampEyes } from "../v2/KebyLamp";
import { lampGround, lampLift, lampTint, tintForTheme } from "../v2/lamp";
import { pickMood } from "./mood";
import { useIsland } from "./useIsland";

const LYRICS_VIEW_KEY = "keby.lyricsView";

/** Full lyrics beside the player, remembered per viewer. */
function useShowLyrics() {
  const [on, setOn] = useState(() => {
    try {
      return localStorage.getItem(LYRICS_VIEW_KEY) === "1";
    } catch {
      return false;
    }
  });
  const set = (v: boolean) => {
    setOn(v);
    try {
      localStorage.setItem(LYRICS_VIEW_KEY, v ? "1" : "0");
    } catch {
      /* private storage unavailable: the toggle just isn't remembered */
    }
  };
  return [on, set] as const;
}

const TOAST_MS = 2400;
const HUD_MS = 1600;
/// Device / network names need a moment longer to read.
const HUD_NAMED_MS = 2600;
/// Keby naps after this long without hover, toasts or HUDs.
const SLEEP_AFTER_MS = 2 * 60_000;
/// How long a notification keeps the notch open (hovering keeps it open longer).
const NOTICE_OPEN_MS = 5000;
const NOTICE_OPEN_MAX_MS = 12_000;

function useClock() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(id);
  }, []);
  return now;
}

type Toast = { icon: "copy" | "image" | "shelf" | "convert" | "claude" | "timer"; text: string; id: number };

/** Brief activity shown in the compact pill (something copied / dropped). */
function useToast() {
  const [toast, setToast] = useState<Toast | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const show = (icon: Toast["icon"], text: string) => {
    window.clearTimeout(timer.current);
    setToast({ icon, text, id: Date.now() });
    timer.current = window.setTimeout(() => setToast(null), TOAST_MS);
  };
  return { toast, show };
}

/** System indicator (Caps Lock / volume / brightness), latest wins. */
function useHud() {
  const [hud, setHud] = useState<(Hud & { id: number }) | null>(null);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => {
    const un = listen<Hud>(HUD_EVENT, ({ payload }) => {
      window.clearTimeout(timer.current);
      setHud({ ...payload, id: Date.now() });
      const named = payload.kind === "bluetoothDevice" || payload.kind === "wifiNetwork";
      timer.current = window.setTimeout(() => setHud(null), named ? HUD_NAMED_MS : HUD_MS);
    });
    return () => void un.then((f) => f());
  }, []);
  return hud;
}

/** True after a quiet spell; any activity wakes Keby up. */
function useAsleep(activity: unknown): boolean {
  const [asleep, setAsleep] = useState(false);
  useEffect(() => {
    setAsleep(false);
    const id = window.setTimeout(() => setAsleep(true), SLEEP_AFTER_MS);
    return () => window.clearTimeout(id);
  }, [activity]);
  return asleep;
}

export function Island() {
  const { settings } = useSettings();
  return (
    <LangProvider value={settings?.language ?? "en"}>
      <IslandBody />
    </LangProvider>
  );
}

function IslandBody() {
  const t = useT();
  const locale = useLocale();
  const shelfState = useShelf();
  const { settings, update } = useSettings();
  const media = useMedia();
  const weather = useWeather();
  const { tint, pair } = useCoverTint(media.cover);
  const lyrics = useLyrics(media.now, !!settings?.lyricsEnabled && !!settings?.musicEnabled);
  const { toast, show } = useToast();
  const hud = useHud();
  const notify = useNotify();
  const claude = useClaude();
  const [showLyrics, setShowLyrics] = useShowLyrics();
  const [view, setView] = useState<View>("music");
  const [converting, setConverting] = useState(false);
  const [converted, setConverted] = useState<ConvertItem[]>([]);
  const convert = async (paths: string[]) => {
    const target = settings!.convertTarget;
    setView("convert");
    setConverting(true);
    show("convert", t("toast.converting", { n: paths.length }));
    // One row per dropped file shows its progress until the results replace them.
    const rows = toItems(paths.map((source) => ({ source, output: null, error: null }))).map((x) => ({ ...x, progress: 0 }));
    const ids = new Set(rows.map((x) => x.id));
    setConverted((list) => [...rows, ...list]);
    const done = (items: ConvertItem[]) => setConverted((list) => [...items, ...list.filter((x) => !ids.has(x.id))]);
    try {
      // Results wait in the notch (newest first) until saved or deleted there.
      const items = toItems(
        await convertApi.run(paths, target, ({ index, progress }) =>
          setConverted((list) => list.map((x) => (x.id === rows[index]?.id ? { ...x, progress } : x))),
        ),
      );
      done(items);
      const ready = items.filter((x) => x.pending);
      const name = ready[0]?.pending?.split(/[\/]/).pop() ?? "";
      if (!ready.length) show("convert", t("toast.convertFailed", { reason: items[0]?.error ?? "" }));
      else show("convert", ready.length === 1 ? t("toast.convertedOne", { name }) : t("toast.convertedMany", { n: ready.length }));
    } catch (e) {
      done(toItems(paths.map((source) => ({ source, output: null, error: String(e) }))));
      show("convert", t("toast.convertFailed", { reason: String(e) }));
    } finally {
      setConverting(false);
    }
  };
  // Auto-hide: at rest only a thin tab. A notification, indicator or toast brings the pill back until it's gone.
  const concealed = !!settings?.autoHide && !(hud || notify.current || toast || claude.requests[0]);
  const { layout, mode, shape, error, dropRight, send, peek, setDraggingOut } = useIsland((paths, right) => {
    // With the convert zone on, the right half converts and the left half shelves.
    if (settings?.convertEnabled && right) return void convert(paths);
    setView("shelf"); // a drop lands on the shelf
    shelfState.add(paths);
    const name = paths[0]?.split(/[\\/]/).pop() ?? "";
    show("shelf", paths.length === 1 ? t("toast.shelfOne", { name }) : t("toast.shelfMany", { n: paths.length }));
  }, concealed);
  // Quick paste (Settings > Shortcuts): the shortcut opens the clipboard, a second press closes it.
  const [quick, setQuick] = useState(false);
  const quickRef = useRef(quick);
  quickRef.current = quick;
  useEffect(() => {
    const un = listen("island://quick-paste", () => {
      if (quickRef.current) return send("escape");
      window.focus();
      setView("clipboard");
      setQuick(true);
      send("hoverEnter");
    });
    return () => void un.then((f) => f());
  }, [send]);
  // However it closed (Esc, paste, click elsewhere, cursor leaving), the keyboard goes back.
  useEffect(() => {
    if (quick && mode !== "expanded") {
      setQuick(false);
      clipboardApi.quickCancel().catch(() => {});
    }
  }, [quick, mode]);
  const now = useClock();
  // A finished timer opens the notch on its tab, like a notification, and says so in the pill.
  const timer = useTimer(now.getTime(), (phase) => {
    show("timer", t(DONE_LABEL[phase]));
    if (peek(NOTICE_OPEN_MS)) setView("timer");
  });
  // Task reminders: asked once a minute, and at startup to catch up on today.
  const hhmm = now.toTimeString().slice(0, 5);
  const today = iso(now);
  useEffect(() => {
    tasksApi.takeDue(today, hhmm).then((due) => {
      if (!due.length) return;
      chime();
      show("timer", due.length === 1 ? t("toast.taskDue", { title: due[0].title }) : t("toast.tasksDue", { n: due.length }));
      showToday();
      if (peek(NOTICE_OPEN_MAX_MS)) setView("calendar");
    }).catch((e) => console.error(e));
  }, [today, hhmm]);
  useLampEyes(settings?.uiVersion === "v2");
  // The panel widens for the full lyrics (Rust is told, so the hover area matches).
  const lyricsWide = mode === "expanded" && view === "music" && showLyrics && !!lyrics && !!media.now;
  useEffect(() => {
    setLyricsOpen(lyricsWide).catch(() => {});
  }, [lyricsWide]);
  // The Calendar tab gets its own bigger panel, the same way.
  const calendarOpen = mode === "expanded" && view === "calendar";
  useEffect(() => {
    setCalendarOpen(calendarOpen).catch(() => {});
  }, [calendarOpen]);
  const ask = claude.requests[0] ?? null;
  const asleep = useAsleep(`${mode}|${toast?.id ?? ""}|${hud?.id ?? ""}|${notify.current?.id ?? ""}|${ask?.id ?? ""}`);
  // A new Claude permission prompt opens the notch on the Claude tab, like a notification.
  useEffect(() => {
    if (ask && peek(NOTICE_OPEN_MAX_MS)) setView("claude");
  }, [ask?.id]);
  // A session that finishes its turn says so in the pill.
  const lastStates = useRef(new Map<string, string>());
  useEffect(() => {
    for (const s of claude.sessions) {
      if (lastStates.current.get(s.id) === "working" && s.state === "idle") show("claude", t("toast.claudeDone", { project: baseName(s.cwd) }));
    }
    lastStates.current = new Map(claude.sessions.map((s) => [s.id, s.state]));
  }, [claude]);
  // A new notification opens the notch on the Notifications tab for a few seconds
  // (only from compact: an open panel isn't switched away from what you're reading).
  const [focusNotice, setFocusNotice] = useState<Notice | null>(null);
  useEffect(() => {
    const n = notify.current;
    // Longer messages get more reading time (hovering keeps it open anyway).
    const ms = n ? Math.min(NOTICE_OPEN_MAX_MS, NOTICE_OPEN_MS + n.body.length * 40) : 0;
    if (n && peek(ms)) {
      setView("notify");
      setFocusNotice(n);
    }
  }, [notify.current?.id]);
  // Closing the panel ends the detail view; next time the tab shows the list.
  useEffect(() => {
    if (mode === "compact") setFocusNotice(null);
  }, [mode]);

  useEffect(() => {
    const un = listen<{ version: string }>(UPDATE_EVENT, ({ payload }) => show("copy", t("toast.update", payload)));
    return () => void un.then((f) => f());
  }, [t]);

  useEffect(() => {
    const un = listen<Captured>(CLIPBOARD_EVENT, ({ payload }) => {
      if (!payload) return;
      if (payload.kind === "image") show("image", t("toast.copiedImage", { size: payload.preview }));
      else show("copy", payload.preview || t("toast.copied"));
    });
    return () => void un.then((f) => f());
  }, [t]);

  if (!layout || !settings) return null;

  const size = calendarOpen ? layout.calendar : lyricsWide ? { ...layout.expanded, width: layout.expanded.width + layout.lyrics } : layout[shape];
  const floating = settings.notchStyle === "floating";
  const v2 = settings.uiVersion === "v2";
  const colorOpts = {
    theme: settings.theme,
    preset: settings.colorPreset,
    custom: settings.colorCustom,
    followMusic: settings.colorFollowMusic && !!media.now?.playing,
    cover: pair,
  };
  const colors = v2 ? lampGround(colorOpts) : islandColors(colorOpts);
  // V2: the lamp's light is the song while it plays, otherwise the chosen preset.
  const lamp = colorOpts.followMusic ? lampLift(tint) : lampTint(settings.colorPreset, settings.colorCustom);
  const lit = v2 ? tintForTheme(lamp, settings.theme) : tint;
  const kebyHome = v2 && settings.mascotEnabled && view === "music" && !lyricsWide && !!media.now && settings.musicEnabled;
  const time = now.toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
  // A paused track hands the pill back to Keby; the Music view still shows it.
  const playing = settings.musicEnabled && media.now?.playing;
  const report = settings.weatherEnabled ? weather.view?.report : null;
  const lyricsOn = settings.lyricsEnabled && settings.musicEnabled;
  const problem = settings.weatherEnabled ? weather.view?.problem : null;
  const weatherFailed = settings.weatherEnabled && (!!weather.error || (!!problem && problem.kind !== "disabled"));
  const mood = pickMood({
    mode,
    hud: !!hud,
    toast: !!toast || !!notify.current,
    playing: !!playing,
    error: !!error || weatherFailed || (lyricsOn && lyrics?.status === "error"),
    loading: converting || claude.sessions.some((s) => s.state === "working") || (settings.weatherEnabled && !report && !weatherFailed) || (lyricsOn && !!playing && lyrics?.status === "loading"),
    asleep,
  });
  const mascot = settings.mascotEnabled;

  let compact: ReactNode;
  if (hud) {
    compact = <HudView key={hud.id} hud={hud} mascot={mascot} />;
  } else if (ask) {
    compact = <ClaudePill key={ask.id} req={ask} more={claude.requests.length - 1} />;
  } else if (notify.current) {
    compact = <NoticePill key={notify.current.id} n={notify.current} hideBody={settings.notifyHideBody} />;
  } else if (toast) {
    compact = (
      <div key={toast.id} className="island-content flex h-full items-center gap-2.5 px-4 text-[13px]">
        {mascot ? <KebyBadge mood="yay" size={24} /> : <ToastIcon icon={toast.icon} />}
        <span className="min-w-0 flex-1 truncate">{toast.text}</span>
      </div>
    );
  } else if (timer.state?.endsAt) {
    // Ahead of the song: a running countdown is what you opened it to watch. Music stays one hover away.
    compact = (
      <div className="island-content flex h-full items-center gap-2.5 px-4 text-[13px]">
        {mascot ? <KebyBadge mood="idle" size={24} /> : <ToastIcon icon="timer" />}
        <span className="min-w-0 flex-1 truncate opacity-75">{t(PHASE_LABEL[timer.state.phase])}</span>
        <span role="timer" className="shrink-0 text-sm font-medium tabular-nums">{clock(left(timer.state, now.getTime()))}</span>
      </div>
    );
  } else if (playing) {
    compact = <CompactNowPlaying now={media.now!} cover={media.cover} lyrics={lyrics} />;
  } else {
    const d = report && describe(report.current.code);
    const date = now.toLocaleDateString(locale, { weekday: "short", day: "numeric", month: "short", year: "numeric" });
    compact = (
      <div className="idle-row island-content flex h-full items-center justify-between gap-3 px-4 text-sm">
        {mascot ? <WanderingKeby mood={mood} /> : <span className="flex-1" />}
        {report && d ? (
          <span className="idle-weather flex shrink-0 items-center gap-1.5 opacity-80" title={t(d.label)}>
            <WeatherIcon sky={d.sky} isDay={report.current.isDay} className="size-4" />
            <span className="tabular-nums">{temp(report.current.tempC, settings.weatherUnit, true)}</span>
          </span>
        ) : mascot && mood === "oops" ? null : (
          // Keby "oops" stands in for the red dot when the mascot is on.
          <span className={`size-2 shrink-0 rounded-full ${error ? "bg-red-500" : "bg-[rgb(var(--tint))]"}`} />
        )}
        <span className="min-w-0 truncate opacity-75" title={now.toLocaleDateString(locale, { dateStyle: "full" })}>{date}</span>
        <span className="shrink-0 font-medium tabular-nums">{time}</span>
      </div>
    );
  }

  return (
    <MascotProvider value={mascot}>
    <V2Provider value={v2}>
      <div
        className="contents"
        data-ui={v2 ? "v2" : undefined}
        data-theme={v2 ? settings.theme : undefined}
        style={{
          ["--tint" as string]: lit,
          ...(v2 && { ["--lamp" as string]: lamp }),
          // The light comes from wherever Keby sits.
          ...(v2 && (mode === "compact"
            ? { ["--sx" as string]: playing && !hud && !ask && !notify.current && !toast && !timer.state?.endsAt ? "calc(100% - 34px)" : "34px", ["--sy" as string]: "22px", ["--spill-w" as string]: "110px", ["--spill-h" as string]: "60px" }
            : kebyHome
              ? { ["--sx" as string]: "calc(100% - 44px)", ["--sy" as string]: "40px" }
              // Keby sits at the end of the nav row: the light comes in from that corner.
              : { ["--sx" as string]: "calc(100% - 36px)", ["--sy" as string]: "24px", ["--spill-w" as string]: "300px", ["--spill-h" as string]: "210px" })),
        }}
      >
        <IslandShape
          width={size.width}
          height={size.height}
          radius={mode === "compact" ? size.height / 2 : settings.radius}
          ear={layout.ear}
          theme={settings.theme}
          colors={colors}
          opacity={settings.opacity}
          animate={settings.animations}
          floating={floating}
          top={layout.top}
          glass={settings.glass}
          glassTint={settings.glassTint}
          bare={shape === "hidden"}
          className={`island-shadow ${settings.animations ? "island-in" : ""}`}
        >
          <div
            role="button"
            tabIndex={0}
            aria-expanded={mode === "expanded"}
            aria-label={t("island.label")}
            onKeyDown={(e) => e.key === "Enter" && mode === "compact" && send("toggle")}
            // Laid out once at the target size and centred: only the shell animates, so the morph
            // never re-lays-out the content (and text never squashes) while the size changes.
            style={{ position: "absolute", top: 0, left: "50%", width: size.width, height: size.height, marginLeft: -size.width / 2 }}
            className={`select-none cursor-default outline-none ${settings.animations ? "" : "no-motion"}`}
          >
            {mode === "compact" && <div className={`compact-wrap size-full ${shape === "hidden" ? "compact-conceal" : ""}`}>{compact}</div>}

            {mode === "drop" && (
              settings.convertEnabled ? (
                // Two zones: drop on the left half to shelve, the right half to convert.
                <div className="island-content grid h-full grid-cols-2 gap-2 p-2">
                  {[false, true].map((right) => (
                    <div
                      key={String(right)}
                      className={`flex min-w-0 flex-col items-center justify-center gap-1 rounded-2xl border-2 border-dashed px-2 text-center transition-colors ${
                        dropRight === right ? "border-[rgb(var(--tint))] bg-[rgb(var(--tint)/0.15)]" : "border-current/15 opacity-60"
                      }`}
                    >
                      {mascot && !right ? <KebyBadge mood="nom" size={28} /> : <ToastIcon icon={right ? "convert" : "shelf"} />}
                      <span className="max-w-full truncate text-sm font-medium">
                        {right ? t("island.drop.convertTitle", { f: settings.convertTarget.toUpperCase() }) : t("island.drop.shelfTitle")}
                      </span>
                      <span className="line-clamp-2 text-[11px] opacity-60">{right ? t("island.drop.convertHint") : t("island.drop.hint")}</span>
                    </div>
                  ))}
                </div>
              ) : (
                <div className="island-content flex h-full flex-col items-center justify-center gap-1 rounded-[inherit] border-2 border-dashed border-[rgb(var(--tint)/0.5)]">
                  {mascot ? <KebyBadge mood="nom" size={32} /> : <ToastIcon icon="shelf" />}
                  <span className="text-base font-medium">{t("island.drop.title")}</span>
                  <span className="text-xs opacity-50">{t("island.drop.hint")}</span>
                </div>
              )
            )}

            {mode === "expanded" && (
              <div className="island-content relative flex h-full flex-col gap-2 px-4 pb-4 pt-2.5">
                <Rail
                  view={view}
                  onSelect={(v) => (setFocusNotice(null), setView(v))}
                  onSettings={() => settingsApi.open()}
                  head={v2 && settings.mascotEnabled && !kebyHome ? <span className="lamp-rail" aria-hidden><KebyLamp mood={mood} size={26} /></span> : undefined}
                />
                {kebyHome && <span className="lamp-home" aria-hidden><KebyLamp mood={mood} size={64} /></span>}
                <div key={view} className="island-content flex min-h-0 flex-1 flex-col gap-2" role="tabpanel">
                  {error && <p className="text-xs text-red-400">{t("island.error", { error })}</p>}
                  <div className="min-h-0 flex-1">
                    {view === "music" ? (
                      <Music media={media} enabled={settings.musicEnabled} lyrics={lyrics} showLyrics={showLyrics} onShowLyrics={setShowLyrics} lyricsWidth={layout.lyrics} />
                    ) : view === "shelf" ? (
                      <Shelf {...shelfState} onDragOut={setDraggingOut} />
                    ) : view === "clipboard" ? (
                      <Clipboard enabled={settings.clipboardEnabled} onDragOut={setDraggingOut} quick={quick} />
                    ) : view === "notify" ? (
                      <Notifications status={notify.status} items={notify.items} settings={settings} update={update} onDismiss={notify.dismiss} onOpen={notify.open} onClear={notify.clear} focus={focusNotice} onUnfocus={() => setFocusNotice(null)} />
                    ) : view === "calendar" ? (
                      <Calendar />
                    ) : view === "convert" ? (
                      <Convert enabled={settings.convertEnabled} target={settings.convertTarget} onChange={update} busy={converting} items={converted} setItems={setConverted} onSaved={(p) => shelfState.add([p])} />
                    ) : view === "claude" ? (
                      <Claude state={claude} />
                    ) : view === "timer" ? (
                      <Timer timer={timer} now={now.getTime()} />
                    ) : (
                      <Weather view={weather.view} unit={settings.weatherUnit} onRefresh={weather.refresh} />
                    )}
                  </div>
                </div>
              </div>
            )}
          </div>
        </IslandShape>
      </div>
    </V2Provider>
    </MascotProvider>
  );
}

function ToastIcon({ icon }: { icon: Toast["icon"] }) {
  return (
    <span className="grid size-6 shrink-0 place-items-center rounded-full bg-[rgb(var(--tint)/0.2)] text-[rgb(var(--tint))]" aria-hidden>
      <svg viewBox="0 0 24 24" className="size-3.5" fill="none" stroke="currentColor" strokeWidth={2.2} strokeLinecap="round" strokeLinejoin="round">
        {icon === "claude" ? (
          <path d="M12 3.5 13.6 9a2 2 0 0 0 1.4 1.4l5.5 1.6-5.5 1.6a2 2 0 0 0-1.4 1.4L12 20.5 10.4 15A2 2 0 0 0 9 13.6L3.5 12 9 10.4A2 2 0 0 0 10.4 9z" />
        ) : icon === "timer" ? (
          <path d="M12 8.5v4l2.5 1.5M19.5 12.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 0 1 15 0zM9.5 2.5h5" />
        ) : icon === "shelf" ? (
          <path d="M12 4v11m0 0-4-4m4 4 4-4M5 20h14" />
        ) : icon === "convert" ? (
          <path d="M4 9h13l-3.5-3.5M20 15H7l3.5 3.5" />
        ) : icon === "image" ? (
          <>
            <rect x="4" y="5" width="16" height="14" rx="2" />
            <path d="m4 16 4.5-4.5 4 4L15 13l5 5" />
          </>
        ) : (
          <path d="m5 12.5 4.5 4.5L19 7.5" />
        )}
      </svg>
    </span>
  );
}

function HudView({ hud, mascot }: { hud: Hud; mascot: boolean }) {
  const t = useT();
  // Keby joins the on/off and named indicators; the level bars need the width.
  const keby = mascot && <KebyBadge mood="whoa" size={20} />;
  if (hud.kind === "bluetoothPower" || hud.kind === "wifiPower") {
    const bt = hud.kind === "bluetoothPower";
    return (
      <div className="island-content flex h-full items-center gap-2.5 px-4 text-[13px]" role="status">
        {keby}
        <HudIcon kind={bt ? "bluetooth" : hud.on ? "wifi" : "wifiOff"} active={hud.on} />
        <span className="flex-1 font-medium">{bt ? (hud.on ? t("hud.btOn") : t("hud.btOff")) : hud.on ? t("hud.wifiOn") : t("hud.wifiOff")}</span>
        <span className={`size-2 rounded-full ${hud.on ? "bg-[rgb(var(--tint))]" : "bg-current/25"}`} aria-hidden />
      </div>
    );
  }
  if (hud.kind === "bluetoothDevice" || hud.kind === "wifiNetwork") {
    const bt = hud.kind === "bluetoothDevice";
    const title = bt
      ? hud.name
      : hud.connected
        ? hud.ssid ? t("hud.wifiConnectedTo", { ssid: hud.ssid }) : t("hud.wifiConnected")
        : t("hud.wifiDisconnected");
    return (
      <div className="island-content flex h-full items-center gap-2.5 px-4 text-[13px]" role="status">
        {keby}
        <HudIcon kind={bt ? "bluetooth" : hud.connected ? "wifi" : "wifiOff"} active={hud.connected} />
        <span className="min-w-0 flex-1 truncate font-medium" title={title}>{title}</span>
        {bt && <span className="shrink-0 text-xs opacity-60">{hud.connected ? t("hud.btConnected") : t("hud.btDisconnected")}</span>}
      </div>
    );
  }
  if (hud.kind === "capsLock") {
    return (
      <div className="island-content flex h-full items-center gap-2.5 px-4 text-[13px]">
        {keby}
        <HudIcon kind="caps" active={hud.on} />
        <span className="flex-1 font-medium">{hud.on ? t("hud.capsOn") : t("hud.capsOff")}</span>
        <span className={`size-2 rounded-full ${hud.on ? "bg-[rgb(var(--tint))]" : "bg-current/25"}`} aria-hidden />
      </div>
    );
  }
  const level = hud.kind === "volume" ? (hud.muted ? 0 : hud.level) : hud.level / 100;
  const label = hud.kind === "volume" ? (hud.muted ? t("hud.muted") : t("hud.volume")) : t("hud.brightness");
  return (
    <div className="island-content flex h-full items-center gap-2.5 px-4 text-xs" role="status" aria-label={`${label} ${Math.round(level * 100)}%`}>
      <HudIcon kind={hud.kind === "volume" ? (hud.muted || level === 0 ? "mute" : "volume") : "sun"} active />
      <span className="hud-bar"><i style={{ width: `${level * 100}%` }} /></span>
      <span className="w-8 text-right tabular-nums opacity-70">{Math.round(level * 100)}</span>
    </div>
  );
}

function HudIcon({ kind, active }: { kind: "caps" | "volume" | "mute" | "sun" | "bluetooth" | "wifi" | "wifiOff"; active: boolean }) {
  return (
    <span className={`grid size-6 shrink-0 place-items-center rounded-full ${active ? "bg-[rgb(var(--tint)/0.2)] text-[rgb(var(--tint))]" : "bg-current/10"}`} aria-hidden>
      <svg viewBox="0 0 24 24" className="size-3.5" fill="none" stroke="currentColor" strokeWidth={2.2} strokeLinecap="round" strokeLinejoin="round">
        {kind === "bluetooth" ? (
          <path d="m7 7 10 10-5 4V3l5 4L7 17" />
        ) : kind === "wifi" || kind === "wifiOff" ? (
          <>
            <path d="M2 9a15 15 0 0 1 20 0M5 12.5a10 10 0 0 1 14 0M8.5 16a5 5 0 0 1 7 0" />
            <path d="M12 19.5h.01" />
            {kind === "wifiOff" && <path d="M3 3l18 18" />}
          </>
        ) : kind === "caps" ? (
          <>
            <path d="M12 4 5 11h4v5h6v-5h4z" />
            <path d="M9 20h6" />
          </>
        ) : kind === "sun" ? (
          <>
            <circle cx="12" cy="12" r="3.5" />
            <path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6 7 7M17 17l1.4 1.4M5.6 18.4 7 17M17 7l1.4-1.4" />
          </>
        ) : (
          <>
            <path d="M11 5 6 9H3v6h3l5 4z" fill="currentColor" />
            {kind === "mute" ? <path d="M16 9l5 6M21 9l-5 6" /> : <path d="M15.5 9.5a3.5 3.5 0 0 1 0 5M18.5 7a7 7 0 0 1 0 10" />}
          </>
        )}
      </svg>
    </span>
  );
}

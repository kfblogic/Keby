import { useEffect, useMemo, useState, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { claudeApi, clipboardApi, updateApi, lyricsApi, settingsApi, weatherApi, type Place, type Scale, type Settings, type SettingsLimits } from "../lib/ipc";
import { LangProvider, useT, type Key, type T } from "../lib/i18n";
import { useWeather } from "../lib/useWeather";
import { explain, updatedAgo } from "../lib/weather";
import { useSettings } from "../lib/useSettings";
import { useMedia } from "../lib/useMedia";
import { version } from "../../package.json";
import { Keys, PresetTiles, Row, Segmented, ShortcutRecorder, SliderRow, Switch, ThemeTiles } from "./controls";
import { icons } from "./icons";
import { Stage } from "./Stage";
import "./settings.css";
import { KebyLamp } from "../v2/KebyLamp";
import { lampTint } from "../v2/lamp";

type PaneId = "appearance" | "behavior" | "shortcuts" | "music" | "weather" | "clipboard" | "lyrics" | "claude" | "about";
// Keywords stay English-and-Indonesian so search works in either language.
type Pane = { id: PaneId; color: string; keywords: string };

const GROUPS: { title: Key; panes: Pane[] }[] = [
  {
    title: "set.group.island",
    panes: [
      { id: "appearance", color: "#8e5cf7", keywords: "version v1 v2 versi tampilan look size scale auto radius corner opacity theme dark light preview colour color gradient preset position monitor screen left right notch floating glass liquid tint ukuran skala sudut tema gelap terang warna gradien posisi layar kiri kanan melayang kaca" },
      { id: "behavior", color: "#ff9f0a", keywords: "animation motion startup windows login language bahasa indonesia english animasi caps lock volume brightness kecerahan indikator hud mascot maskot keby" },
      { id: "shortcuts", color: "#8e8e93", keywords: "keyboard hotkey global key esc hover pintasan tombol" },
    ],
  },
  {
    title: "set.group.features",
    panes: [
      { id: "music", color: "#ff375f", keywords: "spotify now playing media next previous song cover player volume musik lagu" },
      { id: "weather", color: "#0a84ff", keywords: "forecast temperature celsius fahrenheit location city gps automatic cuaca lokasi kota suhu" },
      { id: "clipboard", color: "#30b0c7", keywords: "history copy paste text image privacy pin clear password riwayat salin gambar privasi" },
      { id: "lyrics", color: "#5e5ce6", keywords: "song words provider lrclib lrc karaoke lirik lagu" },
      { id: "claude", color: "#d97757", keywords: "claude code session hooks permission terminal status sesi izin" },
    ],
  },
  { title: "set.group.keby", panes: [{ id: "about", color: "#636366", keywords: "version data reset defaults versi atur ulang" }] },
];
const title = (t: T, id: PaneId) => t(`set.pane.${id}` as Key);

const px = (v: number) => `${Math.round(v)} px`;
const SCALES: Scale[] = ["auto", "100", "115", "130", "150"];
const pct = (v: number) => `${Math.round(v * 100)}%`;

export function SettingsApp() {
  const state = useSettings();
  return (
    <LangProvider value={state.settings?.language ?? "en"}>
      <SettingsWindow {...state} />
    </LangProvider>
  );
}

function SettingsWindow({ settings, error, update, reset }: ReturnType<typeof useSettings>) {
  const t = useT();
  const [limits, setLimits] = useState<SettingsLimits | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [pane, setPane] = useState<PaneId>("appearance");
  const [query, setQuery] = useState("");
  const [preview, setPreview] = useState<"compact" | "expanded">("compact");
  const [focused, setFocused] = useState(true);

  useEffect(() => {
    settingsApi.limits().then(setLimits, (e) => setLoadError(String(e)));
    const un = getCurrentWindow().onFocusChanged(({ payload }) => setFocused(payload));
    return () => void un.then((f) => f());
  }, []);

  const v2 = settings?.uiVersion === "v2";
  const q = query.trim().toLowerCase();
  const groups = useMemo(
    () =>
      GROUPS.map((g) => ({
        ...g,
        panes: g.panes.filter((p) => !q || `${title(t, p.id)} ${p.keywords}`.toLowerCase().includes(q)),
      })).filter((g) => g.panes.length),
    [q, t],
  );

  return (
    <main
      className="settings"
      data-focused={focused}
      data-ui={v2 ? "v2" : undefined}
      style={v2 ? { ["--tint" as string]: lampTint(settings.colorPreset, settings.colorCustom) } : undefined}
    >
      <aside className="sidebar">
        <div className="sidebar-top" data-tauri-drag-region>
          <WindowLights />
          {v2 && <span className="brand" data-tauri-drag-region><KebyLamp mood="idle" size={38} />Keby</span>}
        </div>
        <div className="search">
          {icons.search}
          <input
            type="search"
            placeholder={t("set.search")}
            aria-label={t("set.searchLabel")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && groups[0]) setPane(groups[0].panes[0].id);
              if (e.key === "Escape") setQuery("");
            }}
          />
        </div>
        <nav className="nav" aria-label={t("set.nav")}>
          {groups.length === 0 && <p className="nav-empty">{t("set.noMatch", { q: query })}</p>}
          {groups.map((g) => (
            <div key={g.title}>
              <div className="nav-group">{t(g.title)}</div>
              {g.panes.map((p) => (
                <button key={p.id} className="nav-item" aria-current={pane === p.id ? "page" : undefined} onClick={() => setPane(p.id)}>
                  <span className="tile" style={{ background: p.color }}>{icons[p.id]}</span>
                  {title(t, p.id)}
                </button>
              ))}
            </div>
          ))}
        </nav>
      </aside>

      <section className="pane" aria-labelledby="pane-title">
        <header className="pane-head" data-tauri-drag-region>
          <h1 id="pane-title" data-tauri-drag-region>{title(t, pane)}</h1>
        </header>
        <div className="pane-body">
          <div className="pane-inner">
            {loadError ? (
              <div className="card">
                <Row label={t("set.loadFailed")} hint={loadError}>
                  <button className="btn" onClick={() => location.reload()}>{t("set.tryAgain")}</button>
                </Row>
              </div>
            ) : !settings || !limits ? (
              <p className="row-hint" aria-busy="true">{t("set.loading")}</p>
            ) : (
              <>
                {error && <p className="row-error" role="alert">{t("set.applyFailed", { error })}</p>}
                <PaneContent
                  id={pane}
                  s={settings}
                  limits={limits}
                  preview={preview}
                  setPreview={setPreview}
                  set={(k, v) => update({ [k]: v } as Partial<Settings>)}
                  reset={reset}
                />
              </>
            )}
          </div>
        </div>
      </section>
    </main>
  );
}

function WindowLights() {
  const t = useT();
  const w = getCurrentWindow();
  return (
    <div className="lights">
      <button className="light close" aria-label={t("set.close")} onClick={() => w.close()}>{icons.close}</button>
      <button className="light min" aria-label={t("set.minimize")} onClick={() => w.minimize()}>{icons.minimize}</button>
      <button className="light max" aria-label={t("set.zoom")} onClick={() => w.toggleMaximize()}>{icons.maximize}</button>
    </div>
  );
}

const Card = ({ title, children }: { title?: string; children: ReactNode }) => (
  <>
    {title && <h2 className="card-title">{title}</h2>}
    <div className="card">{children}</div>
  </>
);

type ContentProps = {
  id: PaneId;
  s: Settings;
  limits: SettingsLimits;
  preview: "compact" | "expanded";
  setPreview: (p: "compact" | "expanded") => void;
  set: <K extends keyof Settings>(k: K, v: Settings[K]) => void;
  reset: () => Promise<void>;
};

function PositionCard({ s, set }: Pick<ContentProps, "s" | "set">) {
  const t = useT();
  const [monitors, setMonitors] = useState<string[]>([]);
  useEffect(() => void settingsApi.monitors().then(setMonitors, () => {}), []);
  const side = (v: number) =>
    Math.abs(v) < 0.005 ? t("set.offsetCenter") : t(v < 0 ? "set.offsetLeft" : "set.offsetRight", { n: Math.round(Math.abs(v) * 100) });
  return (
    <Card title={t("set.position")}>
      {monitors.length > 1 && (
        <Row label={t("set.monitor")} hint={t("set.monitorHint")}>
          <Segmented
            label={t("set.monitor")}
            value={s.monitor}
            options={[{ value: "", label: t("set.monitorPrimary") }, ...monitors.map((m, i) => ({ value: m, label: t("set.monitorN", { n: i + 1 }) }))]}
            onChange={(v) => set("monitor", v)}
          />
        </Row>
      )}
      <SliderRow label={t("set.offset")} value={s.positionOffset} min={-1} max={1} step={0.01} format={side} onChange={(v) => set("positionOffset", Math.abs(v) < 0.03 ? 0 : v)} />
    </Card>
  );
}

function PaneContent({ id, s, limits, preview, setPreview, set, reset }: ContentProps) {
  const t = useT();
  const compact = () => setPreview("compact");
  const expanded = () => setPreview("expanded");

  switch (id) {
    case "appearance":
      return (
        <>
          <Card>
            <Row label={t("set.uiVersion")} hint={t("set.uiVersionHint")}>
              <Segmented label={t("set.uiVersion")} value={s.uiVersion} options={[{ value: "v1", label: "V1" }, { value: "v2", label: "V2" }]} onChange={(v) => set("uiVersion", v)} />
            </Row>
            <Row label={t("set.autoHide")} hint={t("set.autoHideHint")}>
              <Switch label={t("set.autoHide")} checked={s.autoHide} onChange={(v) => set("autoHide", v)} />
            </Row>
          </Card>
          <Stage settings={s} expanded={preview === "expanded"} />
          <Card title={t("set.shape")}>
            <Row label={t("set.size")} hint={t("set.sizeHint")}>
              <Segmented label={t("set.size")} value={s.scale} options={SCALES.map((v) => ({ value: v, label: v === "auto" ? t("set.sizeAuto") : `${v}%` }))} onChange={(v) => set("scale", v)} />
            </Row>
            <Row label={t("set.style")} hint={t("set.styleHint")}>
              <Segmented label={t("set.style")} value={s.notchStyle} options={[{ value: "notch", label: t("set.styleNotch") }, { value: "floating", label: t("set.styleFloating") }]} onChange={(v) => set("notchStyle", v)} />
            </Row>
            <SliderRow label={t("set.radius")} value={s.radius} min={limits.radius[0]} max={limits.radius[1]} format={px} onEngage={expanded} onChange={(v) => set("radius", v)} />
          </Card>
          <PositionCard s={s} set={set} />
          <Card title={t("set.color")}>
            <div className="slider-row">
              <div className="row-label">{t("set.presets")}</div>
              <PresetTiles value={s.colorPreset} theme={s.theme} custom={s.colorCustom} onChange={(v) => set("colorPreset", v)} />
            </div>
            {s.colorPreset === "custom" && (
              <Row label={t("set.customColors")} hint={t("set.customColorsHint")}>
                <span className="flex gap-2">
                  {([0, 1] as const).map((k) => (
                    <input
                      key={k}
                      type="color"
                      className="color-input"
                      aria-label={t(k ? "set.customEnd" : "set.customStart")}
                      value={s.colorCustom[k]}
                      onChange={(e) => set("colorCustom", (k ? [s.colorCustom[0], e.target.value] : [e.target.value, s.colorCustom[1]]) as [string, string])}
                    />
                  ))}
                </span>
              </Row>
            )}
            <Row label={t("set.followMusic")} hint={t("set.followMusicHint")}>
              <Switch label={t("set.followMusic")} checked={s.colorFollowMusic} onChange={(v) => set("colorFollowMusic", v)} />
            </Row>
          </Card>
          <Card title={t("set.look")}>
            <Row label={t("set.glass")} hint={t("set.glassHint")}>
              <Switch label={t("set.glass")} checked={s.glass} onChange={(v) => set("glass", v)} />
            </Row>
            {s.glass && (
              <SliderRow label={t("set.glassTint")} value={s.glassTint} min={limits.glassTint[0]} max={limits.glassTint[1]} step={0.01} format={pct} onEngage={compact} onChange={(v) => set("glassTint", v)} />
            )}
            <SliderRow label={t("set.opacity")} value={s.opacity} min={limits.opacity[0]} max={limits.opacity[1]} step={0.01} format={pct} onEngage={compact} onChange={(v) => set("opacity", v)} />
            <div className="slider-row">
              <div className="row-label">{t("set.islandColor")}</div>
              <ThemeTiles value={s.theme} onChange={(v) => set("theme", v)} />
            </div>
          </Card>
        </>
      );

    case "behavior":
      return (
        <>
          <Card title={t("set.language")}>
            <Row label={t("set.language")} hint={t("set.languageHint")}>
              <Segmented
                label={t("set.language")}
                value={s.language}
                options={[{ value: "en", label: "English" }, { value: "id", label: "Bahasa Indonesia" }]}
                onChange={(v) => set("language", v)}
              />
            </Row>
          </Card>
          <Card title={t("set.motion")}>
            <Row label={t("set.animations")} hint={t("set.animationsHint")}>
              <Switch label={t("set.animations")} checked={s.animations} onChange={(v) => set("animations", v)} />
            </Row>
          </Card>
          <Card title={t("set.indicators")}>
            <Row label={t("set.hud")} hint={t("set.hudHint")}>
              <Switch label={t("set.hud")} checked={s.hudEnabled} onChange={(v) => set("hudEnabled", v)} />
            </Row>
            <Row label={t("set.notify")} hint={t("set.notifyHint")}>
              <Switch label={t("set.notify")} checked={s.notifyEnabled} onChange={(v) => set("notifyEnabled", v)} />
            </Row>
            <Row label={t("notify.hideBody")}>
              <Switch label={t("notify.hideBody")} checked={s.notifyHideBody} onChange={(v) => set("notifyHideBody", v)} />
            </Row>
            <Row label={t("set.mascot")} hint={t("set.mascotHint")}>
              <Switch label={t("set.mascot")} checked={s.mascotEnabled} onChange={(v) => set("mascotEnabled", v)} />
            </Row>
          </Card>
          <Card title={t("set.startup")}>
            <Row label={t("set.startWithWindows")} hint={t("set.startWithWindowsHint")}>
              <Switch label={t("set.startWithWindows")} checked={s.launchAtStartup} onChange={(v) => set("launchAtStartup", v)} />
            </Row>
          </Card>
        </>
      );

    case "shortcuts":
      return (
        <>
          <Card title={t("set.global")}>
            <Row label={t("set.toggleShortcut")} hint={t("set.toggleShortcutHint")}>
              <ShortcutRecorder value={s.shortcut} onChange={(v) => set("shortcut", v)} />
            </Row>
            <Row label={t("set.quickPaste")} hint={t("set.quickPasteHint")}>
              <ShortcutRecorder value={s.quickPasteShortcut} onChange={(v) => set("quickPasteShortcut", v)} />
            </Row>
          </Card>
          <Card title={t("set.onIsland")}>
            <Row label={t("set.open")} hint={t("set.openHint")}><span className="value">{t("set.hover")}</span></Row>
            <Row label={t("set.closeIsland")} hint={t("set.closeHint")}><Keys shortcut="Esc" /></Row>
            <Row label={t("set.dragOut")} hint={t("set.dragOutHint")}><span className="value">{t("set.drag")}</span></Row>
          </Card>
        </>
      );

    case "music":
      return (
        <>
          <Card>
            <Row label={t("set.showNowPlaying")} hint={t("set.showNowPlayingHint")}>
              <Switch label={t("set.showNowPlaying")} checked={s.musicEnabled} onChange={(v) => set("musicEnabled", v)} />
            </Row>
            {s.musicEnabled && <DetectedPlayer />}
          </Card>
          <Card title={t("set.howItWorks")}>
            <Row label={t("set.mediaSource")} hint={t("set.mediaSourceHint")} />
          </Card>
        </>
      );

    case "weather":
      return (
        <>
          <Card>
            <Row label={t("set.showWeather")} hint={t("set.showWeatherHint")}>
              <Switch label={t("set.showWeather")} checked={s.weatherEnabled} onChange={(v) => set("weatherEnabled", v)} />
            </Row>
          </Card>
          {s.weatherEnabled && (
            <>
              <Card title={t("set.location")}>
                <Row label={t("set.autoLocation")} hint={t("set.autoLocationHint")}>
                  <Switch label={t("set.autoLocation")} checked={s.weatherAutoLocation} onChange={(v) => set("weatherAutoLocation", v)} />
                </Row>
                {s.weatherAutoLocation ? <DetectedPlace /> : <CitySearch place={s.weatherPlace} onPick={(p) => set("weatherPlace", p)} />}
              </Card>
              <Card title={t("set.units")}>
                <Row label={t("set.temperature")}>
                  <Segmented label={t("set.temperature")} value={s.weatherUnit} options={[{ value: "c", label: "°C" }, { value: "f", label: "°F" }]} onChange={(v) => set("weatherUnit", v)} />
                </Row>
              </Card>
              <Card>
                <RefreshRow />
                <Row label={t("set.sources")} hint={t("set.sourcesHint")} />
              </Card>
            </>
          )}
        </>
      );

    case "clipboard":
      return (
        <>
          <Card>
            <Row label={t("set.clipHistory")} hint={t("set.clipHistoryHint")}>
              <Switch label={t("set.clipHistory")} checked={s.clipboardEnabled} onChange={(v) => set("clipboardEnabled", v)} />
            </Row>
            <Row label={t("set.clipImages")} hint={t("set.clipImagesHint")}>
              <Switch label={t("set.clipImages")} checked={s.clipboardImages} onChange={(v) => set("clipboardImages", v)} />
            </Row>
            <SliderRow
              label={t("set.keep")}
              value={s.clipboardMaxItems}
              min={limits.clipboardMaxItems[0]}
              max={limits.clipboardMaxItems[1]}
              step={10}
              format={(v) => t("set.items", { n: v })}
              onChange={(v) => set("clipboardMaxItems", v)}
            />
          </Card>
          <Card title={t("set.privacy")}>
            <Row label={t("set.private")} hint={t("set.privateHint")} />
            <ClearClipboardRow />
          </Card>
        </>
      );

    case "claude":
      return <ClaudePane />;

    case "lyrics":
      return (
        <>
          <Card>
            <Row label={t("set.lyrics")} hint={t("set.lyricsHint")}>
              <Switch label={t("set.lyrics")} checked={s.lyricsEnabled} onChange={(v) => set("lyricsEnabled", v)} />
            </Row>
          </Card>
          <Card title={t("set.lyricsSource")}>
            <Row label="LRCLIB" hint={t("set.lyricsSourceHint")} />
            <Row label={t("set.lyricsFolder")} hint={t("set.lyricsFolderHint")}>
              <button className="btn" onClick={() => lyricsApi.openFolder()}>{t("set.openFolder")}</button>
            </Row>
          </Card>
        </>
      );

    case "about":
      return (
        <>
          <Card>
            <Row label="Keby Island"><span className="value mono">{version}</span></Row>
            <UpdateRow />
            <Row label={t("set.yourData")} hint={t("set.yourDataHint")} />
          </Card>
          <Card>
            <ResetRow onReset={reset} />
          </Card>
        </>
      );
  }
}

function useArmed() {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    if (!armed) return;
    const id = setTimeout(() => setArmed(false), 4000);
    return () => clearTimeout(id);
  }, [armed]);
  return [armed, setArmed] as const;
}

function UpdateRow() {
  const t = useT();
  type State = "idle" | "checking" | "none" | "installing" | { version: string } | { error: string };
  const [state, setState] = useState<State>("idle");
  const check = () => {
    setState("checking");
    updateApi.check().then((u) => setState(u ?? "none"), (e) => setState({ error: String(e) }));
  };
  // On success the installer closes the app, so there is no "done" state.
  const install = () => {
    setState("installing");
    updateApi.install().catch((e) => setState({ error: String(e) }));
  };
  const available = typeof state === "object" && "version" in state;
  const error = typeof state === "object" && "error" in state ? state.error : null;
  const hint = error ?? (available ? t("set.updateAvailable", { version: state.version }) : state === "none" ? t("set.updateNone") : t("set.updateHint"));
  return (
    <Row label={t("set.update")} hint={hint}>
      {available ? (
        <button className="btn" onClick={install}>{t("set.updateInstall")}</button>
      ) : (
        <button className="btn" disabled={state === "checking" || state === "installing"} onClick={check}>
          {state === "checking" ? t("set.updateChecking") : state === "installing" ? t("set.updateInstalling") : t("set.updateCheck")}
        </button>
      )}
    </Row>
  );
}

function ResetRow({ onReset }: { onReset: () => Promise<void> }) {
  const t = useT();
  const [armed, setArmed] = useArmed();
  return (
    <Row label={t("set.resetAll")} hint={t("set.resetHint")}>
      <button className={`btn ${armed ? "btn-danger" : ""}`} onClick={() => (armed ? (onReset(), setArmed(false)) : setArmed(true))}>
        {armed ? t("set.resetConfirm") : t("set.reset")}
      </button>
    </Row>
  );
}

function ClearClipboardRow() {
  const t = useT();
  const [armed, setArmed] = useArmed();
  const [state, setState] = useState<"idle" | "done" | string>("idle");
  const clear = (includePinned: boolean) =>
    clipboardApi.clear(includePinned).then(
      () => (setState("done"), setArmed(false)),
      (e) => setState(String(e)),
    );
  return (
    <Row label={t("set.clearHistory")} hint={state === "done" ? t("set.cleared") : t("set.clearHint")} error={state !== "idle" && state !== "done" ? state : null}>
      <div className="flex gap-2">
        <button className="btn" onClick={() => clear(false)}>{t("set.clear")}</button>
        <button className={`btn ${armed ? "btn-danger" : ""}`} onClick={() => (armed ? clear(true) : setArmed(true))}>
          {armed ? t("set.clickAgain") : t("set.clearAll")}
        </button>
      </div>
    </Row>
  );
}

function DetectedPlayer() {
  const t = useT();
  const { now, loaded } = useMedia();
  return (
    <Row label={t("set.detected")} hint={!loaded ? t("set.lookingPlayer") : now ? `${now.title}${now.artist ? ` — ${now.artist}` : ""}` : t("set.nothingPlaying")}>
      <span className="status">{now ? `${now.app} · ${now.playing ? t("set.playing") : t("set.paused")}` : t("set.none")}</span>
    </Row>
  );
}

function DetectedPlace() {
  const t = useT();
  const { view } = useWeather();
  const r = view?.report;
  const problem = view?.problem;
  if (problem && problem.kind !== "network" && problem.kind !== "disabled") {
    const e = explain(problem, t);
    return (
      <Row label={t("set.locationFailed")} hint={e.fixInWindows ? t("set.locationOffHint") : e.text}>
        {e.fixInWindows && <button className="btn" onClick={() => weatherApi.openLocationSettings()}>{t("set.openWindowsSettings")}</button>}
      </Row>
    );
  }
  return (
    <Row label={t("set.detected")} hint={r?.auto ? [r.place.name, r.place.region].filter(Boolean).join(", ") : view?.refreshing ? t("weather.locating") : t("set.notDetected")}>
      {view?.refreshing && <span className="status">{t("set.locating")}</span>}
    </Row>
  );
}

function CitySearch({ place, onPick }: { place: Place | null; onPick: (p: Place) => void }) {
  const t = useT();
  const [q, setQ] = useState("");
  const [results, setResults] = useState<Place[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const query = q.trim();
    if (query.length < 2) return setResults(null);
    const id = setTimeout(() => {
      weatherApi.search(query).then((r) => (setResults(r), setError(null)), (e) => setError(String(e)));
    }, 300);
    return () => clearTimeout(id);
  }, [q]);

  return (
    <>
      <Row label={t("set.city")} hint={place ? [place.name, place.region].filter(Boolean).join(", ") : t("set.noCity")} />
      <div className="slider-row">
        <input className="field" type="search" placeholder={t("set.searchCity")} aria-label={t("set.searchCity")} value={q} onChange={(e) => setQ(e.target.value)} />
        {error && <div className="row-error" role="alert">{error}</div>}
        {results && results.length === 0 && <div className="row-hint mt-2">{t("set.noCityMatch", { q: q.trim() })}</div>}
        {results && results.length > 0 && (
          <div className="results" role="listbox" aria-label={t("set.cities")}>
            {results.map((p) => (
              <button key={`${p.lat},${p.lon}`} role="option" aria-selected={false} onClick={() => (onPick(p), setQ(""), setResults(null))}>
                <span>{p.name}</span>
                <span className="row-hint">{p.region}</span>
              </button>
            ))}
          </div>
        )}
      </div>
    </>
  );
}

function RefreshRow() {
  const t = useT();
  const { view, refresh } = useWeather();
  const r = view?.report;
  const hint =
    view?.problem?.kind === "network"
      ? `${explain(view.problem, t).text}${r ? ` ${t("set.showingFrom")} ${updatedAgo(r.fetchedAt, t)}.` : ""}`
      : r
        ? updatedAgo(r.fetchedAt, t)
        : t("set.notUpdated");
  return (
    <Row label={t("set.lastUpdate")} hint={hint}>
      <button className="btn" disabled={view?.refreshing} onClick={refresh}>{view?.refreshing ? t("weather.updating") : t("set.refreshNow")}</button>
    </Row>
  );
}

/** Claude Code hooks: they report session status to the notch and route permission prompts there. */
function ClaudePane() {
  const t = useT();
  const [on, setOn] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => void claudeApi.hooksInstalled().then(setOn, (e) => setError(String(e))), []);
  const toggle = (v: boolean) => {
    setBusy(true);
    setError(null);
    claudeApi.installHooks(v).then(setOn, (e) => setError(String(e))).finally(() => setBusy(false));
  };
  return (
    <>
      <Card>
        <Row label={t("set.claudeHooks")} hint={t("set.claudeHooksHint")}>
          <Switch label={t("set.claudeHooks")} checked={!!on} disabled={on === null || busy} onChange={toggle} />
        </Row>
        {error && <p className="row-error" role="alert">{error}</p>}
      </Card>
      <Card title={t("set.howItWorks")}>
        <Row label={t("set.claudeHow")} hint={t("set.claudeHowHint")} />
      </Card>
    </>
  );
}

import { useEffect, useState } from "react";
import { IslandShape } from "../island/IslandShape";
import type { Layout } from "../island/mode";
import { listen } from "@tauri-apps/api/event";
import { getIslandLayout, SETTINGS_EVENT, type Settings } from "../lib/ipc";
import { useLocale, useT } from "../lib/i18n";
import { islandColors } from "../lib/palette";
import { lampGround } from "../v2/lamp";
import { KebyLamp } from "../v2/KebyLamp";

const EAR = 10;
const BASE_HEIGHT = 150;

/** A strip of the screen's top edge with the island at true scale. */
export function Stage({ settings, expanded }: { settings: Settings; expanded: boolean }) {
  const t = useT();
  const locale = useLocale();
  const [now, setNow] = useState(() => new Date());
  // Sizes come from Rust ("auto" depends on the island's monitor).
  const [layout, setLayout] = useState<Layout | null>(null);
  useEffect(() => {
    const id = setInterval(() => setNow(new Date()), 15_000);
    return () => clearInterval(id);
  }, []);
  useEffect(() => {
    const load = () => void getIslandLayout().then(setLayout, () => {});
    load();
    // Rust applies new settings (and the layout) before announcing them.
    const un = listen(SETTINGS_EVENT, load);
    return () => void un.then((f) => f());
  }, []);
  if (!layout) return <div className="stage" style={{ height: BASE_HEIGHT }} />;

  const { width: w, height: h } = expanded ? layout.expanded : layout.compact;
  const r = expanded ? settings.radius : h / 2;
  const time = now.toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });

  return (
    <div
      className="stage"
      style={{ height: Math.max(BASE_HEIGHT, h + layout.top + 52) }}
      role="img"
      aria-label={t("stage.label", { mode: expanded ? t("set.expanded") : t("set.compact"), w: Math.round(w), h: Math.round(h) })}
    >
      <IslandShape
        width={w}
        height={h}
        radius={r}
        ear={EAR}
        theme={settings.theme}
        colors={(settings.uiVersion === "v2" ? lampGround : islandColors)({ theme: settings.theme, preset: settings.colorPreset, custom: settings.colorCustom, followMusic: false, cover: null })}
        opacity={settings.opacity}
        animate={settings.animations}
        floating={settings.notchStyle === "floating"}
        top={layout.top}
        glass={settings.glass}
        glassTint={settings.glassTint}
      >
        {expanded ? (
          <div className="flex h-full flex-col gap-2 p-4">
            <div className="flex items-baseline justify-between px-1">
              <span className="text-2xl font-semibold tabular-nums">{time}</span>
              <span className="text-sm opacity-60">{now.toLocaleDateString(locale, { weekday: "long", day: "numeric", month: "long", year: "numeric" })}</span>
            </div>
            <div className="px-1 text-xs opacity-60">{t("stage.shelf")}</div>
            <div className="flex min-h-0 flex-1 items-center justify-center rounded-2xl border border-dashed border-current/15 text-sm opacity-50">
              {t("shelf.empty")}
            </div>
          </div>
        ) : (
          <div className="flex h-full items-center justify-between gap-3 px-5 text-sm">
            {settings.uiVersion === "v2" ? <KebyLamp mood="idle" size={30} /> : <span className="size-2 shrink-0 rounded-full bg-emerald-400" />}
            <span className="min-w-0 truncate opacity-75">{now.toLocaleDateString(locale, { weekday: "short", day: "numeric", month: "short", year: "numeric" })}</span>
            <span className="shrink-0 font-medium tabular-nums">{time}</span>
          </div>
        )}
      </IslandShape>

      <span className="stage-caption">{expanded ? t("stage.expanded") : t("stage.compact")}</span>
      <span className="stage-readout" aria-hidden>
        <span>W <b>{Math.round(w)}</b></span>
        <span>H <b>{Math.round(h)}</b></span>
        <span>R <b>{Math.round(r)}</b></span>
        <span>α <b>{Math.round(settings.opacity * 100)}%</b></span>
      </span>
    </div>
  );
}

import type { ReactNode } from "react";
import { settingsApi, weatherApi, type WeatherView } from "../lib/ipc";
import { useLocale, useT } from "../lib/i18n";
import { describe, explain, temp, updatedAgo, weekday } from "../lib/weather";
import { WeatherIcon } from "./WeatherIcon";
import { MascotSpot, type Mood } from "../island/Keby";

type Props = { view: WeatherView | null; unit: "c" | "f"; onRefresh: () => void };

/** Glanceable chip for the expanded island header. */
export function WeatherChip({ view, unit }: { view: WeatherView | null; unit: "c" | "f" }) {
  const t = useT();
  const r = view?.report;
  if (!r || view?.problem?.kind === "disabled") return null;
  const d = describe(r.current.code);
  return (
    <span className="flex items-center gap-1 text-sm opacity-80" title={t("weather.in", { label: t(d.label), place: r.place.name })}>
      <WeatherIcon sky={d.sky} isDay={r.current.isDay} className="size-4" />
      <span className="tabular-nums">{temp(r.current.tempC, unit, true)}</span>
    </span>
  );
}

export function Weather({ view, unit, onRefresh }: Props) {
  const t = useT();
  const locale = useLocale();
  if (!view) return <p className="text-xs opacity-40">{t("weather.loading")}</p>;
  const { report, problem, refreshing } = view;

  if (problem?.kind === "disabled") {
    return (
      <Empty text={t("weather.off")} mood="hmm">
        <button className="rounded-full px-3 py-1 text-xs hover:bg-current/10" onClick={() => settingsApi.open()}>{t("common.turnOnInSettings")}</button>
      </Empty>
    );
  }
  if (!report) {
    if (!problem) return <p className="text-xs opacity-40">{refreshing ? t("weather.locating") : t("weather.loading")}</p>;
    const e = explain(problem, t);
    return (
      <Empty text={e.text} mood="oops">
        <div className="flex gap-1">
          {e.fixInWindows && (
            <button className="rounded-full px-3 py-1 text-xs hover:bg-current/10" onClick={() => weatherApi.openLocationSettings()}>{t("weather.turnOnLocation")}</button>
          )}
          <button className="rounded-full px-3 py-1 text-xs hover:bg-current/10" onClick={() => settingsApi.open()}>{t("weather.chooseCity")}</button>
        </div>
      </Empty>
    );
  }

  const c = report.current;
  const d = describe(c.code);
  const status = problem ? explain(problem, t).text : updatedAgo(report.fetchedAt, t);

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 px-1">
      <div className="flex items-center gap-3">
        <WeatherIcon sky={d.sky} isDay={c.isDay} className="size-9" />
        <div className="min-w-0 flex-1">
          <div className="flex items-baseline gap-2">
            <span className="text-3xl font-semibold tabular-nums">{temp(c.tempC, unit, true)}</span>
            <span className="truncate text-sm opacity-70">{t(d.label)}</span>
          </div>
          <div className="truncate text-xs opacity-60" title={`${report.place.name}${report.place.region ? `, ${report.place.region}` : ""}`}>
            {report.auto && (
              <svg viewBox="0 0 24 24" className="mr-0.5 inline size-3 align-[-1px]" fill="currentColor" role="img" aria-label={t("weather.detected")}>
                <path d="M21 3 3 10.5l7.5 3L13.5 21z" />
              </svg>
            )}
            {report.place.name} · {t("weather.feels", { t: temp(c.feelsC, unit, true) })} · {Math.round(c.humidity)}% · {Math.round(c.windKmh)} km/h
          </div>
        </div>
      </div>
      <ul className="grid flex-1 grid-cols-5 gap-1 text-center text-[11px]" aria-label={t("weather.forecast")}>
        {report.daily.slice(0, 5).map((day, i) => {
          const dd = describe(day.code);
          return (
            <li key={day.date} className="weather-day flex flex-col items-center justify-center gap-0.5 rounded-lg bg-current/5" title={t(dd.label)}>
              <span className="opacity-60">{weekday(day.date, i, t, locale)}</span>
              <WeatherIcon sky={dd.sky} className="size-4" />
              <span className="tabular-nums">
                {temp(day.maxC, unit)} <span className="opacity-50">{temp(day.minC, unit)}</span>
              </span>
            </li>
          );
        })}
      </ul>
      <div className="flex items-center justify-between text-[10px] opacity-50">
        <span className={problem ? "text-amber-300 opacity-100" : ""}>{status}</span>
        <span className="flex items-center gap-2">
          <span>{t("weather.source")}</span>
          <button className="rounded-full px-1.5 hover:bg-current/10 disabled:opacity-40" onClick={onRefresh} disabled={refreshing} aria-label={t("weather.refreshLabel")}>
            {refreshing ? t("weather.updating") : t("weather.refresh")}
          </button>
        </span>
      </div>
    </div>
  );
}

function Empty({ text, mood, children }: { text: string; mood: Mood; children?: ReactNode }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-current/15 px-4 text-center text-sm">
      <MascotSpot mood={mood} />
      <span className="opacity-60">{text}</span>
      {children}
    </div>
  );
}

import type { Key, T } from "./i18n";
import type { WeatherProblem } from "./ipc";

export type Sky = "clear" | "partly" | "cloudy" | "fog" | "drizzle" | "rain" | "snow" | "storm";

/** WMO weather interpretation codes (as used by Open-Meteo). */
export function describe(code: number): { label: Key; sky: Sky } {
  if (code === 0) return { label: "sky.0", sky: "clear" };
  if (code === 1) return { label: "sky.1", sky: "clear" };
  if (code === 2) return { label: "sky.2", sky: "partly" };
  if (code === 3) return { label: "sky.3", sky: "cloudy" };
  if (code === 45 || code === 48) return { label: "sky.fog", sky: "fog" };
  if (code >= 51 && code <= 57) return { label: "sky.drizzle", sky: "drizzle" };
  if (code >= 61 && code <= 67) return { label: "sky.rain", sky: "rain" };
  if (code >= 80 && code <= 82) return { label: "sky.showers", sky: "rain" };
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return { label: "sky.snow", sky: "snow" };
  if (code >= 95) return { label: "sky.storm", sky: "storm" };
  return { label: "sky.unknown", sky: "cloudy" };
}

export const toUnit = (c: number, unit: "c" | "f") => (unit === "f" ? c * 1.8 + 32 : c);
/** "27°", or "27°C" / "81°F" with `withUnit` (headline values, so the unit is never ambiguous). */
export const temp = (c: number, unit: "c" | "f", withUnit = false) =>
  `${Math.round(toUnit(c, unit))}°${withUnit ? unit.toUpperCase() : ""}`;

export function weekday(isoDate: string, index: number, t: T, locale: string): string {
  if (index === 0) return t("weather.today");
  // Parse as a local calendar date (no timezone shift).
  const [y, m, d] = isoDate.split("-").map(Number);
  return new Date(y, m - 1, d).toLocaleDateString(locale, { weekday: "short" });
}

export function updatedAgo(unixSeconds: number, t: T, nowMs = Date.now()): string {
  const min = Math.max(0, Math.floor((nowMs / 1000 - unixSeconds) / 60));
  if (min < 1) return t("weather.updated.now");
  if (min < 60) return t("weather.updated.min", { n: min });
  const h = Math.round(min / 60);
  if (h < 24) return t("weather.updated.h", { n: h });
  return t("weather.updated.d", { n: Math.round(h / 24) });
}

/** What to tell the user, and whether they can fix it in Windows. */
export function explain(p: WeatherProblem, t: T): { text: string; fixInWindows?: boolean } {
  switch (p.kind) {
    case "disabled":
      return { text: t("weather.off") };
    case "locationOff":
      return { text: t("weather.locationOff"), fixInWindows: true };
    case "locationFailed":
      return { text: t("weather.locationFailed", { message: p.message }) };
    case "needsPlace":
      return { text: t("weather.needsPlace") };
    case "network":
      return { text: t("weather.offline", { message: p.message }) };
  }
}

import { islandColors, PRESETS, type ColorChoice, type Pair, type Preset } from "../lib/palette";
import type { Theme } from "../lib/ipc";

const parse = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const AMBER = "255 179 71"; // a grey preset (Midnight) still needs a lamp colour

function hslToRgb(h: number, s: number, l: number): number[] {
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    return Math.round(255 * (l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  };
  return [f(0), f(8), f(4)];
}

/** The lamp's light ("r g b") for a preset: its most colourful stop's hue, lit up. */
export function lampTint(preset: ColorChoice, custom?: Pair): string {
  const pair = preset === "custom" && custom ? custom : PRESETS[preset as Preset] ?? PRESETS.aurora;
  let best: { hue: number; chroma: number } = { hue: 0, chroma: 0 };
  for (const stop of pair) {
    const [r, g, b] = parse(stop);
    const max = Math.max(r, g, b), min = Math.min(r, g, b), c = max - min;
    if (c <= best.chroma) continue;
    const hue = c === 0 ? 0 : max === r ? ((g - b) / c + 6) % 6 : max === g ? (b - r) / c + 2 : (r - g) / c + 4;
    best = { hue: hue * 60, chroma: c };
  }
  return best.chroma < 16 ? AMBER : hslToRgb(best.hue, 0.85, 0.7).join(" ");
}

/** A cover's accent can be murky; a lamp isn't. Same hue, always lit (dark ink stays readable on it). */
export function lampLift(tint: string): string {
  const [r, g, b] = tint.split(" ").map((v) => Number(v) / 255);
  const max = Math.max(r, g, b), min = Math.min(r, g, b), c = max - min, l = (max + min) / 2;
  if (c < 0.02) return AMBER;
  const hue = (max === r ? ((g - b) / c + 6) % 6 : max === g ? (b - r) / c + 2 : (r - g) / c + 4) * 60;
  const s = c / (1 - Math.abs(2 * l - 1));
  return hslToRgb(hue, Math.max(s, 0.75), Math.max(l, 0.7)).join(" ");
}

/** Light theme has no dark room: the tint darkens so it still reads on cream. */
export function tintForTheme(tint: string, theme: Theme): string {
  return theme === "light" ? tint.split(" ").map((v) => Math.round(Number(v) * 0.55)).join(" ") : tint;
}

const mix = (a: string, b: string, k: number) =>
  "#" + parse(a).map((v, i) => Math.round(v * k + parse(b)[i] * (1 - k)).toString(16).padStart(2, "0")).join("");

/** The room: nearly flat plum-black (or cream), faintly stained by the song. Both stops equal, so no gradient. */
export function lampGround(opts: Parameters<typeof islandColors>[0]): Pair {
  const light = opts.theme === "light";
  // Midnight stays plain black.
  if (!light && opts.preset === "midnight" && !(opts.followMusic && opts.cover)) return ["#0b0a0d", "#0b0a0d"];
  const song = opts.followMusic && opts.cover;
  const stain = song ? islandColors(opts)[0] : "#" + lampTint(opts.preset, opts.custom).split(" ").map((v) => Number(v).toString(16).padStart(2, "0")).join("");
  const g = mix(stain, light ? "#fbf3ea" : song ? "#120e18" : "#16111d", song ? (light ? 0.25 : 0.22) : 0.05);
  return [g, g];
}

/** Contrast of near-black ink (#1d1020) on a tint, for the guard test. */
export function inkContrast(tint: string): number {
  const lum = (c: number[]) => {
    const [r, g, b] = c.map((v) => {
      const s = v / 255;
      return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  return (lum(tint.split(" ").map(Number)) + 0.05) / (lum([0x1d, 0x10, 0x20]) + 0.05);
}

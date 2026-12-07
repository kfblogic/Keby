/**
 * Island colour. The pill is a deep, rich two-stop gradient, never bright:
 * every stop keeps its strongest channel near 80/255 so white text and icons
 * stay far above WCAG AA. While a song plays the stops come from the album
 * cover (left half → first stop, right half → second); otherwise a preset.
 */

export type Preset = "midnight" | "aurora" | "sunset" | "ocean" | "grape" | "forest" | "rose" | "crimson" | "ember" | "gold" | "olive" | "mint" | "lagoon" | "sky" | "indigo" | "violet" | "neon" | "candy" | "mocha" | "slate";
/** A preset, or "custom": the user's own two colours (deepened like a cover). */
export type ColorChoice = Preset | "custom";
export type Pair = [string, string]; // CSS colours, start → end

export const PRESETS: Record<Preset, Pair> = {
  midnight: ["#111113", "#000000"],
  aurora: ["#0d3b3a", "#1b1f4a"],
  sunset: ["#3a1230", "#4a1f12"],
  ocean: ["#0a2342", "#0b3a4a"],
  grape: ["#2a0f4a", "#4a0f3a"],
  forest: ["#0f2e1a", "#2a3a10"],
  rose: ["#4a0f24", "#3a0f40"],
  crimson: ["#500a10", "#2a0510"],
  ember: ["#50200a", "#3a0a0a"],
  gold: ["#4a3a0a", "#40200a"],
  olive: ["#2e3a0a", "#1a2a10"],
  mint: ["#0a4a3a", "#0a3a2a"],
  lagoon: ["#0a3a50", "#0a4a40"],
  sky: ["#0a2a50", "#1a3a50"],
  indigo: ["#1a1a50", "#2a1050"],
  violet: ["#3a1050", "#1a1050"],
  neon: ["#2a0a50", "#0a3a50"],
  candy: ["#500a3a", "#0a2a50"],
  mocha: ["#3a2418", "#24180f"],
  slate: ["#262c36", "#151a22"],
};
export const PRESET_IDS = Object.keys(PRESETS) as Preset[];

/** Strongest channel for dark stops (≈ OKLCH L 0.3): keeps the pill "night". */
const DARK_MAX = 80;

const hex = (r: number, g: number, b: number) =>
  "#" + [r, g, b].map((c) => Math.round(Math.max(0, Math.min(255, c))).toString(16).padStart(2, "0")).join("");

const parse = (h: string): [number, number, number] => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as [number, number, number];

/** Same hue, scaled so the strongest channel is DARK_MAX (dim colours are lifted a little too). */
export function deepen([r, g, b]: [number, number, number]): string {
  const max = Math.max(r, g, b, 1);
  const k = DARK_MAX / max;
  return hex(r * k, g * k, b * k);
}

/** Average of the colourful pixels in a region; null when the region is grey. */
function average(px: Uint8ClampedArray, width: number, x0: number, x1: number): [number, number, number] | null {
  let r = 0, g = 0, b = 0, n = 0;
  for (let i = 0; i < px.length; i += 4) {
    const x = (i / 4) % width;
    if (x < x0 || x >= x1) continue;
    const [pr, pg, pb, a] = [px[i], px[i + 1], px[i + 2], px[i + 3]];
    const max = Math.max(pr, pg, pb), min = Math.min(pr, pg, pb);
    if (a < 128 || max - min < 30 || max < 40) continue;
    r += pr; g += pg; b += pb; n++;
  }
  return n ? [r / n, g / n, b / n] : null;
}

/** Two deep stops from album art (RGBA pixels, row-major, `width` wide). */
export function pairFromPixels(px: Uint8ClampedArray, width: number): Pair | null {
  const left = average(px, width, 0, width / 2);
  const right = average(px, width, width / 2, width);
  const a = left ?? right, b = right ?? left;
  return a && b ? [deepen(a), deepen(b)] : null;
}

/** Light theme: the same hues as a soft pastel, so black text stays readable. */
export function pastel(pair: Pair): Pair {
  return pair.map((c) => {
    const [r, g, b] = parse(c);
    const max = Math.max(r, g, b, 1);
    // Normalise the hue, then mix ~85% toward white.
    return hex(...([r, g, b].map((v) => 255 - (255 - (v / max) * 255) * 0.15) as [number, number, number]));
  }) as Pair;
}

/** The user's own colours, any brightness, pulled down to the same night depth as the presets. */
export const customPair = (c: Pair): Pair => [deepen(parse(c[0])), deepen(parse(c[1]))];

export function islandColors(opts: { theme: "dark" | "light"; preset: ColorChoice; custom?: Pair; followMusic: boolean; cover: Pair | null }): Pair {
  const own = opts.preset === "custom" && opts.custom ? customPair(opts.custom) : null;
  const base = opts.followMusic && opts.cover ? opts.cover : own ?? PRESETS[opts.preset as Preset] ?? PRESETS.aurora;
  return opts.theme === "light" ? pastel(base) : base;
}

/** WCAG relative luminance contrast of white on a hex colour (for tests/guards). */
export function contrastWithWhite(c: string): number {
  const lin = (v: number) => {
    const s = v / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  const [r, g, b] = parse(c);
  const L = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
  return 1.05 / (L + 0.05);
}

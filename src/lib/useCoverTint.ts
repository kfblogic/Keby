import { useEffect, useState } from "react";
import { pairFromPixels, type Pair } from "./palette";

export const FALLBACK_TINT = "52 211 153"; // emerald-400, as "r g b"

/**
 * Pick a vivid, readable colour from album art: average of the more saturated
 * pixels, then lifted so it reads on black. Returns "r g b" for `rgb(var(--tint))`.
 */
export function tintFromPixels(px: Uint8ClampedArray): string {
  let r = 0, g = 0, b = 0, n = 0;
  for (let i = 0; i < px.length; i += 4) {
    const [pr, pg, pb, a] = [px[i], px[i + 1], px[i + 2], px[i + 3]];
    const max = Math.max(pr, pg, pb), min = Math.min(pr, pg, pb);
    // Skip transparent, near-grey and near-black pixels: they make every tint mud.
    if (a < 128 || max - min < 40 || max < 60) continue;
    r += pr; g += pg; b += pb; n++;
  }
  if (n === 0) return FALLBACK_TINT;
  [r, g, b] = [r / n, g / n, b / n];
  // Lift to a minimum brightness so the accent stays visible on a black pill.
  const lift = Math.max(1, 170 / Math.max(r, g, b));
  return [r, g, b].map((c) => Math.min(255, Math.round(c * lift))).join(" ");
}

/** Accent tint ("r g b") and deep gradient stops from the album cover. */
export function useCoverTint(cover: string | null): { tint: string; pair: Pair | null } {
  const [tint, setTint] = useState(FALLBACK_TINT);
  const [pair, setPair] = useState<Pair | null>(null);
  useEffect(() => {
    if (!cover) return setTint(FALLBACK_TINT), setPair(null);
    let alive = true;
    const img = new Image();
    img.onload = () => {
      const c = document.createElement("canvas");
      c.width = c.height = 24; // downsample: plenty for an average
      const ctx = c.getContext("2d", { willReadFrequently: true });
      if (!ctx || !alive) return;
      ctx.drawImage(img, 0, 0, 24, 24);
      const px = ctx.getImageData(0, 0, 24, 24).data;
      setTint(tintFromPixels(px));
      setPair(pairFromPixels(px, 24));
    };
    img.onerror = () => alive && (setTint(FALLBACK_TINT), setPair(null));
    img.src = cover;
    return () => void (alive = false);
  }, [cover]);
  return { tint, pair };
}

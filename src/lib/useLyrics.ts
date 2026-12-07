import { useEffect, useState } from "react";
import { lyricsApi, type Lyrics, type LyricLine, type NowPlaying } from "./ipc";

/** Index of the line being sung at `posMs` (-1 before the first line). */
export function currentLine(lines: LyricLine[], posMs: number): number {
  let lo = 0, hi = lines.length - 1, ans = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (lines[mid].timeMs <= posMs) (ans = mid), (lo = mid + 1);
    else hi = mid - 1;
  }
  return ans;
}

/**
 * Words of line `i` already sung at `posMs`.
 * Exact when the source times each word; otherwise estimated: the line's
 * singing time is spread over its words by length, so "netes eluhku mili
 * deres" reveals "netes" first, then the rest as the line goes on. A long
 * instrumental gap before the next line doesn't stretch the estimate.
 */
export function sungWords(lines: LyricLine[], i: number, posMs: number): string[] {
  const line = lines[i];
  if (!line) return [];
  if (line.words?.length) return line.words.filter((w) => w.timeMs <= posMs).map((w) => w.text);

  const words = line.text.split(/\s+/).filter(Boolean);
  const chars = words.reduce((n, w) => n + w.length, 0);
  if (!chars) return [];
  const next = lines[i + 1]?.timeMs ?? line.timeMs + 6000;
  const gap = Math.max(0, next - line.timeMs);
  const singMs = Math.min(gap * 0.85, Math.max(900, chars * 140));
  const elapsed = posMs - line.timeMs;
  const out: string[] = [];
  let before = 0;
  for (const w of words) {
    if (elapsed >= (before / chars) * singMs) out.push(w);
    before += w.length;
  }
  return out;
}

/** Every word of line `i`, in the same split `sungWords` uses. */
export function lineWords(lines: LyricLine[], i: number): string[] {
  const line = lines[i];
  if (!line) return [];
  return line.words?.length ? line.words.map((w) => w.text) : line.text.split(/\s+/).filter(Boolean);
}

export type LyricsState = { status: "loading" } | { status: "error"; message: string } | Lyrics;

/** Lyrics for the current track, fetched once per track while enabled. */
export function useLyrics(now: NowPlaying | null, enabled: boolean): LyricsState | null {
  const [state, setState] = useState<LyricsState | null>(null);
  const key = now?.trackKey;
  useEffect(() => {
    if (!enabled || !now) return setState(null);
    let alive = true;
    setState({ status: "loading" });
    lyricsApi
      .get(now.title, now.artist, now.album, now.durationMs)
      .then((l) => alive && setState(l), (e) => alive && setState({ status: "error", message: String(e) }));
    return () => void (alive = false);
    // Only a new track (or toggling the feature) refetches; position changes don't.
  }, [key, enabled]);
  return state;
}

import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { MEDIA_EVENT, mediaApi, type NowPlaying } from "./ipc";

/** Position now, advancing from the player's last report while playing. */
export function livePosition(np: NowPlaying, nowMs = Date.now()): number {
  const p = np.playing ? np.positionMs + (nowMs - np.positionAt) : np.positionMs;
  return np.durationMs > 0 ? Math.min(Math.max(0, p), np.durationMs) : Math.max(0, p);
}

export function formatTime(ms: number): string {
  const s = Math.floor(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

export function useMedia() {
  const [now, setNow] = useState<NowPlaying | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [cover, setCover] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    mediaApi.get().then((n) => (setNow(n), setLoaded(true)), (e) => (setError(String(e)), setLoaded(true)));
    const un = listen<NowPlaying | null>(MEDIA_EVENT, ({ payload }) => setNow(payload));
    return () => void un.then((f) => f());
  }, []);

  const key = now?.trackKey;
  useEffect(() => {
    if (!key) return setCover(null);
    let alive = true;
    mediaApi.cover(key).then((c) => alive && setCover(c), () => alive && setCover(null));
    return () => void (alive = false);
  }, [key]);

  const control = useCallback((action: "toggle" | "next" | "previous") => {
    setError(null);
    // Optimistic play/pause so the button reacts instantly; the next poll confirms.
    if (action === "toggle") setNow((n) => (n ? { ...n, playing: !n.playing, positionMs: livePosition(n), positionAt: Date.now() } : n));
    mediaApi.control(action).catch((e) => setError(String(e)));
  }, []);

  return { now, cover, loaded, error, control };
}

/** Re-render every `ms` while `active` (progress bars). */
export function useTick(active: boolean, ms = 500) {
  const [, set] = useState(0);
  useEffect(() => {
    if (!active) return;
    const id = setInterval(() => set((n) => n + 1), ms);
    return () => clearInterval(id);
  }, [active, ms]);
}

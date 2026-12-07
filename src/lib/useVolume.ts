import { useCallback, useEffect, useRef, useState } from "react";
import { volumeApi, type Volume } from "./ipc";

/**
 * System output volume. Re-reads every 1.5 s while mounted so keyboard volume
 * keys show up; writes are latest-wins so a dragged slider sends at most one
 * pending change.
 */
export function useVolume() {
  const [vol, setVol] = useState<Volume | null>(null);
  const [error, setError] = useState<string | null>(null);
  const busy = useRef(false);
  const pending = useRef<{ level?: number; muted?: boolean } | null>(null);
  const dragging = useRef(false);

  const read = useCallback(() => {
    if (busy.current || dragging.current) return;
    volumeApi.get().then((v) => (setVol(v), setError(null)), (e) => setError(String(e)));
  }, []);

  useEffect(() => {
    read();
    const id = setInterval(read, 1500);
    return () => clearInterval(id);
  }, [read]);

  const flush = useCallback(async () => {
    if (busy.current || !pending.current) return;
    busy.current = true;
    const next = pending.current;
    pending.current = null;
    try {
      const v = await volumeApi.set(next);
      if (!pending.current) setVol(v);
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      busy.current = false;
      if (pending.current) void flush();
    }
  }, []);

  const set = useCallback(
    (change: { level?: number; muted?: boolean }) => {
      setVol((v) => (v ? { level: change.level ?? v.level, muted: change.muted ?? (change.level ? false : v.muted) } : v));
      pending.current = { ...pending.current, ...change };
      void flush();
    },
    [flush],
  );

  return { vol, error, set, setDragging: (d: boolean) => void (dragging.current = d) };
}

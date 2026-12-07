import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { SETTINGS_EVENT, settingsApi, type Settings } from "./ipc";

/**
 * Live settings shared by every window. `update` applies immediately in the UI
 * and sends to Rust latest-wins: while one save is in flight, further changes
 * (a dragged slider) collapse into a single follow-up, so the backend sees at
 * most one pending write instead of 60 per second.
 */
export function useSettings() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [error, setError] = useState<string | null>(null);
  const inFlight = useRef(false);
  const pending = useRef<Settings | null>(null);
  const confirmed = useRef<Settings | null>(null);

  useEffect(() => {
    settingsApi
      .get()
      .then((s) => {
        confirmed.current = s;
        setSettings(s);
      })
      .catch((e) => setError(String(e)));
    const un = listen<Settings>(SETTINGS_EVENT, ({ payload }) => {
      confirmed.current = payload;
      // Don't clobber a value the user is still dragging in this window.
      if (!inFlight.current) setSettings(payload);
    });
    return () => void un.then((f) => f());
  }, []);

  const flush = useCallback(async () => {
    if (inFlight.current || !pending.current) return;
    inFlight.current = true;
    const next = pending.current;
    pending.current = null;
    try {
      confirmed.current = await settingsApi.update(next);
      setError(null);
    } catch (e) {
      setError(String(e));
      // Roll the UI back to what the backend actually applied.
      if (!pending.current && confirmed.current) setSettings(confirmed.current);
    } finally {
      inFlight.current = false;
      if (pending.current) void flush();
    }
  }, []);

  const update = useCallback(
    (patch: Partial<Settings>) => {
      setSettings((cur) => {
        if (!cur) return cur;
        const next = { ...cur, ...patch };
        pending.current = next;
        queueMicrotask(flush);
        return next;
      });
    },
    [flush],
  );

  const reset = useCallback(async () => {
    try {
      const s = await settingsApi.reset();
      confirmed.current = s;
      setSettings(s);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  return { settings, error, update, reset };
}

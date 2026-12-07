import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { NOTIFY_EVENT, NOTIFY_STATUS_EVENT, notifyApi, type Notice, type NotifyStatus } from "./ipc";

/** How long a new notification stays in the compact pill. */
const SHOW_MS = 4500;

/**
 * Live notifications: the recent list (newest first), the access status, and
 * `current`, the one shown in the pill right now. Several arriving together
 * are shown one after another.
 */
export function useNotify() {
  const [status, setStatus] = useState<NotifyStatus>("unknown");
  const [items, setItems] = useState<Notice[]>([]);
  const [current, setCurrent] = useState<Notice | null>(null);
  const queue = useRef<Notice[]>([]);
  const showing = useRef(false);
  const timer = useRef<number | undefined>(undefined);

  const next = useCallback(() => {
    const n = queue.current.shift() ?? null;
    showing.current = !!n;
    setCurrent(n);
    window.clearTimeout(timer.current);
    if (n) timer.current = window.setTimeout(next, SHOW_MS);
  }, []);

  useEffect(() => {
    notifyApi.get().then(({ status, items }) => (setStatus(status), setItems(items)), () => {});
    const subs = [
      listen<NotifyStatus>(NOTIFY_STATUS_EVENT, ({ payload }) => setStatus(payload)),
      listen<Notice>(NOTIFY_EVENT, ({ payload }) => {
        setItems((list) => [payload, ...list].slice(0, 30));
        queue.current.push(payload);
        // Nothing on screen: show it now; otherwise it waits its turn.
        if (!showing.current) next();
      }),
    ];
    return () => {
      window.clearTimeout(timer.current);
      subs.forEach((p) => p.then((f) => f()));
    };
  }, [next]);

  const dismiss = (id: number) => {
    setItems((list) => list.filter((n) => n.id !== id));
    notifyApi.dismiss(id).catch(() => {});
  };
  const open = (id: number) => {
    setItems((list) => list.filter((n) => n.id !== id));
    notifyApi.open(id).catch(() => {});
  };
  const clear = () => {
    setItems([]);
    notifyApi.clear().catch(() => {});
  };
  return { status, items, current, dismiss, open, clear, skip: next };
}

import { useCallback, useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { CLIPBOARD_EVENT, clipboardApi, settingsApi, type ClipItem } from "../lib/ipc";
import { useT, type T } from "../lib/i18n";
import { MascotSpot } from "../island/Keby";

export function ago(unixSeconds: number, t: T, nowMs = Date.now()): string {
  const s = Math.max(0, Math.round(nowMs / 1000 - unixSeconds));
  if (s < 60) return t("time.now");
  if (s < 3600) return t("time.m", { n: Math.floor(s / 60) });
  if (s < 86400) return t("time.h", { n: Math.floor(s / 3600) });
  return t("time.d", { n: Math.floor(s / 86400) });
}

function Thumb({ id }: { id: number }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    clipboardApi.image(id).then((s) => alive && setSrc(s)).catch(() => {});
    return () => void (alive = false);
  }, [id]);
  return src ? (
    <img src={src} alt="" draggable={false} className="h-9 max-w-24 rounded object-contain" />
  ) : (
    <div className="h-9 w-14 animate-pulse rounded bg-current/10" />
  );
}

const Icon = ({ children }: { children: ReactNode }) => (
  <svg viewBox="0 0 24 24" className="size-3.5" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
    {children}
  </svg>
);

const DRAG_THRESHOLD = 4;

/** Which list row a key press picks in quick paste. Held modifiers don't count: Ctrl+Alt may still be down from the shortcut. */
export function quickIndex(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "metaKey">): number | null {
  if (e.ctrlKey || e.altKey || e.metaKey || !/^[1-9]$/.test(e.key)) return null;
  return Number(e.key) - 1;
}

type Props = { enabled: boolean; onDragOut: (active: boolean) => void; quick: boolean };

export function Clipboard({ enabled, onDragOut, quick }: Props) {
  const t = useT();
  const [query, setQuery] = useState("");
  const [items, setItems] = useState<ClipItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState<number | null>(null);
  const [reading, setReading] = useState<number | null>(null);
  const queryRef = useRef(query);
  queryRef.current = query;
  const press = useRef<{ id: number; x: number; y: number } | null>(null);

  const load = useCallback(() => {
    clipboardApi.list(queryRef.current).then(
      (l) => (setItems(l), setError(null)),
      (e) => setError(String(e)),
    );
  }, []);

  useEffect(load, [query, load]);
  useEffect(() => {
    const un = listen(CLIPBOARD_EVENT, load);
    return () => void un.then((f) => f());
  }, [load]);

  useEffect(() => {
    if (!quick) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement) return; // digits typed in the search box
      const i = quickIndex(e);
      const item = i === null ? undefined : items?.[i];
      if (item) clipboardApi.quickPaste(item.id).catch((err) => setError(String(err)));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [quick, items]);

  const act = (p: Promise<void>) => p.then(load, (e) => setError(String(e)));

  const flashCopied = (id: number) => (setCopied(id), setTimeout(() => setCopied((c) => (c === id ? null : c)), 1200));

  const copy = (id: number) => clipboardApi.copy(id).then(() => flashCopied(id), (e) => setError(String(e)));

  const readText = (id: number) => {
    setReading(id);
    clipboardApi
      .ocr(id)
      .then(() => flashCopied(id), (e) => setError(String(e)))
      .finally(() => setReading(null));
  };

  const onMouseMove = async (e: MouseEvent) => {
    const p = press.current;
    if (!p || e.buttons !== 1) return;
    if (Math.hypot(e.clientX - p.x, e.clientY - p.y) < DRAG_THRESHOLD) return;
    press.current = null;
    onDragOut(true);
    try {
      await clipboardApi.dragOut(p.id); // resolves after the user drops elsewhere
    } catch (err) {
      setError(String(err));
    } finally {
      onDragOut(false);
    }
  };

  if (!enabled) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-current/15 text-sm">
        <span className="opacity-60">{t("clip.off")}</span>
        <button className="rounded-full px-3 py-1 text-xs hover:bg-current/10" onClick={() => settingsApi.open()}>
          {t("common.turnOnInSettings")}
        </button>
      </div>
    );
  }

  const unpinned = items?.filter((i) => !i.pinned).length ?? 0;

  return (
    <div className="flex h-full min-h-0 flex-col gap-2">
      <div className="flex items-center gap-2">
        <label className="flex flex-1 items-center gap-1.5 rounded-full bg-current/10 px-3 py-1 text-xs focus-within:bg-current/15">
          <Icon><circle cx="11" cy="11" r="6.5" /><path d="m20 20-4.2-4.2" /></Icon>
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && query && (e.stopPropagation(), setQuery(""))}
            placeholder={t("clip.search")}
            aria-label={t("clip.searchLabel")}
            className="w-full bg-transparent outline-none placeholder:opacity-50"
          />
        </label>
        {unpinned > 0 && (
          <button className="rounded-full px-2 py-1 text-xs opacity-60 hover:bg-current/10 hover:opacity-100" title={t("clip.clearHint")} onClick={() => act(clipboardApi.clear(false))}>
            {t("clip.clear")}
          </button>
        )}
      </div>
      {error && <p className="truncate text-xs text-red-400" title={error}>{error}</p>}

      {items === null ? (
        <p className="text-xs opacity-40">{t("clip.loading")}</p>
      ) : items.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-current/15 px-4 text-center text-sm">
          <MascotSpot mood="hmm" />
          <span className="opacity-50">{query ? t("clip.noMatch", { q: query }) : t("clip.empty")}</span>
        </div>
      ) : (
        <ul className="soft-scroll -mx-1 min-h-0 flex-1 overflow-y-auto" aria-label={t("clip.list")} onMouseMove={onMouseMove} onMouseUp={() => (press.current = null)}>
          {items.map((it, i) => (
            <li key={it.id} className="group flex items-center gap-2 rounded-lg px-1 hover:bg-current/10">
              {quick && i < 9 && <kbd className="w-3 shrink-0 text-center text-[11px] font-semibold tabular-nums opacity-60">{i + 1}</kbd>}
              <button
                className="flex min-w-0 flex-1 items-center gap-2 py-1.5 text-left"
                title={it.kind === "image" ? t("clip.imageCopy", { size: it.text }) : t("clip.copy")}
                onMouseDown={(e) => e.button === 0 && (press.current = { id: it.id, x: e.clientX, y: e.clientY })}
                onClick={() => copy(it.id)}
              >
                {it.kind === "image" ? (
                  <Thumb id={it.id} />
                ) : (
                  <span className={`min-w-0 flex-1 truncate text-[13px] ${it.kind === "url" ? "text-sky-400" : ""}`}>{it.text.trim()}</span>
                )}
                {it.kind === "image" && <span className="flex-1 text-xs opacity-50">{it.text}</span>}
              </button>
              <span className="shrink-0 text-[11px] tabular-nums opacity-40 group-hover:hidden">
                {copied === it.id ? t("clip.copied") : it.pinned ? t("clip.pinned") : ago(it.createdAt, t)}
              </span>
              <span className="hidden shrink-0 items-center gap-0.5 group-hover:flex">
                {copied === it.id && <span className="mr-1 text-[11px] text-emerald-400">{t("clip.copied")}</span>}
                {it.kind === "image" && (
                  <button
                    aria-label={t("clip.ocr")}
                    title={t("clip.ocr")}
                    disabled={reading !== null}
                    className={`grid size-6 place-items-center rounded-full opacity-60 hover:bg-current/15 ${reading === it.id ? "animate-pulse" : ""}`}
                    onClick={() => readText(it.id)}
                  >
                    <Icon><path d="M4 8V5a1 1 0 0 1 1-1h3M16 4h3a1 1 0 0 1 1 1v3M20 16v3a1 1 0 0 1-1 1h-3M8 20H5a1 1 0 0 1-1-1v-3M8 9h8M12 9v7" /></Icon>
                  </button>
                )}
                <button
                  aria-label={it.pinned ? t("clip.unpin") : t("clip.pin")}
                  title={it.pinned ? t("clip.unpin") : t("clip.pinHint")}
                  className={`grid size-6 place-items-center rounded-full hover:bg-current/15 ${it.pinned ? "text-amber-300" : "opacity-60"}`}
                  onClick={() => act(clipboardApi.pin(it.id, !it.pinned))}
                >
                  <Icon><path d="M12 17v5M9 3h6l-1 6 4 4H6l4-4z" /></Icon>
                </button>
                <button aria-label={t("clip.delete")} title={t("clip.delete")} className="grid size-6 place-items-center rounded-full opacity-60 hover:bg-current/15" onClick={() => act(clipboardApi.remove(it.id))}>
                  <Icon><path d="M6 6l12 12M18 6L6 18" /></Icon>
                </button>
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

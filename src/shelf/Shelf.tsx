import { useEffect, useRef, useState, type MouseEvent } from "react";
import { shelf, type ShelfItem } from "../lib/ipc";
import { plural, useT } from "../lib/i18n";
import { MascotSpot } from "../island/Keby";

// Largest on-screen thumbnail (see .shelf-thumb); fetched at 2x for HiDPI.
const THUMB = 128;
const DRAG_THRESHOLD = 4;

export function useShelf() {
  const [items, setItems] = useState<ShelfItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const run = (p: Promise<ShelfItem[]>) =>
    p.then((list) => (setItems(list), setError(null))).catch((e) => setError(String(e)));

  useEffect(() => void run(shelf.list()), []);

  return {
    items,
    error,
    add: (paths: string[]) => run(shelf.add(paths)),
    remove: (id: number) => run(shelf.remove(id)),
    clear: () => run(shelf.clear()),
    setError,
  };
}

function Thumb({ item }: { item: ShelfItem }) {
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    if (!item.exists) return;
    let alive = true;
    setFailed(false);
    // Request 2x for HiDPI screens.
    shelf.thumbnail(item.id, THUMB * 2).then((s) => alive && setSrc(s), () => alive && setFailed(true));
    return () => void (alive = false);
  }, [item.id, item.exists, item.addedAt]);

  // No preview at all: a plain file glyph instead of an endless shimmer.
  if (failed)
    return (
      <div className="grid size-full place-items-center rounded-lg bg-current/10" aria-hidden>
        <svg viewBox="0 0 24 24" className="size-1/2 opacity-50" fill="none" stroke="currentColor" strokeWidth={1.6} strokeLinejoin="round">
          <path d="M6 3h8l4 4v14H6z" /><path d="M14 3v4h4" />
        </svg>
      </div>
    );
  if (!src) return <div className="size-full rounded-lg bg-current/10 animate-pulse" />;
  return <img src={src} alt="" draggable={false} className="size-full object-cover" />;
}

type Props = ReturnType<typeof useShelf> & { onDragOut: (active: boolean) => void };

export function Shelf({ items, error, remove, clear, setError, onDragOut }: Props) {
  const t = useT();
  const press = useRef<{ id: number; x: number; y: number } | null>(null);

  const onMouseMove = async (e: MouseEvent) => {
    const p = press.current;
    if (!p || e.buttons !== 1) return;
    if (Math.hypot(e.clientX - p.x, e.clientY - p.y) < DRAG_THRESHOLD) return;
    press.current = null;
    onDragOut(true);
    try {
      await shelf.dragOut([p.id]); // resolves after the user drops elsewhere
    } catch (err) {
      setError(String(err));
    } finally {
      onDragOut(false);
    }
  };

  if (items === null) return <p className="opacity-40">{t("shelf.loading")}</p>;

  return (
    <div className="flex h-full min-h-0 flex-col gap-2">
      <div className="flex items-center justify-between text-xs opacity-60">
        <span>{plural(t, "shelf.count", items.length)}</span>
        {items.length > 0 && (
          <button onClick={clear} className="rounded-full px-2 py-0.5 hover:bg-current/10">
            {t("shelf.clearAll")}
          </button>
        )}
      </div>
      {error && <p className="truncate text-xs text-red-400" title={error}>{error}</p>}
      {items.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-current/15 text-sm">
          <MascotSpot mood="hmm" />
          <span className="opacity-50">{t("shelf.empty")}</span>
        </div>
      ) : (
        <ul
          className="shelf-row soft-scroll flex min-h-0 flex-1 gap-2 overflow-x-auto overflow-y-hidden pb-1"
          onMouseMove={onMouseMove}
          onMouseUp={() => (press.current = null)}
        >
          {items.map((item) => (
            <li
              key={item.id}
              title={item.exists ? t("shelf.dragHint", { path: item.path }) : t("shelf.missing", { path: item.path })}
              onMouseDown={(e) => e.button === 0 && (press.current = { id: item.id, x: e.clientX, y: e.clientY })}
              className={`shelf-tile group relative flex shrink-0 flex-col items-center gap-1 rounded-xl p-1.5 hover:bg-current/10 ${item.exists ? "cursor-grab" : "opacity-40"}`}
            >
              <div className="shelf-thumb">
                {item.exists ? <Thumb item={item} /> : <div className="size-full rounded-lg bg-current/5" />}
              </div>
              <span className="w-full shrink-0 truncate text-center text-[11px] leading-4 opacity-80">{item.name}</span>
              <div className="absolute right-0.5 top-0.5 hidden gap-0.5 group-hover:flex">
                {item.exists && (
                  <IconButton label={t("shelf.reveal")} onClick={() => shelf.reveal(item.id).catch((e) => setError(String(e)))}>
                    <path d="M3 7h6l2 2h10v10H3z" />
                  </IconButton>
                )}
                <IconButton label={t("shelf.remove")} onClick={() => remove(item.id)}>
                  <path d="M6 6l12 12M18 6L6 18" />
                </IconButton>
              </div>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function IconButton({ label, onClick, children }: { label: string; onClick: () => void; children: React.ReactNode }) {
  return (
    <button
      aria-label={label}
      title={label}
      onMouseDown={(e) => e.stopPropagation()}
      onClick={(e) => (e.stopPropagation(), onClick())}
      className="grid size-5 place-items-center rounded-full bg-black/80 text-white/80 hover:bg-white hover:text-black"
    >
      <svg viewBox="0 0 24 24" className="size-3" fill="none" stroke="currentColor" strokeWidth={2.5} strokeLinecap="round">
        {children}
      </svg>
    </button>
  );
}

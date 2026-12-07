import type { Dispatch, ReactNode, SetStateAction } from "react";
import { convertApi, type ConvertOutcome, type ConvertTarget } from "../lib/ipc";
import { useT } from "../lib/i18n";
import { MascotSpot } from "../island/Keby";

const TARGETS: ConvertTarget[] = ["jpg", "png", "bmp", "tiff", "pdf"];
const name = (p: string) => p.split(/[\\/]/).pop() ?? p;

/**
 * A converted file waiting in the notch (`pending`), saved next to its original (`saved`), or a failure.
 * `progress` is set only while the file is still converting: 0..1, or null = amount unknown.
 */
export type ConvertItem = { id: number; source: string; pending: string | null; saved: string | null; error: string | null; progress?: number | null };

let nextId = 0;
/** One item per result. */
export function toItems(results: ConvertOutcome[]): ConvertItem[] {
  return results.map((r) => ({ id: nextId++, source: r.source, pending: r.output, saved: null, error: r.error }));
}

type Props = {
  enabled: boolean;
  target: ConvertTarget;
  onChange: (patch: { convertEnabled?: boolean; convertTarget?: ConvertTarget }) => void;
  busy: boolean;
  items: ConvertItem[];
  setItems: Dispatch<SetStateAction<ConvertItem[]>>;
  /** A result was saved to disk (the island adds it to the shelf). */
  onSaved: (path: string) => void;
};

/** Auto-convert: files dropped on the notch become `target`; results wait here until saved or deleted. */
export function Convert({ enabled, target, onChange, busy, items, setItems, onSaved }: Props) {
  const t = useT();
  const patch = (id: number, p: Partial<ConvertItem>) => setItems((list) => list.map((x) => (x.id === id ? { ...x, ...p } : x)));

  const save = async (it: ConvertItem) => {
    if (!it.pending) return;
    try {
      const saved = await convertApi.save(it.pending, it.source);
      patch(it.id, { pending: null, saved, error: null });
      onSaved(saved);
    } catch (e) {
      patch(it.id, { error: String(e) });
    }
  };
  const remove = async (it: ConvertItem) => {
    // A pending file is deleted; a saved one stays on disk, only the row goes.
    if (it.pending) await convertApi.discard(it.pending).catch(() => {});
    setItems((list) => list.filter((x) => x.id !== it.id));
  };
  const waiting = items.filter((x) => x.pending);
  const saveAll = async () => {
    for (const it of waiting) await save(it);
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-2">
      <div className="flex items-center gap-2 text-xs">
        <button
          role="switch"
          aria-checked={enabled}
          onClick={() => onChange({ convertEnabled: !enabled })}
          className="flex items-center gap-2 rounded-full py-0.5 pl-0.5 pr-2 hover:bg-current/10"
        >
          <span className={`relative h-4 w-7 rounded-full transition-colors ${enabled ? "bg-[rgb(var(--tint))]" : "bg-current/20"}`} aria-hidden>
            <span className={`absolute top-0.5 size-3 rounded-full bg-white shadow transition-[left] ${enabled ? "left-3.5" : "left-0.5"}`} />
          </span>
          <span className={enabled ? "" : "opacity-60"}>{t("convert.auto")}</span>
        </button>
        <div className="ml-auto flex gap-0.5" role="radiogroup" aria-label={t("convert.target")}>
          {TARGETS.map((f) => (
            <button
              key={f}
              role="radio"
              aria-checked={f === target}
              onClick={() => onChange({ convertTarget: f })}
              className={`rounded-full px-2 py-0.5 font-medium uppercase tracking-wide ${f === target ? "bg-current/15" : "opacity-50 hover:bg-current/10 hover:opacity-100"}`}
            >
              {f}
            </button>
          ))}
        </div>
      </div>

      {items.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 rounded-2xl border drop-frame border-dashed border-current/15 px-4 text-center text-sm">
          <MascotSpot mood="hmm" />
          <span className="flex items-center gap-2 opacity-50">{busy && <Spinner />}{busy ? t("convert.busy") : enabled ? t("convert.hintOn", { f: target.toUpperCase() }) : t("convert.hintOff")}</span>
        </div>
      ) : (
        <ul className="soft-scroll -mx-1 min-h-0 flex-1 overflow-y-auto">
          {items.map((it) =>
            it.progress !== undefined ? (
              <li key={it.id} className="flex items-center gap-2 rounded-lg px-1 py-0.5 text-xs" title={it.source}>
                <Spinner />
                <span className="min-w-0 flex-1 truncate opacity-70">{name(it.source)}</span>
                <ProgressBar value={it.progress} label={t("convert.busy")} />
              </li>
            ) : (
            <li key={it.id} className="group flex items-center gap-2 rounded-lg px-1 py-0.5 text-xs hover:bg-current/10" title={it.saved ?? it.source}>
              <span className={`size-1.5 shrink-0 rounded-full ${it.error ? "bg-red-400" : it.saved ? "bg-[rgb(var(--tint))]" : "bg-current/40"}`} aria-hidden />
              <span className="min-w-0 flex-1 truncate">{name(it.saved ?? it.pending ?? it.source)}</span>
              {it.error ? (
                <span className="max-w-[50%] truncate text-red-400" title={it.error}>{it.error}</span>
              ) : it.saved ? (
                <span className="shrink-0 text-[rgb(var(--tint))]">{t("convert.saved")}</span>
              ) : null}
              {it.pending && (
                <RowButton label={t("convert.save")} onClick={() => save(it)}>
                  <path d="M12 4v11m0 0-4-4m4 4 4-4M5 20h14" />
                </RowButton>
              )}
              <RowButton label={it.pending ? t("convert.delete") : t("convert.dismiss")} onClick={() => remove(it)}>
                <path d="M6 6l12 12M18 6L6 18" />
              </RowButton>
            </li>
            ),
          )}
        </ul>
      )}
      {waiting.length > 0 && (
        <div className="flex items-center gap-2">
          <p className="min-w-0 flex-1 truncate text-[11px] opacity-50">{t("convert.waiting")}</p>
          <button onClick={saveAll} className="shrink-0 rounded-full bg-[rgb(var(--tint)/0.2)] px-3 py-1 text-xs font-medium text-[rgb(var(--tint))] hover:bg-[rgb(var(--tint)/0.3)]">
            {waiting.length > 1 ? t("convert.saveAll", { n: waiting.length }) : t("convert.save")}
          </button>
        </div>
      )}
    </div>
  );
}

function Spinner() {
  return <span className="size-3 shrink-0 animate-spin rounded-full border-2 border-current/25 border-t-[rgb(var(--tint))]" aria-hidden />;
}

/** `value` 0..1, or null = working, amount unknown (pulses full width). */
function ProgressBar({ value, label }: { value: number | null; label: string }) {
  const pct = value === null ? undefined : Math.round(value * 100);
  return (
    <span role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct} className="h-1 w-16 shrink-0 overflow-hidden rounded-full bg-current/15">
      <span
        className={`block h-full rounded-full bg-[rgb(var(--tint))] transition-[width] duration-300 ${pct === undefined ? "animate-pulse" : ""}`}
        style={{ width: `${pct ?? 100}%` }}
      />
    </span>
  );
}

function RowButton({ label, onClick, children }: { label: string; onClick: () => void; children: ReactNode }) {
  return (
    <button aria-label={label} title={label} onClick={onClick} className="grid size-6 shrink-0 place-items-center rounded-full opacity-60 hover:bg-current/15 hover:opacity-100">
      <svg viewBox="0 0 24 24" className="size-3.5" fill="none" stroke="currentColor" strokeWidth={2.2} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
        {children}
      </svg>
    </button>
  );
}

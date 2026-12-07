import { useLayoutEffect, useRef, type KeyboardEvent } from "react";
import { useT } from "../lib/i18n";

const pad = (n: number) => String(n).padStart(2, "0");
const HOURS = Array.from({ length: 24 }, (_, i) => pad(i));
const MINUTES = Array.from({ length: 60 }, (_, i) => pad(i));

/** Picking the hour first starts at :00; picking the minute first starts at the current hour. */
export function withHour(value: string, hour: string): string {
  return `${hour}:${value.slice(3) || "00"}`;
}
export function withMinute(value: string, minute: string, now = new Date()): string {
  return `${value.slice(0, 2) || pad(now.getHours())}:${minute}`;
}

function Column({ label, options, selected, onPick }: { label: string; options: string[]; selected: string; onPick: (v: string) => void }) {
  const list = useRef<HTMLDivElement>(null);
  // Opens on the chosen value. Not scrollIntoView: that would scroll the panel too.
  useLayoutEffect(() => {
    const el = list.current;
    const on = el?.querySelector<HTMLElement>("[aria-pressed=true]");
    if (el && on) el.scrollTop = on.offsetTop - el.clientHeight / 2 + on.clientHeight / 2;
  }, []);
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-1" role="group" aria-label={label}>
      <span className="text-center text-xs opacity-60" aria-hidden>{label}</span>
      <div ref={list} className="soft-scroll relative min-h-0 flex-1 overflow-y-auto">
        {options.map((v) => (
          <button
            key={v}
            type="button"
            aria-pressed={v === selected}
            onClick={() => onPick(v)}
            className={`block h-7 w-full rounded-full text-center text-[13px] tabular-nums ${v === selected ? "bg-[rgb(var(--tint)/0.25)] font-semibold text-[rgb(var(--tint))]" : "hover:bg-current/10"}`}
          >
            {v}
          </button>
        ))}
      </div>
    </div>
  );
}

/**
 * Hour and minute lists inside the panel. Not the native picker: its popup is a separate
 * window, so the cursor entering it would count as leaving the island and close the panel.
 */
export function TimePicker({ value, onChange, onClose }: { value: string; onChange: (v: string) => void; onClose: () => void }) {
  const t = useT();
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.stopPropagation(); // closes the picker, not the island
      onClose();
    }
  };
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-1.5" onKeyDown={onKeyDown}>
      <div className="flex min-h-0 flex-1 gap-2">
        <Column label={t("cal.hour")} options={HOURS} selected={value.slice(0, 2)} onPick={(h) => onChange(withHour(value, h))} />
        <Column label={t("cal.minute")} options={MINUTES} selected={value.slice(3)} onPick={(m) => onChange(withMinute(value, m))} />
      </div>
      <div className="flex gap-2 text-xs">
        <button type="button" disabled={!value} onClick={() => (onChange(""), onClose())} className="flex-1 rounded-full bg-current/10 py-1 enabled:hover:bg-current/15 disabled:opacity-40">
          {t("cal.timeClear")}
        </button>
        <button type="button" onClick={onClose} className="flex-1 rounded-full bg-[rgb(var(--tint)/0.25)] py-1 font-medium hover:bg-[rgb(var(--tint)/0.35)]">
          {t("cal.timeDone")}
        </button>
      </div>
    </div>
  );
}

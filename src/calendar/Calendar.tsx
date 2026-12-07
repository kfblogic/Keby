import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import { tasksApi, type Task } from "../lib/ipc";
import { useLocale, useT } from "../lib/i18n";
import { TimePicker } from "./TimePicker";

/** Local calendar day as YYYY-MM-DD (toISOString would shift it by the UTC offset). */
export function iso(d: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

/** Six Sunday-first weeks containing the month (`month` is 0-based). */
export function monthGrid(year: number, month: number): Date[] {
  const start = 1 - new Date(year, month, 1).getDay();
  return Array.from({ length: 42 }, (_, i) => new Date(year, month, start + i));
}

const fromIso = (s: string) => new Date(`${s}T00:00:00`);

// Hovering away unmounts the panel; a half-typed task and the chosen day survive that (until the date changes).
const memo = { today: "", selected: "", draft: "", time: "" };

/** Open on today next time the tab mounts (a reminder is about today). */
export function showToday() {
  memo.selected = iso(new Date());
}

const Arrow = ({ back, label, onClick }: { back?: boolean; label: string; onClick: () => void }) => (
  <button aria-label={label} title={label} onClick={onClick} className="grid size-6 place-items-center rounded-full opacity-60 hover:bg-current/15 hover:opacity-100">
    <svg viewBox="0 0 24 24" className="size-3.5" fill="none" stroke="currentColor" strokeWidth={2.2} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d={back ? "m15 6-6 6 6 6" : "m9 6 6 6-6 6"} />
    </svg>
  </button>
);

const Bell = () => (
  <svg viewBox="0 0 24 24" className="size-3.5 shrink-0" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
    <path d="M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15zM10 20.5a2 2 0 0 0 4 0" />
  </svg>
);

/** Month on the left; the chosen day's tasks on the right. */
export function Calendar() {
  const t = useT();
  const locale = useLocale();
  const today = iso(new Date());
  if (memo.today !== today) Object.assign(memo, { today, selected: today, draft: "", time: "" });
  const [selected, setSelected] = useState(memo.selected);
  const [draft, setDraft] = useState(memo.draft);
  const [time, setTime] = useState(memo.time);
  const [pickingTime, setPickingTime] = useState(false);
  memo.selected = selected;
  memo.draft = draft;
  memo.time = time;
  const [cursor, setCursor] = useState(() => {
    const d = fromIso(selected);
    return { year: d.getFullYear(), month: d.getMonth() };
  });
  const [tasks, setTasks] = useState<Task[]>([]);
  const [error, setError] = useState<string | null>(null);

  const days = useMemo(() => monthGrid(cursor.year, cursor.month), [cursor]);
  const from = iso(days[0]);
  const to = iso(days[41]);

  const load = useCallback(
    () => tasksApi.list(from, to).then((l) => (setTasks(l), setError(null)), (e) => setError(String(e))),
    [from, to],
  );
  useEffect(() => {
    load();
  }, [load]);

  const act = (p: Promise<void>) => p.then(load, (e) => setError(String(e)));
  const shift = (by: number) => {
    const d = new Date(cursor.year, cursor.month + by, 1);
    setCursor({ year: d.getFullYear(), month: d.getMonth() });
  };
  const pick = (d: Date) => {
    setSelected(iso(d));
    if (d.getMonth() !== cursor.month) setCursor({ year: d.getFullYear(), month: d.getMonth() });
  };
  const add = (e: FormEvent) => {
    e.preventDefault();
    if (!draft.trim()) return;
    tasksApi.add(selected, draft, time || null).then(() => (setDraft(""), setTime(""), setPickingTime(false), load()), (err) => setError(String(err)));
  };

  // Ticks at once, so the check animates on the click rather than after the save; undone if the save fails.
  const tick = (id: number, done: boolean) => {
    const mark = (to: boolean) => setTasks((list) => list.map((x) => (x.id === id ? { ...x, done: to } : x)));
    mark(done);
    tasksApi.setDone(id, done).catch((e) => (mark(!done), setError(String(e))));
  };

  const dayTasks = tasks.filter((x) => x.date === selected);
  const doneCount = dayTasks.filter((x) => x.done).length;
  const heading = new Date(cursor.year, cursor.month, 1).toLocaleDateString(locale, { month: "long", year: "numeric" });

  return (
    <div className="grid h-full min-h-0 grid-cols-2 gap-4">
      <div className="flex min-h-0 flex-col">
        <div className="flex items-center">
          <span className="min-w-0 flex-1 truncate text-[15px] font-semibold capitalize" aria-live="polite">{heading}</span>
          <Arrow back label={t("cal.prev")} onClick={() => shift(-1)} />
          <Arrow label={t("cal.next")} onClick={() => shift(1)} />
        </div>
        <div className="grid grid-cols-7 py-1 text-center text-xs opacity-50" aria-hidden>
          {/* Jan 4 2026 is a Sunday. */}
          {days.slice(0, 7).map((_, i) => (
            <span key={i}>{new Date(2026, 0, 4 + i).toLocaleDateString(locale, { weekday: "narrow" })}</span>
          ))}
        </div>
        <div className="grid min-h-0 flex-1 grid-cols-7 grid-rows-6" role="group" aria-label={t("island.tab.calendar")}>
          {days.map((d) => {
            const key = iso(d);
            const inDay = tasks.filter((x) => x.date === key);
            const open = inDay.some((x) => !x.done);
            const active = key === selected;
            return (
              <button
                key={key}
                onClick={() => pick(d)}
                aria-pressed={active}
                aria-label={`${d.toLocaleDateString(locale, { dateStyle: "full" })}${inDay.length ? ` · ${t("cal.count", { n: inDay.length })}` : ""}`}
                className={`cal-day relative grid place-items-center rounded-full text-sm tabular-nums ${
                  active
                    ? "bg-[rgb(var(--tint)/0.25)] font-semibold text-[rgb(var(--tint))]"
                    : `hover:bg-current/10 ${key === today ? "font-semibold text-[rgb(var(--tint))]" : ""} ${d.getMonth() === cursor.month ? "" : "opacity-30"}`
                }`}
              >
                {d.getDate()}
                {inDay.length > 0 && (
                  <span className={`absolute bottom-0.5 size-1 rounded-full ${open ? "bg-[rgb(var(--tint))]" : "bg-current/40"}`} aria-hidden />
                )}
              </button>
            );
          })}
        </div>
      </div>

      <div className="flex min-h-0 min-w-0 flex-col gap-1.5">
        <div className="flex items-baseline gap-2 leading-6">
          <span className="min-w-0 flex-1 truncate text-[15px] font-semibold">
            {fromIso(selected).toLocaleDateString(locale, { weekday: "long", day: "numeric", month: "short" })}
          </span>
          {dayTasks.length > 0 && (
            <span className="shrink-0 text-xs tabular-nums opacity-60" aria-label={t("cal.progress", { done: doneCount, n: dayTasks.length })}>
              {doneCount}/{dayTasks.length}
            </span>
          )}
        </div>
        {error && <p className="truncate text-xs text-red-400" title={error}>{error}</p>}
        {pickingTime ? (
          <TimePicker value={time} onChange={setTime} onClose={() => setPickingTime(false)} />
        ) : dayTasks.length === 0 ? (
          <div className="flex min-h-0 flex-1 items-center justify-center rounded-2xl border border-dashed border-current/15 px-3 text-center text-[13px]">
            <span className="opacity-60">{t("cal.empty")}</span>
          </div>
        ) : (
          <ul className="soft-scroll -mx-1 min-h-0 flex-1 overflow-y-auto">
            {dayTasks.map((x) => (
              <li key={x.id} className="group flex items-start gap-1 rounded-lg px-1 hover:bg-current/10">
                <label className="task-row relative flex min-w-0 flex-1 cursor-pointer items-start gap-2 py-1.5 text-[13px] leading-5">
                  <input type="checkbox" checked={x.done} onChange={(e) => tick(x.id, e.target.checked)} className="sr-only" />
                  <span className="task-check" aria-hidden>
                    <svg viewBox="0 0 24 24"><path pathLength={1} d="m5 12.5 4.5 4.5L19 7.5" /></svg>
                  </span>
                  {x.time && (
                    <span className="flex shrink-0 items-center gap-1 tabular-nums text-[rgb(var(--tint))]" title={t("cal.remindAt", { time: x.time })} aria-label={t("cal.remindAt", { time: x.time })}>
                      <Bell />
                      {x.time}
                    </span>
                  )}
                  <span className="task-title min-w-0 break-words">{x.title}</span>
                </label>
                <button
                  aria-label={t("cal.delete", { title: x.title })}
                  title={t("clip.delete")}
                  onClick={() => act(tasksApi.remove(x.id))}
                  className="mt-1 grid size-5 shrink-0 place-items-center rounded-full opacity-0 hover:bg-current/15 hover:opacity-100 focus-visible:opacity-100 group-hover:opacity-60"
                >
                  <svg viewBox="0 0 24 24" className="size-3" fill="none" stroke="currentColor" strokeWidth={2.2} strokeLinecap="round" aria-hidden>
                    <path d="M6 6l12 12M18 6L6 18" />
                  </svg>
                </button>
              </li>
            ))}
          </ul>
        )}
        <form onSubmit={add} className="flex flex-col gap-1.5 text-[13px]">
          <div className="flex items-center gap-1 rounded-full bg-current/10 py-1 pl-3 pr-1 focus-within:bg-current/15">
          <input
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && draft && (e.stopPropagation(), setDraft(""))}
            maxLength={200}
            placeholder={t("cal.add")}
            aria-label={t("cal.add")}
            className="min-w-0 flex-1 bg-transparent caret-[rgb(var(--tint))] outline-none placeholder:opacity-60"
          />
          <button type="submit" aria-label={t("cal.add")} disabled={!draft.trim()} className="grid size-6 shrink-0 place-items-center rounded-full text-[rgb(var(--tint))] enabled:hover:bg-current/15 disabled:opacity-30">
            <svg viewBox="0 0 24 24" className="size-3.5" fill="none" stroke="currentColor" strokeWidth={2.4} strokeLinecap="round" aria-hidden>
              <path d="M12 5v14M5 12h14" />
            </svg>
          </button>
          </div>
          <button
            type="button"
            aria-expanded={pickingTime}
            onClick={() => setPickingTime(!pickingTime)}
            className="flex h-8 w-full items-center gap-2 rounded-full bg-current/10 px-3 hover:bg-current/15"
          >
            <Bell />
            <span className="min-w-0 flex-1 truncate text-left opacity-75">{t("cal.time")}</span>
            <span className={`shrink-0 tabular-nums ${time ? "font-semibold text-[rgb(var(--tint))]" : "opacity-50"}`}>{time || "--:--"}</span>
          </button>
        </form>
      </div>
    </div>
  );
}

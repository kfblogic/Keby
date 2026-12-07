import { useState, type FormEvent } from "react";
import { useT, type Key } from "../lib/i18n";
import { BREAK_MIN, clock, FOCUS_MIN, left, MAX_MIN, type Phase, useTimer } from "./useTimer";

export const PHASE_LABEL: Record<Phase, Key> = { focus: "timer.focus", break: "timer.break", custom: "timer.custom" };
export const DONE_LABEL: Record<Phase, Key> = { focus: "timer.focusDone", break: "timer.breakDone", custom: "timer.customDone" };

const BUTTON = "rounded-full px-3 py-1.5 text-xs font-medium";
const MAIN = `${BUTTON} bg-[rgb(var(--tint)/0.25)] hover:bg-[rgb(var(--tint)/0.35)]`;
const QUIET = `${BUTTON} bg-current/10 hover:bg-current/15`;

export function Timer({ timer, now }: { timer: ReturnType<typeof useTimer>; now: number }) {
  const t = useT();
  const [minutes, setMinutes] = useState("10");
  const { state, done } = timer;

  if (state) {
    const remaining = left(state, now);
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2">
        <span className="text-xs opacity-60">{t(PHASE_LABEL[state.phase])}</span>
        <span role="timer" className={`text-4xl font-semibold tabular-nums ${state.endsAt ? "" : "opacity-50"}`}>{clock(remaining)}</span>
        <div className="h-1 w-48 overflow-hidden rounded-full bg-current/10" aria-hidden>
          <div className="h-full rounded-full bg-[rgb(var(--tint))]" style={{ width: `${(remaining / state.totalMs) * 100}%` }} />
        </div>
        <div className="mt-1 flex gap-2">
          {state.endsAt ? (
            <button className={MAIN} onClick={timer.pause}>{t("timer.pause")}</button>
          ) : (
            <button className={MAIN} onClick={timer.resume}>{t("timer.resume")}</button>
          )}
          <button className={QUIET} onClick={timer.stop}>{t("timer.stop")}</button>
        </div>
      </div>
    );
  }

  const custom = Number(minutes);
  const valid = Number.isInteger(custom) && custom >= 1 && custom <= MAX_MIN;
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (valid) timer.start("custom", custom);
  };

  return (
    <div className="flex h-full flex-col items-center justify-center gap-3">
      {done && <p className="text-sm font-medium" role="status">{t(DONE_LABEL[done])}</p>}
      <div className="flex gap-2">
        {/* After a focus block, the break is the obvious next step (and the other way round). */}
        <button className={done === "focus" ? QUIET : MAIN} onClick={() => timer.start("focus", FOCUS_MIN)}>
          {t("timer.preset", { label: t("timer.focus"), n: FOCUS_MIN })}
        </button>
        <button className={done === "focus" ? MAIN : QUIET} onClick={() => timer.start("break", BREAK_MIN)}>
          {t("timer.preset", { label: t("timer.break"), n: BREAK_MIN })}
        </button>
      </div>
      <form onSubmit={submit} className="flex items-center gap-2 text-xs">
        <label className="flex items-center gap-1.5 rounded-full bg-current/10 px-3 py-1.5 focus-within:bg-current/15">
          <input
            type="number"
            min={1}
            max={MAX_MIN}
            value={minutes}
            onChange={(e) => setMinutes(e.target.value)}
            aria-label={t("timer.minutes")}
            className="w-10 bg-transparent text-right tabular-nums outline-none"
          />
          <span className="opacity-60">{t("timer.minutes")}</span>
        </label>
        <button type="submit" disabled={!valid} className={`${QUIET} disabled:opacity-40`}>{t("timer.start")}</button>
      </form>
    </div>
  );
}

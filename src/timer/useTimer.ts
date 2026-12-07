import { useEffect, useRef, useState } from "react";

export type Phase = "focus" | "break" | "custom";
/** Running: `endsAt` is set. Paused: `endsAt` is null and `leftMs` holds what remains. */
export type TimerState = { phase: Phase; totalMs: number; endsAt: number | null; leftMs: number };

export const FOCUS_MIN = 25;
export const BREAK_MIN = 5;
export const MAX_MIN = 600;

export function start(phase: Phase, minutes: number, now: number): TimerState {
  const totalMs = minutes * 60_000;
  return { phase, totalMs, endsAt: now + totalMs, leftMs: totalMs };
}

export const left = (s: TimerState, now: number) => (s.endsAt === null ? s.leftMs : Math.max(0, s.endsAt - now));
export const pause = (s: TimerState, now: number): TimerState => ({ ...s, endsAt: null, leftMs: left(s, now) });
export const resume = (s: TimerState, now: number): TimerState => ({ ...s, endsAt: now + s.leftMs });

/** "25:00", or "1:05:00" from an hour up. Rounds up, so it never reads 0:00 before the end. */
export function clock(ms: number): string {
  const total = Math.ceil(ms / 1000);
  const p = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(total / 3600);
  const m = Math.floor(total / 60) % 60;
  return h ? `${h}:${p(m)}:${p(total % 60)}` : `${m}:${p(total % 60)}`;
}

/** Two soft notes. A sound failure must not stop the finish toast. */
export function chime() {
  try {
    const ctx = new AudioContext();
    [0, 0.22].forEach((at, i) => {
      const osc = new OscillatorNode(ctx, { frequency: i ? 880 : 660 });
      const gain = new GainNode(ctx, { gain: 0 });
      gain.gain.linearRampToValueAtTime(0.15, ctx.currentTime + at + 0.02);
      gain.gain.linearRampToValueAtTime(0, ctx.currentTime + at + 0.2);
      osc.connect(gain).connect(ctx.destination);
      osc.start(ctx.currentTime + at);
      osc.stop(ctx.currentTime + at + 0.2);
    });
    setTimeout(() => void ctx.close(), 600);
  } catch {
    /* no audio device */
  }
}

/** Lives above the panel: closing it must not stop the countdown. `now` comes from the island's clock. */
// ponytail: state is in memory, a running timer ends with the app; persist endsAt if restarts mid-timer matter.
export function useTimer(now: number, onDone: (phase: Phase) => void) {
  const [state, setState] = useState<TimerState | null>(null);
  const [done, setDone] = useState<Phase | null>(null);
  const notify = useRef(onDone);
  notify.current = onDone;

  useEffect(() => {
    if (state?.endsAt && now >= state.endsAt) {
      setState(null);
      setDone(state.phase);
      chime();
      notify.current(state.phase);
    }
  }, [now, state]);

  return {
    state,
    done,
    start: (phase: Phase, minutes: number) => (setDone(null), setState(start(phase, minutes, Date.now()))),
    pause: () => setState((s) => s && pause(s, Date.now())),
    resume: () => setState((s) => s && resume(s, Date.now())),
    stop: () => setState(null),
  };
}

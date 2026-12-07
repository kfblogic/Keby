import { useEffect, useId, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Mood } from "../island/Keby";

const INK = "#2a1830";
const BODY = "M12 34C12 26 14 21 17 18C14 13 16 7 21 7C25 7 27 10 28 13C30.5 12.4 33.5 12.4 36 13C37 10 39 7 43 7C48 7 50 13 47 18C50 21 52 26 52 34C52 47 44 56 32 56C20 56 12 47 12 34Z";

const Line = ({ d, w = 2.6 }: { d: string; w?: number }) => <path d={d} fill="none" stroke={INK} strokeWidth={w} strokeLinecap="round" strokeLinejoin="round" />;
const Eye = ({ x, w = 7, h = 12 }: { x: number; w?: number; h?: number }) => (
  <>
    <rect x={x - w / 2} y={32 - h / 2} width={w} height={h} rx={w / 2} fill={INK} />
    <circle cx={x + w / 5} cy={32 - h / 4} r={1.2} fill="#fff" />
  </>
);
const heart = "c-5.2-3.6-5.8-8.2-3.1-9.5 1.4-.7 2.5 0 3.1 1.1.6-1.1 1.7-1.8 3.1-1.1 2.7 1.3 2.1 5.9-3.1 9.500z";

/** Same body at the same scale for every mood; the eyes carry the expression. */
const EYES: Record<Mood, ReactNode> = {
  idle: <g className="lamp-blink"><Eye x={25} /><Eye x={39} /></g>,
  vibe: <g className="lamp-blink"><Eye x={25} /><Eye x={39} /></g>,
  nom: <Line d="M21 28l5 3-5 3M43 28l-5 3 5 3" />,
  yay: <><path d={`M25 39${heart}`} fill="#ff4f86" /><path d={`M39 39${heart}`} fill="#ff4f86" /></>,
  whoa: <><Eye x={25} w={9.5} h={14} /><Eye x={39} w={9.5} h={14} /></>,
  hmm: <g transform="translate(2 -2)"><Eye x={25} /><Eye x={39} /></g>,
  oops: <Line d="M21 28l7 7M28 28l-7 7M36 28l7 7M43 28l-7 7" />,
  sleep: <Line d="M21 31q4 3.5 8 0M35 31q4 3.5 8 0" />,
};
const MOUTH: Partial<Record<Mood, ReactNode>> = {
  idle: <Line d="M29 42q3 2.4 6 0" w={2.2} />,
  vibe: <path d="M27 40.500h10c0 4.5-2.4 6.5-5 6.500s-5-2-5-6.500z" fill={INK} />,
  nom: <><ellipse cx="32" cy="44" rx="8.5" ry="7.5" fill={INK} /><path d="M26.5 47.500q5.5-3.5 11 0q-2.7 3-5.5 3t-5.5-3z" fill="#ff6f96" /></>,
  yay: <path d="M26.5 42h11c0 4.5-2.7 6.5-5.5 6.500s-5.5-2-5.5-6.500z" fill={INK} />,
  whoa: <ellipse cx="32" cy="46" rx="2.6" ry="3.2" fill={INK} />,
  hmm: <Line d="M29.5 44h5" w={2.2} />,
  oops: <Line d="M26 45q3-3 6 0t6 0" w={2.2} />,
  sleep: <ellipse className="lamp-yawn" cx="32" cy="43.5" rx="1.8" ry="1.4" fill={INK} />,
};
const CHEEKS: Mood[] = ["idle", "vibe", "yay", "sleep"];

/** Keby the night-light: silicone body lit from inside, living eyes that follow the cursor. */
export function KebyLamp({ mood, size = 32, className = "" }: { mood: Mood; size?: number; className?: string }) {
  const id = useId();
  return (
    <svg className={`lamp lamp-${mood} shrink-0 ${className}`} width={size} height={size} viewBox="8 3 48 56" overflow="visible" aria-hidden>
      <defs>
        <radialGradient id={id} cx="50%" cy="60%" r="62%">
          <stop offset="0" stopColor="#fff" />
          <stop offset=".38" style={{ stopColor: "color-mix(in srgb, rgb(var(--lamp, var(--tint))) 50%, #fff)" }} />
          <stop offset="1" style={{ stopColor: "rgb(var(--lamp, var(--tint)))" }} />
        </radialGradient>
      </defs>
      <g className="lamp-body">
        <path d={BODY} fill={`url(#${id})`} />
        <path d="M19 15c1-3 4-4 6-3M41 13c2 0 4 1 5 3" fill="none" stroke="#fff" strokeWidth="2" strokeLinecap="round" opacity=".7" />
        {CHEEKS.includes(mood) && (
          <g fill="#ff8fb1" opacity=".75">
            <ellipse cx="19.5" cy="40" rx="3.6" ry="2.3" />
            <ellipse cx="44.5" cy="40" rx="3.6" ry="2.3" />
          </g>
        )}
        {mood === "vibe" && (
          <g fill={INK}>
            <path d="M11 31C11 8 53 8 53 31" fill="none" stroke={INK} strokeWidth="3" />
            <rect x="7" y="27" width="8" height="13" rx="4" />
            <rect x="49" y="27" width="8" height="13" rx="4" />
          </g>
        )}
        <g className="lamp-look">{EYES[mood]}</g>
        {MOUTH[mood]}
        {mood === "sleep" && (
          <text className="lamp-z" x="50" y="14" fontSize="12" fontWeight="800" fill="currentColor">z</text>
        )}
      </g>
    </svg>
  );
}

/** Feeds the cursor position (from Rust; the window is click-through) to `.lamp-look` as a small offset. */
export function useLampEyes(on: boolean) {
  useEffect(() => {
    if (!on) return;
    const un = getCurrentWindow().listen<[number, number]>("island://cursor", ({ payload: [x, y] }) => {
      for (const look of document.querySelectorAll<SVGGElement>(".lamp-look")) {
        const box = look.getBoundingClientRect();
        const dx = x - (box.left + box.width / 2), dy = y - (box.top + box.height / 2);
        const n = Math.hypot(dx, dy) || 1, k = Math.min(1, n / 200);
        // viewBox units, so the glance is the same share of the face at every size.
        look.style.setProperty("--lx", `${(dx / n) * 4 * k}px`);
        look.style.setProperty("--ly", `${(dy / n) * 2.6 * k}px`);
      }
    });
    return () => void un.then((f) => f());
  }, [on]);
}

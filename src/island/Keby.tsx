import { createContext, useContext, type CSSProperties, type ReactNode } from "react";
import { KebyLamp } from "../v2/KebyLamp";

/**
 * Keby, the mascot: a tiny island come alive. Its ears echo the notch's ear
 * fillets, its body takes the current tint (album colour or emerald).
 * Geometry is copied from assets/mascot/keby.mjs (plain variants, no props).
 *
 * idle  — blinks and glances around      vibe — headphones, sways to the beat
 * nom   — mouth open for a dropped file  yay  — something copied / shelved
 * whoa  — a system indicator changed     hmm  — loading
 * oops  — error / offline                sleep — a long quiet spell
 */
export type Mood = "idle" | "vibe" | "nom" | "yay" | "whoa" | "hmm" | "oops" | "sleep";

const TINT = "rgb(var(--tint, 52 211 153))";
const BODY: CSSProperties = { fill: TINT };
const SHADE: CSSProperties = { fill: `color-mix(in srgb, ${TINT} 62%, black)` };
const LEAF: CSSProperties = { fill: `color-mix(in srgb, ${TINT} 40%, white)` };
const STEM = `color-mix(in srgb, ${TINT} 75%, black)`;
const INK = "#0b0b0c";
const CHEEK = "#ffa3bd";
const TONGUE = "#ff6f96";

const Ink = ({ d, w = 1.5 }: { d: string; w?: number }) => (
  <path d={d} style={{ stroke: INK }} strokeWidth={w} strokeLinecap="round" strokeLinejoin="round" fill="none" />
);

const SPROUT = {
  up: (
    <>
      <path d="M16 7.6V4.4" style={{ stroke: STEM }} strokeWidth="1.1" strokeLinecap="round" />
      <path d="M16 4.9C14.9 3 13.1 2.4 11.6 2.9C12.4 4.6 14.2 5.4 16 4.9Z" style={LEAF} />
      <path d="M16 4.5C16.6 2.3 18.5 1.1 20.6 1.3C20.1 3.4 18.2 4.7 16 4.5Z" style={LEAF} />
    </>
  ),
  droop: (
    <>
      <path d="M16 7.6V3.4" style={{ stroke: STEM }} strokeWidth="1.1" strokeLinecap="round" />
      <path d="M16 3.6C14.4 3.2 12.8 4.2 12.4 6.2C14.4 6.2 15.6 5.2 16 3.6Z" style={LEAF} />
      <path d="M16 3.4C17.8 2.8 19.4 3.9 19.8 5.9C17.8 6.1 16.4 5.1 16 3.4Z" style={LEAF} />
    </>
  ),
};

const CapsuleEyes = ({ dy = 0, dx = 0 }: { dy?: number; dx?: number }) => (
  <g className="keby-eyes">
    <rect x={10 + dx} y={12.4 + dy} width="3.3" height="5.6" rx="1.65" style={{ fill: INK }} />
    <rect x={18.7 + dx} y={12.4 + dy} width="3.3" height="5.6" rx="1.65" style={{ fill: INK }} />
    <circle cx={12.3 + dx} cy={13.9 + dy} r=".75" style={{ fill: "#fff" }} />
    <circle cx={21 + dx} cy={13.9 + dy} r=".75" style={{ fill: "#fff" }} />
  </g>
);
const HappyEyes = () => <Ink d="M9.9 16.6L11.65 14.6L13.4 16.6M18.6 16.6L20.35 14.6L22.1 16.6" w={1.6} />;
const OpenSmile = () => (
  <>
    <path d="M13.6 19.6H18.4C18.4 21.6 17.3 22.8 16 22.8C14.7 22.8 13.6 21.6 13.6 19.6Z" style={{ fill: INK }} />
    <path d="M14.6 22.2C15.2 21.4 16.8 21.4 17.4 22.2C16.9 22.6 15.1 22.6 14.6 22.2Z" style={{ fill: TONGUE }} />
  </>
);
const Dot = ({ cx, cy, r }: { cx: number; cy: number; r: number }) => <circle cx={cx} cy={cy} r={r} style={{ fill: INK }} />;
const Shine = ({ cx, cy, r }: { cx: number; cy: number; r: number }) => <circle cx={cx} cy={cy} r={r} style={{ fill: "#fff" }} />;

type Shape = { ears?: number; sprout?: "up" | "droop"; cheeks?: number; face: ReactNode };

const MOODS: Record<Mood, Shape> = {
  idle: { face: <><CapsuleEyes /><Ink d="M14.4 20.4Q16 21.8 17.6 20.4" w={1.4} /></> },
  vibe: {
    cheeks: 0.95,
    face: (
      <>
        <path d="M6.2 10.4C6.2 3.2 25.8 3.2 25.8 10.4" style={{ stroke: INK }} strokeWidth="1.5" fill="none" strokeLinecap="round" />
        <rect x="3.9" y="8.2" width="4" height="6.4" rx="2" style={{ fill: INK }} />
        <rect x="24.1" y="8.2" width="4" height="6.4" rx="2" style={{ fill: INK }} />
        <rect x="4.9" y="9.4" width="1.2" height="3.6" rx=".6" style={BODY} opacity=".7" />
        <HappyEyes />
        <OpenSmile />
      </>
    ),
  },
  nom: {
    ears: -0.6,
    face: (
      <>
        <Dot cx={11.6} cy={14.6} r={2.2} /><Dot cx={20.4} cy={14.6} r={2.2} />
        <Shine cx={12.4} cy={13.8} r={0.8} /><Shine cx={21.2} cy={13.8} r={0.8} />
        <ellipse cx="16" cy="20.9" rx="2.6" ry="2.4" style={{ fill: INK }} />
        <ellipse cx="16" cy="22.3" rx="1.6" ry=".9" style={{ fill: TONGUE }} />
      </>
    ),
  },
  yay: { cheeks: 1, ears: -0.4, face: <><HappyEyes /><OpenSmile /></> },
  whoa: {
    ears: -1,
    face: (
      <>
        <Dot cx={11.6} cy={15} r={1.9} /><Dot cx={20.4} cy={15} r={1.9} />
        <Shine cx={12.3} cy={14.3} r={0.7} /><Shine cx={21.1} cy={14.3} r={0.7} />
        <ellipse cx="16" cy="21" rx="1.2" ry="1.5" style={{ fill: INK }} />
        <Ink d="M9.8 11.4Q11.6 9.8 13.4 11M22.2 11.4Q20.4 9.8 18.6 11" w={1.2} />
      </>
    ),
  },
  hmm: { face: <><CapsuleEyes dy={-1.2} dx={0.9} /><Ink d="M14.6 20.8H17.4" w={1.4} /></> },
  oops: {
    sprout: "droop",
    cheeks: 0.6,
    ears: 0.8,
    face: (
      <>
        <rect x="10" y="14.2" width="3.3" height="4" rx="1.65" style={{ fill: INK }} />
        <rect x="18.7" y="14.2" width="3.3" height="4" rx="1.65" style={{ fill: INK }} />
        <Ink d="M9.8 13.2L13.2 11.9M22.2 13.2L18.8 11.9" w={1.2} />
        <Ink d="M14.4 21.6Q16 20.3 17.6 21.6" w={1.4} />
      </>
    ),
  },
  sleep: {
    sprout: "droop",
    ears: 0.6,
    face: (
      <>
        <Ink d="M9.6 16.2Q11.65 17.8 13.7 16.2M18.3 16.2Q20.35 17.8 22.4 16.2" />
        <ellipse cx="16" cy="21" rx=".9" ry=".7" style={{ fill: INK }} />
      </>
    ),
  },
};

export function KebyFace({ mood = "idle", className = "", style }: { mood?: Mood; className?: string; style?: CSSProperties }) {
  const { ears = 0, sprout = "up", cheeks = 0.85, face } = MOODS[mood];
  const ey = 8.8 + ears;
  return (
    <svg viewBox="0 0 32 28" overflow="visible" className={`keby keby-${mood} ${className}`} style={style} aria-hidden>
      <g className="keby-feet" style={SHADE}>
        <ellipse className="keby-foot-l" cx="10.6" cy="25.7" rx="2.7" ry="1.7" />
        <ellipse className="keby-foot-r" cx="21.4" cy="25.7" rx="2.7" ry="1.7" />
      </g>
      {/* Everything above the feet sways together (vibe). */}
      <g className="keby-sway">
        <g className="keby-sprout">{SPROUT[sprout]}</g>
        <g className="keby-body">
          <circle cx="8.6" cy={ey} r="4" style={BODY} />
          <circle cx="23.4" cy={ey} r="4" style={BODY} />
          <circle cx="8.6" cy={ey} r="1.9" style={SHADE} />
          <circle cx="23.4" cy={ey} r="1.9" style={SHADE} />
          <rect x="3" y="7" width="26" height="18.6" rx="9.3" style={BODY} />
          <path d="M5.6 14.2C5.9 11.4 7.6 9.4 10 8.8" style={{ stroke: "#fff" }} strokeOpacity=".45" strokeWidth="1.2" strokeLinecap="round" fill="none" />
        </g>
        <ellipse cx="7.6" cy="20.2" rx="2.3" ry="1.4" style={{ fill: CHEEK }} opacity={cheeks} />
        <ellipse cx="24.4" cy="20.2" rx="2.3" ry="1.4" style={{ fill: CHEEK }} opacity={cheeks} />
        {face}
      </g>
    </svg>
  );
}

/** Whether the mascot is on (Settings → mascot). Provided by the island. */
const MascotContext = createContext(false);
export const MascotProvider = MascotContext.Provider;
export const useMascot = () => useContext(MascotContext);

/** True under the V2 look: the same call sites draw Keby the night-light. */
const V2Context = createContext(false);
export const V2Provider = V2Context.Provider;

/** Keby standing still (toasts, HUD, drop, now playing, empty states). `size` = width in px. */
export function KebyBadge({ mood, size = 24, className = "" }: { mood: Mood; size?: number; className?: string }) {
  if (useContext(V2Context)) return <KebyLamp mood={mood} size={size} className={className} />;
  return <KebyFace mood={mood} className={`shrink-0 ${className}`} style={{ width: size, height: (size * 28) / 32 }} />;
}

/** A badge only when the mascot is on, for empty/error states. */
export function MascotSpot({ mood, size = 40 }: { mood: Mood; size?: number }) {
  const mascot = useMascot();
  // V2: the empty panel holds Keby itself (see .lamp-spot), calm rather than puzzled.
  if (useContext(V2Context)) return mascot ? <span className="lamp-spot"><KebyLamp mood={mood === "hmm" ? "idle" : mood} size={52} /></span> : null;
  return mascot ? <KebyBadge mood={mood} size={size} /> : null;
}

/** Keby wandering back and forth inside the compact pill's free space. */
export function WanderingKeby({ mood }: { mood: Mood }) {
  const still = mood === "sleep";
  if (useContext(V2Context)) return <span className="lamp-lane" aria-hidden><KebyLamp mood={mood} size={32} /></span>;
  return (
    <span className={`keby-lane ${still ? "keby-lane-still" : ""}`} aria-hidden>
      <span className="keby-walker">
        <span className="keby-facing">
          <KebyFace mood={mood} className="size-7" />
        </span>
        {still && (
          <span className="keby-z">
            <i>z</i>
            <i>z</i>
          </span>
        )}
      </span>
    </span>
  );
}

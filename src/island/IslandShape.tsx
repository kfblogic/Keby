import type { ReactNode } from "react";
import type { Theme } from "../lib/ipc";
import type { Pair } from "../lib/palette";

export const ANIM_MS = 260;
const EASE = "cubic-bezier(0.32, 0.72, 0, 1)";

type Props = {
  width: number;
  height: number;
  /** Bottom corner radius; the top edge is always flush with the screen. */
  radius: number;
  ear: number;
  theme: Theme;
  /** Gradient stops (left → right). */
  colors: Pair;
  opacity: number;
  animate: boolean;
  /** Detached pill `top` px below the screen edge: all corners round, no ears. */
  floating?: boolean;
  top?: number;
  /** Liquid glass; `glassTint` 0..1 = how much of `colors` shows through. */
  glass?: boolean;
  glassTint?: number;
  /** No ears: the auto-hide tab is thinner than they are tall. */
  bare?: boolean;
  className?: string;
  children?: ReactNode;
};

/**
 * The island's silhouette: square top, rounded bottom, and concave "ears" on
 * both sides so it reads as part of the screen's bezel. Shared by the real
 * island and the Settings preview so both are always the same object.
 */
export function IslandShape({ width, height, radius, ear, theme, colors, opacity, animate, floating = false, top = 0, glass = false, glassTint = 0, bare = false, className = "", children }: Props) {
  // Registered custom properties (styles.css) so a new song's colours glide in.
  const vars = { ["--c1" as string]: colors[0], ["--c2" as string]: colors[1], ["--glass-tint" as string]: glassTint };
  // Ears blend a solid fill into the bezel; a see-through or detached pill has none.
  const ears = !floating && !glass && !bare;
  const corners = floating ? `${radius}px` : `0 0 ${radius}px ${radius}px`;
  const motion = animate
    ? {
        // The colour stops glide slower than the shape, so a new song "washes" in.
        transition: `width ${ANIM_MS}ms ${EASE}, height ${ANIM_MS}ms ${EASE}, border-radius ${ANIM_MS}ms ${EASE}, --c1 900ms ease, --c2 900ms ease`,
      }
    : {};
  return (
    <div
      className={`absolute left-1/2 -translate-x-1/2 ${className}`}
      style={{ top, width, height, opacity, willChange: "width, height", ["--fill" as string]: "var(--c1)", ...vars, ...motion }}
    >
      {ears && <span
        aria-hidden
        className="absolute top-0"
        style={{ left: -ear, width: ear, height: ear, background: `radial-gradient(circle at 0 100%, transparent ${ear - 0.5}px, var(--c1) ${ear}px)` }}
      />}
      {ears && <span
        aria-hidden
        className="absolute top-0"
        style={{ right: -ear, width: ear, height: ear, background: `radial-gradient(circle at 100% 100%, transparent ${ear - 0.5}px, var(--c2) ${ear}px)` }}
      />}
      <div
        className={`island-fill relative size-full overflow-hidden ${glass ? "island-glass" : ""} ${theme === "light" ? "glass-light text-black" : "text-white"}`}
        style={{ borderRadius: corners, ...motion }}
      >
        {children}
      </div>
    </div>
  );
}

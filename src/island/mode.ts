export type IslandMode = "compact" | "expanded" | "drop";
/** What Rust sizes the hit area by: the modes, plus the auto-hide tab. */
export type ShapeMode = IslandMode | "hidden";

/** Auto-hide: the resting compact pill is only a thin tab. */
export const shapeOf = (mode: IslandMode, concealed: boolean): ShapeMode => (mode === "compact" && concealed ? "hidden" : mode);

export type IslandEvent =
  | "hoverEnter"
  | "hoverLeave"
  | "toggle"
  | "blur"
  | "escape"
  | "dragEnter"
  | "dragLeave"
  | "dropped";

export function nextMode(mode: IslandMode, event: IslandEvent): IslandMode {
  switch (event) {
    case "hoverEnter":
      return mode === "compact" ? "expanded" : mode;
    case "hoverLeave":
      return mode === "expanded" ? "compact" : mode;
    case "toggle":
      return mode === "expanded" ? "compact" : "expanded";
    case "blur":
    case "escape":
      return mode === "expanded" ? "compact" : mode;
    case "dragEnter":
      return "drop";
    case "dragLeave":
      return mode === "drop" ? "compact" : mode;
    case "dropped":
      return "expanded";
  }
}

export type Size = { width: number; height: number };
/** `top`: gap above the pill (0 = notch, flush with the screen edge; >0 = floating). */
/** `lyrics`: extra expanded width while the full lyrics are open. */
export type Layout = Record<ShapeMode, Size> & { ear: number; top: number; lyrics: number; calendar: Size };


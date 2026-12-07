import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getIslandLayout, setIslandMode, SETTINGS_EVENT } from "../lib/ipc";
import { nextMode, shapeOf, type IslandEvent, type IslandMode, type Layout } from "./mode";

// `right`: cursor on the island's right half (the convert zone, when shown).
type DragPayload =
  | { type: "enter"; paths: string[]; right: boolean }
  | { type: "over"; right: boolean }
  | { type: "leave" }
  | { type: "drop"; paths: string[]; right: boolean };

// Small delays so a cursor passing by doesn't open it and a brief exit doesn't close it.
const HOVER_OPEN_MS = 120;
const HOVER_CLOSE_MS = 350;

export function useIsland(onDrop: (paths: string[], right: boolean) => void, concealed: boolean) {
  const [layout, setLayout] = useState<Layout | null>(null);
  const [mode, setMode] = useState<IslandMode>("compact");
  const [error, setError] = useState<string | null>(null);
  const [dropRight, setDropRight] = useState(false);
  const modeRef = useRef<IslandMode>("compact");
  const concealedRef = useRef(concealed);
  concealedRef.current = concealed;
  // While dragging a shelf item out, focus moves to the drop target; stay open.
  const draggingOut = useRef(false);
  const onDropRef = useRef(onDrop);
  onDropRef.current = onDrop;

  // The native window is fixed-size; the pill animates purely in CSS. Rust only
  // needs the shape to know the pill's hit area (click-through elsewhere).
  const sync = useCallback(
    (m: IslandMode) => setIslandMode(shapeOf(m, concealedRef.current)).then(() => setError(null), (e) => setError(String(e))),
    [],
  );
  const transition = useCallback((to: IslandMode) => {
    if (modeRef.current === to) return;
    modeRef.current = to;
    setMode(to);
    void sync(to);
  }, [sync]);
  // Auto-hide toggled, or an alert came and went, without the mode changing.
  useEffect(() => void sync(modeRef.current), [concealed, sync]);

  const send = useCallback(
    (event: IslandEvent) => transition(nextMode(modeRef.current, event)),
    [transition],
  );

  const hoverTimer = useRef<number | undefined>(undefined);
  // Cursor over the pill right now (Rust-tracked), so auto-closing never yanks it away.
  const hovered = useRef(false);
  const hover = useCallback(
    (inside: boolean) => {
      hovered.current = inside;
      peeking.current = false; // the user took over
      window.clearTimeout(hoverTimer.current);
      hoverTimer.current = window.setTimeout(
        () => (inside || !draggingOut.current) && send(inside ? "hoverEnter" : "hoverLeave"),
        inside ? HOVER_OPEN_MS : HOVER_CLOSE_MS,
      );
    },
    [send],
  );

  useEffect(() => {
    const loadLayout = () =>
      getIslandLayout()
        .then(setLayout)
        .catch((e) => setError(String(e)));
    loadLayout();

    const unlisten = [
      getCurrentWindow().onFocusChanged(({ payload: focused }) => {
        if (!focused && !draggingOut.current) send("blur");
      }),
      // Geometry may change from the Settings window.
      getCurrentWindow().listen(SETTINGS_EVENT, loadLayout),
      // Global shortcut (Settings > Shortcuts).
      getCurrentWindow().listen("island://toggle", () => send("toggle")),
      // Rust tracks the cursor against the pill (DOM mouseenter can't fire while
      // the window is click-through).
      getCurrentWindow().listen<boolean>("island://hover", ({ payload }) => hover(payload)),
      // Emitted by src-tauri/src/dropzone.rs (wry's own drop events don't fire on Windows).
      getCurrentWindow().listen<DragPayload>("island://drag", ({ payload }) => {
        if (payload.type === "enter") {
          setDropRight(payload.right);
          send("dragEnter");
        } else if (payload.type === "over") setDropRight(payload.right);
        else if (payload.type === "leave") send("dragLeave");
        else if (payload.type === "drop") {
          onDropRef.current(payload.paths, payload.right);
          send("dropped");
        }
      }),
    ];
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && send("escape");
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      unlisten.forEach((p) => p.then((f) => f()));
    };
  }, [send, hover]);

  const setDraggingOut = useCallback(
    (v: boolean) => {
      draggingOut.current = v;
      // The cursor ended up over another app; close unless it comes back (the hover event reopens).
      if (!v) hover(false);
    },
    [hover],
  );

  /** Open without hover (e.g. a notification); closes after `ms` unless the cursor is on it. */
  const peeking = useRef(false);
  const peek = useCallback(
    (ms: number) => {
      // Opened by a previous peek and not touched since: just keep it open longer.
      const again = peeking.current && modeRef.current === "expanded" && !hovered.current;
      if (modeRef.current !== "compact" && !again) return false;
      if (!again) send("toggle");
      peeking.current = true;
      window.clearTimeout(hoverTimer.current);
      hoverTimer.current = window.setTimeout(() => !hovered.current && send("hoverLeave"), ms);
      return true;
    },
    [send],
  );

  return { layout, mode, shape: shapeOf(mode, concealed), error, dropRight, send, hover, peek, setDraggingOut };
}

// Converts a keydown into the accelerator format Rust's global-hotkey parser
// accepts ("Ctrl+Alt+K", "Shift+F5", "Ctrl+Space").

const MODIFIER_KEYS = new Set(["Control", "Alt", "Shift", "Meta", "AltGraph", "OS"]);

type KeyLike = Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">;

export type Recorded =
  | { kind: "pending"; modifiers: string } // only modifiers held so far
  | { kind: "invalid"; reason: "rec.badKey" | "rec.needModifier" } // i18n keys
  | { kind: "ok"; shortcut: string };

export function recordShortcut(e: KeyLike): Recorded {
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(
    Boolean,
  ) as string[];
  if (MODIFIER_KEYS.has(e.key)) return { kind: "pending", modifiers: mods.join("+") };

  const key = e.code.replace(/^Key/, "").replace(/^Digit/, "");
  if (!key || key === "Unidentified") return { kind: "invalid", reason: "rec.badKey" };
  const isFn = /^F([1-9]|1[0-9]|2[0-4])$/.test(key);
  // A bare letter would hijack normal typing everywhere in Windows.
  if (!isFn && !mods.some((m) => m !== "Shift")) {
    return { kind: "invalid", reason: "rec.needModifier" };
  }
  return { kind: "ok", shortcut: [...mods, key].join("+") };
}

/** "Ctrl+Alt+K" -> ["Ctrl", "Alt", "K"] for keycap rendering. */
export const shortcutKeys = (s: string) => (s ? s.split("+") : []);

import { describe, expect, it } from "vitest";
import { recordShortcut } from "./shortcut";

const key = (code: string, key: string, mods: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>> = {}) => ({
  code,
  key,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

describe("recordShortcut", () => {
  it("builds the accelerator Rust parses", () => {
    expect(recordShortcut(key("KeyK", "k", { ctrlKey: true, altKey: true }))).toEqual({ kind: "ok", shortcut: "Ctrl+Alt+K" });
    expect(recordShortcut(key("Digit1", "1", { metaKey: true }))).toEqual({ kind: "ok", shortcut: "Super+1" });
    expect(recordShortcut(key("Space", " ", { ctrlKey: true, shiftKey: true }))).toEqual({ kind: "ok", shortcut: "Ctrl+Shift+Space" });
  });

  it("waits while only modifiers are held", () => {
    expect(recordShortcut(key("ControlLeft", "Control", { ctrlKey: true }))).toEqual({ kind: "pending", modifiers: "Ctrl" });
  });

  it("refuses shortcuts that would hijack typing, but allows function keys", () => {
    expect(recordShortcut(key("KeyK", "k")).kind).toBe("invalid");
    expect(recordShortcut(key("KeyK", "K", { shiftKey: true })).kind).toBe("invalid");
    expect(recordShortcut(key("F9", "F9"))).toEqual({ kind: "ok", shortcut: "F9" });
  });
});

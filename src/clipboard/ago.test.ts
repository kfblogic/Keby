import { describe, expect, it } from "vitest";
import { translate, type Key, type Vars } from "../lib/i18n";
import { ago, quickIndex } from "./Clipboard";

const en = (k: Key, v?: Vars) => translate("en", k, v);

describe("quickIndex", () => {
  const press = (key: string, mods = {}) => ({ key, ctrlKey: false, altKey: false, metaKey: false, ...mods });
  it("maps 1-9 to rows", () => {
    expect(quickIndex(press("1"))).toBe(0);
    expect(quickIndex(press("9"))).toBe(8);
  });
  it("ignores other keys and held modifiers", () => {
    expect(quickIndex(press("0"))).toBeNull();
    expect(quickIndex(press("a"))).toBeNull();
    expect(quickIndex(press("1", { ctrlKey: true, altKey: true }))).toBeNull();
  });
});
const id = (k: Key, v?: Vars) => translate("id", k, v);

describe("ago", () => {
  const now = 1_000_000 * 1000;
  it("formats compact relative times", () => {
    expect(ago(1_000_000 - 5, en, now)).toBe("now");
    expect(ago(1_000_000 - 120, en, now)).toBe("2m");
    expect(ago(1_000_000 - 7200, id, now)).toBe("2j");
    expect(ago(1_000_000 - 3 * 86400, en, now)).toBe("3d");
    // Clock skew (item from the "future") never shows a negative.
    expect(ago(1_000_000 + 50, en, now)).toBe("now");
  });
});

import { describe as group, expect, it } from "vitest";
import { _dicts, translate, type Key, type Vars } from "./i18n";
import { describe, explain, temp, updatedAgo, weekday } from "./weather";

const en = (k: Key, v?: Vars) => translate("en", k, v);
const id = (k: Key, v?: Vars) => translate("id", k, v);

group("weather helpers", () => {
  it("maps WMO codes", () => {
    expect(describe(0).sky).toBe("clear");
    expect(en(describe(3).label)).toBe("Overcast");
    expect(describe(63).sky).toBe("rain");
    expect(en(describe(81).label)).toBe("Showers");
    expect(describe(75).sky).toBe("snow");
    expect(describe(96).sky).toBe("storm");
    expect(id(describe(42).label)).toBe("Nggak diketahui");
  });

  it("converts units without refetching", () => {
    expect(temp(27.4, "c")).toBe("27°");
    expect(temp(0, "f")).toBe("32°");
    expect(temp(-40, "f")).toBe("-40°");
    expect(temp(27.4, "c", true)).toBe("27°C");
    expect(temp(27.4, "f", true)).toBe("81°F");
  });

  it("labels days and freshness in both languages", () => {
    expect(weekday("2026-10-27", 0, id, "id-ID")).toBe("Hari ini");
    expect(weekday("2026-10-28", 1, en, "en-GB")).toBe("Wed");
    expect(updatedAgo(1000, en, 1000 * 1000 + 30_000)).toBe("Updated just now");
    expect(updatedAgo(1000, id, (1000 + 7200) * 1000)).toBe("Diperbarui 2 jam lalu");
  });

  it("explains problems", () => {
    expect(explain({ kind: "locationOff" }, en).fixInWindows).toBe(true);
    expect(explain({ kind: "network", message: "no internet connection" }, en).text).toBe("Offline: no internet connection.");
  });
});

group("i18n", () => {
  it("every Indonesian string is filled and keeps the same placeholders", () => {
    for (const k of Object.keys(_dicts.en) as Key[]) {
      expect(_dicts.id[k], k).toBeTruthy();
      const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join();
      expect(vars(_dicts.id[k]), k).toBe(vars(_dicts.en[k]));
    }
  });

  it("interpolates", () => {
    expect(translate("id", "clip.noMatch", { q: "abc" })).toBe("Nggak ada yang cocok sama “abc”");
  });
});

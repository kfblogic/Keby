import { describe, expect, it } from "vitest";
import { PRESET_IDS } from "../lib/palette";
import { inkContrast, lampGround, lampLift, lampTint, tintForTheme } from "./lamp";

describe("lampTint", () => {
  it("is always bright enough for dark ink on it", () => {
    for (const p of PRESET_IDS) expect(inkContrast(lampTint(p)), p).toBeGreaterThanOrEqual(4.5);
  });
  it("falls back to amber for a grey preset", () => {
    expect(lampTint("midnight")).toBe("255 179 71");
  });
  it("uses the custom colours", () => {
    expect(lampTint("custom", ["#7c3aed", "#7c3aed"])).not.toBe(lampTint("aurora"));
  });
});

describe("lampLift", () => {
  it("lights up a murky cover colour, keeping its hue family", () => {
    const lifted = lampLift("120 30 80");
    expect(inkContrast(lifted)).toBeGreaterThanOrEqual(4.5);
    const [r, g, b] = lifted.split(" ").map(Number);
    expect(r).toBeGreaterThan(b);
    expect(b).toBeGreaterThan(g);
  });
  it("gives a grey cover the amber lamp", () => {
    expect(lampLift("120 120 120")).toBe("255 179 71");
  });
});

describe("default ground", () => {
  it("stays plum (red over green) whatever the preset, with no song playing", () => {
    for (const p of PRESET_IDS) {
      const [g] = lampGround({ theme: "dark", preset: p, followMusic: false, cover: null });
      const [r, gr, b] = [1, 3, 5].map((i) => parseInt(g.slice(i, i + 2), 16));
      expect(Math.max(r, gr, b), p).toBeLessThan(48);
      expect(b, p).toBeGreaterThanOrEqual(gr);
    }
  });
});

it("keeps Midnight black with no song", () => {
  expect(lampGround({ theme: "dark", preset: "midnight", followMusic: false, cover: null })[0]).toBe("#0b0a0d");
});

describe("theme and ground", () => {
  it("darkens the tint only on the light theme", () => {
    expect(tintForTheme("200 100 50", "dark")).toBe("200 100 50");
    expect(tintForTheme("200 100 50", "light")).toBe("110 55 28");
  });
  it("has no gradient: both stops are the same flat colour", () => {
    const [a, b] = lampGround({ theme: "dark", preset: "aurora", followMusic: false, cover: null });
    expect(a).toBe(b);
    expect(a).toMatch(/^#[0-9a-f]{6}$/);
  });
});

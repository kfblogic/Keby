import { describe, expect, it } from "vitest";
import { PRESETS, contrastWithWhite, customPair, deepen, islandColors, pairFromPixels, pastel } from "./palette";

describe("island palette", () => {
  it("every preset and every deepened colour keeps white text above AA", () => {
    for (const [a, b] of Object.values(PRESETS)) {
      expect(contrastWithWhite(a)).toBeGreaterThan(7);
      expect(contrastWithWhite(b)).toBeGreaterThan(7);
    }
    // Worst case: pure green is the brightest hue at a given channel max.
    expect(contrastWithWhite(deepen([0, 255, 0]))).toBeGreaterThan(4.5);
  });

  it("takes the left and right halves of the cover", () => {
    // 2x1 image: red pixel left, blue pixel right.
    const px = new Uint8ClampedArray([220, 20, 20, 255, 20, 20, 220, 255]);
    expect(pairFromPixels(px, 2)).toEqual(["#500707", "#070750"]);
    // A grey cover has no usable colour.
    expect(pairFromPixels(new Uint8ClampedArray([128, 128, 128, 255, 90, 90, 90, 255]), 2)).toBeNull();
  });

  it("custom colours of any brightness come out deep enough for white text", () => {
    for (const c of customPair(["#ffff00", "#ffffff"])) expect(contrastWithWhite(c)).toBeGreaterThan(4.5);
    expect(islandColors({ theme: "dark", preset: "custom", custom: ["#ff0000", "#0000ff"], followMusic: false, cover: null })).toEqual(["#500000", "#000050"]);
  });

  it("falls back to the preset and softens for the light theme", () => {
    expect(islandColors({ theme: "dark", preset: "ocean", followMusic: true, cover: null })).toEqual(PRESETS.ocean);
    const light = pastel(PRESETS.aurora);
    for (const c of light) expect(contrastWithWhite(c)).toBeLessThan(1.5); // near-white, black text reads
  });
});

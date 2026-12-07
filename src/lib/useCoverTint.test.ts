import { describe, expect, it } from "vitest";
import { FALLBACK_TINT, tintFromPixels } from "./useCoverTint";

const px = (...rgba: number[][]) => new Uint8ClampedArray(rgba.flat());

describe("tintFromPixels", () => {
  it("ignores grey/black/transparent pixels and lifts dark colours", () => {
    const t = tintFromPixels(px([0, 0, 0, 255], [128, 128, 128, 255], [200, 0, 0, 0], [100, 20, 20, 255]));
    expect(t).toBe("170 34 34");
  });
  it("falls back when the cover has no colour", () => {
    expect(tintFromPixels(px([10, 10, 10, 255], [240, 240, 240, 255]))).toBe(FALLBACK_TINT);
  });
  it("keeps already-bright colours", () => {
    expect(tintFromPixels(px([250, 120, 30, 255]))).toBe("250 120 30");
  });
});

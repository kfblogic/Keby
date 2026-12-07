import { describe, expect, it } from "vitest";
import { clock, left, pause, resume, start } from "./useTimer";

describe("timer", () => {
  it("formats minutes and hours, rounding up", () => {
    expect(clock(25 * 60_000)).toBe("25:00");
    expect(clock(1)).toBe("0:01");
    expect(clock(0)).toBe("0:00");
    expect(clock(65 * 60_000)).toBe("1:05:00");
  });

  it("counts down from the end time and stops at zero", () => {
    const s = start("focus", 25, 1000);
    expect(left(s, 1000)).toBe(25 * 60_000);
    expect(left(s, 61_000)).toBe(24 * 60_000);
    expect(left(s, 1000 + 26 * 60_000)).toBe(0);
  });

  it("a pause holds the time left, a resume moves the end", () => {
    const paused = pause(start("break", 5, 0), 60_000);
    expect(paused.endsAt).toBeNull();
    expect(left(paused, 999_999)).toBe(4 * 60_000);
    const running = resume(paused, 100_000);
    expect(running.endsAt).toBe(100_000 + 4 * 60_000);
  });
});

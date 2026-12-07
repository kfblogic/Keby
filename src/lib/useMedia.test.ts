import { describe, expect, it } from "vitest";
import type { NowPlaying } from "./ipc";
import { formatTime, livePosition } from "./useMedia";

const np = (over: Partial<NowPlaying>): NowPlaying => ({
  app: "Spotify",
  title: "t",
  artist: "a",
  album: "",
  playing: true,
  canPlayPause: true,
  canNext: true,
  canPrevious: true,
  positionMs: 10_000,
  durationMs: 200_000,
  positionAt: 1_000_000,
  trackKey: "k",
  ...over,
});

describe("livePosition", () => {
  it("advances while playing, holds while paused, clamps to duration", () => {
    expect(livePosition(np({}), 1_005_000)).toBe(15_000);
    expect(livePosition(np({ playing: false }), 1_005_000)).toBe(10_000);
    expect(livePosition(np({}), 9_999_999_999)).toBe(200_000);
    // Live streams report no duration: no clamp, never negative.
    expect(livePosition(np({ durationMs: 0, positionAt: 2_000_000 }), 1_000_000)).toBe(0);
  });
});

describe("formatTime", () => {
  it("formats m:ss and h:mm:ss", () => {
    expect(formatTime(0)).toBe("0:00");
    expect(formatTime(65_000)).toBe("1:05");
    expect(formatTime(3_725_000)).toBe("1:02:05");
  });
});

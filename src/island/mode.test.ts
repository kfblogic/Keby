import { describe, expect, it } from "vitest";
import { nextMode, shapeOf } from "./mode";

describe("nextMode", () => {
  it("opens on hover and closes on leave", () => {
    expect(nextMode("compact", "hoverEnter")).toBe("expanded");
    expect(nextMode("expanded", "hoverLeave")).toBe("compact");
    // Hover must not interrupt an in-progress file drag.
    expect(nextMode("drop", "hoverEnter")).toBe("drop");
    expect(nextMode("drop", "hoverLeave")).toBe("drop");
  });

  it("toggles compact <-> expanded", () => {
    expect(nextMode("compact", "toggle")).toBe("expanded");
    expect(nextMode("expanded", "toggle")).toBe("compact");
  });

  it("collapses only expanded on blur/escape", () => {
    expect(nextMode("expanded", "blur")).toBe("compact");
    expect(nextMode("expanded", "escape")).toBe("compact");
    expect(nextMode("drop", "blur")).toBe("drop");
  });

  it("handles a drag lifecycle", () => {
    const enter = nextMode("compact", "dragEnter");
    expect(enter).toBe("drop");
    expect(nextMode(enter, "dragLeave")).toBe("compact");
    expect(nextMode(enter, "dropped")).toBe("expanded");
  });
});

describe("shapeOf", () => {
  it("shrinks only the resting compact pill when concealed", () => {
    expect(shapeOf("compact", true)).toBe("hidden");
    expect(shapeOf("compact", false)).toBe("compact");
    expect(shapeOf("expanded", true)).toBe("expanded");
    expect(shapeOf("drop", true)).toBe("drop");
  });
});

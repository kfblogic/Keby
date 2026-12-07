import { describe, expect, it } from "vitest";
import { iso, monthGrid } from "./Calendar";

describe("monthGrid", () => {
  it("starts on the Sunday on or before the 1st and covers six weeks", () => {
    const days = monthGrid(2026, 10); // Nov 2026: the 1st is a Sunday
    expect(days).toHaveLength(42);
    expect(iso(days[0])).toBe("2026-11-01");
    expect(iso(days[41])).toBe("2026-12-12");
    expect(iso(monthGrid(2026, 11)[0])).toBe("2026-11-29"); // Dec 1 is a Tuesday
  });
  it("handles leap February across a year boundary", () => {
    const days = monthGrid(2028, 1).map(iso);
    expect(days).toContain("2028-02-29");
    expect(iso(monthGrid(2027, 0)[0])).toBe("2026-12-27");
  });
});

describe("iso", () => {
  it("uses the local day, even just after midnight", () => {
    expect(iso(new Date(2026, 10, 2, 0, 5))).toBe("2026-11-02");
  });
});

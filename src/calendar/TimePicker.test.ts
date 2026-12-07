import { describe, expect, it } from "vitest";
import { withHour, withMinute } from "./TimePicker";

describe("time picker", () => {
  it("keeps the other half of the time", () => {
    expect(withHour("09:30", "14")).toBe("14:30");
    expect(withMinute("09:30", "05")).toBe("09:05");
  });

  it("fills in the missing half when nothing is set yet", () => {
    expect(withHour("", "14")).toBe("14:00");
    expect(withMinute("", "05", new Date(2026, 10, 5, 7, 0))).toBe("07:05");
  });
});

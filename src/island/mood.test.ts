import { describe, expect, it } from "vitest";
import { pickMood, type MoodInput } from "./mood";

const calm: MoodInput = { mode: "compact", hud: false, toast: false, playing: false, loading: false, error: false, asleep: false };
const all: MoodInput = { mode: "drop", hud: true, toast: true, playing: true, loading: true, error: true, asleep: true };

describe("pickMood", () => {
  it("is idle when nothing happens", () => {
    expect(pickMood(calm)).toBe("idle");
    expect(pickMood({ ...calm, mode: "expanded" })).toBe("idle");
  });

  it("maps each state on its own", () => {
    expect(pickMood({ ...calm, mode: "drop" })).toBe("nom");
    expect(pickMood({ ...calm, hud: true })).toBe("whoa");
    expect(pickMood({ ...calm, toast: true })).toBe("yay");
    expect(pickMood({ ...calm, error: true })).toBe("oops");
    expect(pickMood({ ...calm, loading: true })).toBe("hmm");
    expect(pickMood({ ...calm, playing: true })).toBe("vibe");
    expect(pickMood({ ...calm, asleep: true })).toBe("sleep");
  });

  it("follows the priority order", () => {
    // Peel the winner off one by one: drop > hud > toast > error > loading > playing > asleep.
    const order: [keyof MoodInput, string][] = [
      ["mode", "nom"], ["hud", "whoa"], ["toast", "yay"], ["error", "oops"], ["loading", "hmm"], ["playing", "vibe"], ["asleep", "sleep"],
    ];
    let s = { ...all };
    for (const [key, mood] of order) {
      expect(pickMood(s)).toBe(mood);
      s = { ...s, [key]: key === "mode" ? "compact" : false };
    }
    expect(pickMood(s)).toBe("idle");
  });
});

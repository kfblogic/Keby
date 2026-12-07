import type { Mood } from "./Keby";
import type { IslandMode } from "./mode";

export type MoodInput = {
  mode: IslandMode;
  hud: boolean;
  toast: boolean;
  playing: boolean;
  loading: boolean;
  error: boolean;
  asleep: boolean;
};

/** Keby's expression for the island's state, most urgent first. */
export function pickMood(s: MoodInput): Mood {
  if (s.mode === "drop") return "nom";
  if (s.hud) return "whoa";
  if (s.toast) return "yay";
  if (s.error) return "oops";
  if (s.loading) return "hmm";
  if (s.playing) return "vibe";
  if (s.asleep) return "sleep";
  return "idle";
}

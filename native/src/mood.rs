//! Keby's expression for the island's state. Port of src/island/mood.ts; keep the two in step.

use crate::mode::IslandMode;

/// Faces so far: `Idle`, `Sleep`, `Vibe` (music) and `Hmm` (an empty Music view). The rest arrive
/// with the features that raise them (HUD, toasts, errors, loading, drop).
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Idle,
    Vibe,
    Nom,
    Yay,
    Whoa,
    Hmm,
    Oops,
    Sleep,
}

impl Mood {
    /// The name the Slint `Lamp` switches its face on.
    pub fn name(self) -> &'static str {
        match self {
            Mood::Idle => "idle",
            Mood::Vibe => "vibe",
            Mood::Nom => "nom",
            Mood::Yay => "yay",
            Mood::Whoa => "whoa",
            Mood::Hmm => "hmm",
            Mood::Oops => "oops",
            Mood::Sleep => "sleep",
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MoodInput {
    pub drop: bool,
    pub hud: bool,
    pub toast: bool,
    pub playing: bool,
    pub loading: bool,
    pub error: bool,
    pub asleep: bool,
}

impl MoodInput {
    pub fn new(mode: IslandMode, asleep: bool) -> Self {
        Self { drop: mode == IslandMode::Drop, asleep, ..Self::default() }
    }
}

/// Most urgent first.
pub fn pick_mood(s: MoodInput) -> Mood {
    if s.drop {
        Mood::Nom
    } else if s.hud {
        Mood::Whoa
    } else if s.toast {
        Mood::Yay
    } else if s.error {
        Mood::Oops
    } else if s.loading {
        Mood::Hmm
    } else if s.playing {
        Mood::Vibe
    } else if s.asleep {
        Mood::Sleep
    } else {
        Mood::Idle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_when_nothing_happens_and_sleep_after_a_quiet_spell() {
        assert_eq!(pick_mood(MoodInput::default()), Mood::Idle);
        assert_eq!(pick_mood(MoodInput::new(IslandMode::Expanded, false)), Mood::Idle);
        assert_eq!(pick_mood(MoodInput::new(IslandMode::Compact, true)), Mood::Sleep);
        assert_eq!(pick_mood(MoodInput::new(IslandMode::Drop, false)), Mood::Nom);
    }

    #[test]
    fn follows_the_priority_order() {
        // Peel the winner off one by one: drop > hud > toast > error > loading > playing > asleep.
        let mut s = MoodInput { drop: true, hud: true, toast: true, playing: true, loading: true, error: true, asleep: true };
        let order = [Mood::Nom, Mood::Whoa, Mood::Yay, Mood::Oops, Mood::Hmm, Mood::Vibe, Mood::Sleep];
        let peel: [fn(&mut MoodInput); 7] = [
            |s| s.drop = false,
            |s| s.hud = false,
            |s| s.toast = false,
            |s| s.error = false,
            |s| s.loading = false,
            |s| s.playing = false,
            |s| s.asleep = false,
        ];
        for (mood, peel) in order.into_iter().zip(peel) {
            assert_eq!(pick_mood(s), mood);
            peel(&mut s);
        }
        assert_eq!(pick_mood(s), Mood::Idle);
    }
}

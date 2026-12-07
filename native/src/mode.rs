//! Island mode machine. Port of src/island/mode.ts; keep the two in step until the cutover.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandMode {
    Compact,
    Expanded,
    Drop,
}

/// Only hover is wired so far; the rest arrive with the features that raise them.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandEvent {
    HoverEnter,
    HoverLeave,
    Toggle,
    Blur,
    Escape,
    DragEnter,
    DragLeave,
    Dropped,
}

pub fn next_mode(mode: IslandMode, event: IslandEvent) -> IslandMode {
    use IslandEvent::*;
    use IslandMode::*;
    match event {
        HoverEnter if mode == Compact => Expanded,
        HoverEnter => mode,
        HoverLeave if mode == Expanded => Compact,
        HoverLeave => mode,
        Toggle if mode == Expanded => Compact,
        Toggle => Expanded,
        Blur | Escape if mode == Expanded => Compact,
        Blur | Escape => mode,
        DragEnter => Drop,
        DragLeave if mode == Drop => Compact,
        DragLeave => mode,
        Dropped => Expanded,
    }
}

#[cfg(test)]
mod tests {
    use super::{IslandEvent::*, IslandMode::*, *};

    #[test]
    fn hover_opens_and_closes_only_between_compact_and_expanded() {
        assert_eq!(next_mode(Compact, HoverEnter), Expanded);
        assert_eq!(next_mode(Expanded, HoverLeave), Compact);
        assert_eq!(next_mode(Drop, HoverEnter), Drop);
        assert_eq!(next_mode(Drop, HoverLeave), Drop);
    }

    #[test]
    fn drag_and_drop_cycle() {
        assert_eq!(next_mode(Compact, DragEnter), Drop);
        assert_eq!(next_mode(Drop, DragLeave), Compact);
        assert_eq!(next_mode(Expanded, DragLeave), Expanded);
        assert_eq!(next_mode(Drop, Dropped), Expanded);
    }

    #[test]
    fn toggle_blur_escape() {
        assert_eq!(next_mode(Compact, Toggle), Expanded);
        assert_eq!(next_mode(Expanded, Toggle), Compact);
        assert_eq!(next_mode(Expanded, Blur), Compact);
        assert_eq!(next_mode(Expanded, Escape), Compact);
        assert_eq!(next_mode(Compact, Blur), Compact);
        assert_eq!(next_mode(Drop, Escape), Drop);
    }
}

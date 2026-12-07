---
version: 1
slug: "src-island"
primary_target: "src/island"
related_targets: []
---

# Island

Scope: the island overlay (`src/island/`, plus `music/`, `shelf/`, `clipboard/`, `weather/` views it hosts). Visitor mode: Operate (glance and act in seconds, always on top of other work).

Audience/job: the author daily, strangers later. Glance at what's playing / weather / time; one hover to control music, park or drag files, re-copy clipboard items.

User-pinned (2026-10-27): the expanded panel was too crowded and text tabs felt stiff; compact pill not informative enough; wants more premium polish. **Menu items (Music, Shelf, Clipboard, Weather) move out of the panel into a separate floating icon-only rail beside the island; a label appears only on hover.** Music is the first thing shown on open. Default expanded size may change.

## Direction contract

THESIS: The island is one object with a satellite: a clean black panel that shows only the content, and a floating icon rail orbiting beside it for navigation, so the panel never carries chrome. The song's own colour lights the island. Refuses the category default of a pill crammed with a tab bar and header.

OWN-WORLD: Deep two-stop gradient pill (cover colours while playing, else preset; strongest channel ~80/255; light theme pastel) with a faint top-left sheen and ear fillets in the matching stop, soft drop shadow below; a separate black capsule rail with 18px line icons, active item on a 20% current-colour disc; hover label as a small black capsule to the right of the rail; accent = tint sampled from the album cover (fallback emerald #34d399) for progress, equalizer and active marks; Segoe UI Variable, tabular numerals; content crossfades with a short blur.

STORY: The visitor sees the song (or weather and time) at rest, hovers to get big cover and controls instantly, and reaches shelf/clipboard/weather from the rail without reading any text.

FIRST VIEWPORT: Compact 220×44: idle = weather icon + °C left, time right; playing = cover + title + tinted equalizer; a 2.4s activity toast replaces it when something is copied or dropped. Expanded 440×220, no header: Music view = 104px cover left, title/artist/app, tinted progress with times, prev/play/next, volume row. Rail: 44px-wide capsule 10px to the right of the panel, icons Music · Shelf · Clipboard · Weather, divider, Settings; staggered slide-in.

FORM: User-pinned floating icon rail (no roll). Signature move: album-colour tint.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

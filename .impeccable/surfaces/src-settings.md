---
version: 1
slug: "src-settings"
primary_target: "src/settings"
related_targets: []
---

# Settings window

Scope: the Keby Island Settings window (`src/settings/`), a separate desktop window opened from tray, single-instance relaunch, or the island's gear. Visitor mode: Operate.

Audience/job: the author now, strangers later. Rare visits to tune the island (size, look, motion), behaviour (shortcut, startup) and features (music, weather, clipboard, lyrics). Changes apply live and save automatically; Reset restores defaults.

Constraints: English UI. **User-pinned (2026-10-27): full macOS System Settings look**, from a reference screenshot of a Mac-style preferences app: frameless window with red/yellow/green window controls top-left, translucent sidebar with search, grouped sidebar items with coloured rounded-square icons, blue selection, content pane with a title header and grouped rounded cards, full-width sliders under their labels, blue pill switches, visual tile pickers for modes. This replaces the earlier "feel like Windows 11" constraint and the rolled "Live Stage" composition, except the live island preview, which the user chose to keep on the Island/Appearance page. Must still not feel crowded or like a web admin panel.

## Direction contract

THESIS: Keby's Settings is a Mac System Settings pane for one object, the island: a quiet sidebar of panes and a content column of grouped cards, with the island itself previewed live at true scale on the Appearance pane. Refuses a web dashboard of form cards and the plain Windows nav-pane form.

OWN-WORLD: Mica-dark window; sidebar tinted translucent rgb(28 28 30/.55) over Mica, content pane #232325; cards rgb(255 255 255/.045) with 1px rgb(255 255 255/.06) border, 10px radius, inset hairline separators; macOS blue #0a84ff for selection, switches and slider fill; traffic lights #ff5f57 #febc2e #28c840 (grey when unfocused); sidebar icons as 20px rounded-square colour tiles with white line glyphs; text #f2f2f7 / #98989f; Segoe UI Variable 13px body; Cascadia Mono only for numeric values; island preview in pure black with ear fillets.

STORY: The visitor recognises a Mac preferences window instantly, finds a pane in the sidebar (or by search), and sees the island react as they drag.

FIRST VIEWPORT: 232px sidebar (traffic lights + drag strip, search field, groups Island: Appearance · Behavior · Shortcuts; Features: Music · Weather · Clipboard · Lyrics; Keby: About); content header 52px with pane title and hairline; Appearance pane: live stage card, then Compact, Expanded, Look cards; Look ends with Dark/Light theme tiles showing a mini screen with the island.

FORM: User-pinned macOS System Settings layout (overrides the roll); seed:f6f3a5538eaa0cb4 recorded from the superseded round. Live island preview kept from Live Stage.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

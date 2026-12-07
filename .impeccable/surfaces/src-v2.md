---
version: 1
slug: "src-v2"
primary_target: "src/v2"
related_targets: []
---

# Keby V2

Scope: island overlay and Settings window when `uiVersion` is `v2`, everything specific under `src/v2/`. Visitor mode: Operate (glance and act in seconds, always on top of other work).

Audience/job: the author daily, strangers later. Same jobs as V1 (music, shelf, clipboard, weather, notifications, calendar, Claude). V1 stays intact and selectable: same data, same features.

User-pinned (2026-11-02): V1 reads generic, panels crowded, gradients unpleasant. Wants cute and playful with Keby as the star, while still luxurious and fun. Chosen after trying live prototypes: "lampu tidur + mata notch hidup". A switch in Settings, not a replacement.

## Direction contract

THESIS: The island is a dark room lit by one small creature. Keby is a silicone night-light that glows from inside, and that light is the only colour on the panel. Refuses the coloured gradient pill and the mascot-as-sticker.

OWN-WORLD: Flat plum-black ground faintly stained by the song, one soft pool of light spilling from Keby, tint from the cover or the chosen preset. Rounded type (M PLUS Rounded 1c), generous radii, rubbery controls with an inner highlight that squash on press and spring back. Tint means live or actionable, nothing else. Light theme: warm cream with the same lamp.

STORY: At rest Keby sits in the pill, breathing, eyes following the cursor. One hover and the room opens, one thing per panel, Keby reacting from its corner: hearts for joy, headphones while listening, a yawn into sleep.

FIRST VIEWPORT: Compact 280×44: Keby lit at left, date, time right. Expanded 460×230, no header label: Music = cover left, title and artist, tinted progress with times, prev/play/next, volume; Keby 64px at top-right as the light source. Rail: same satellite capsule, same order; on every other panel Keby sits in a dark socket joined to the top of the rail and the light comes in from that side; rail items never move between tabs. Settings: plum window, Mac traffic lights top-left (user-pinned 2026-11-02), Keby brand beside them, tint selection, first card holds the V1/V2 switch.

FORM: Grounded fusion of the assigned direction (position 7, silicone night-light) and the top candidate's living eyes, user-pinned. seed:55197c3d2141da3a. Signature interaction: Keby's eyes track the real cursor anywhere on screen through the Rust cursor stream, and the mood changes the eye shape. Motion grammar: one spring (cubic-bezier .3,1.25,.5,1) for open, press and focus; breathing light at 3.6s; nothing else moves.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

---
name: Keby Island
description: A dark room lit by one small creature, at the top edge of a Windows screen.
colors:
  tint-default: "#717df4"
  tint-default-on-cream: "#3e4586"
  tint-wash: "rgb(113 125 244 / 0.22)"
  lamp-amber: "#ffb347"
  plum-room: "#16111d"
  plum-room-song: "#120e18"
  midnight-room: "#0b0a0d"
  cream-room: "#fbf3ea"
  window-sidebar: "#17121f"
  window-pane: "#1c1626"
  ink-on-dark: "#f7eef6"
  ink-on-cream: "#241a2a"
  ink-muted: "#b5a8ba"
  ink-faint: "#94889a"
  on-tint-dark: "#1d1020"
  on-tint-cream: "#ffffff"
  card-veil: "rgb(255 255 255 / 0.045)"
  field-veil: "rgb(255 255 255 / 0.08)"
  button-veil: "rgb(255 255 255 / 0.12)"
  keby-ink: "#2a1830"
  keby-cheek: "#ff8fb1"
  keby-heart: "#ff4f86"
  keby-tongue: "#ff6f96"
  error-island: "oklch(70.4% 0.191 22.216)"
  error-window: "#ff6961"
  light-close: "#ff5f57"
  light-minimize: "#febc2e"
  light-maximize: "#28c840"
  light-unfocused: "#4a4a4e"
typography:
  display:
    fontFamily: "Keby Rounded, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "30px"
    fontWeight: 700
    lineHeight: 1.2
  headline:
    fontFamily: "Keby Rounded, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "22px"
    fontWeight: 800
    lineHeight: 1.4
  title:
    fontFamily: "Keby Rounded, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "clamp(14px, 7cqh, 18px)"
    fontWeight: 700
    lineHeight: 1.25
  brand:
    fontFamily: "Keby Rounded, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 800
    lineHeight: 1.4
  body:
    fontFamily: "Keby Rounded, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.4
  label:
    fontFamily: "Keby Rounded, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 700
    lineHeight: 1.4
  meta:
    fontFamily: "Keby Rounded, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "11px"
    fontWeight: 400
  readout:
    fontFamily: "Cascadia Mono, Cascadia Code, Consolas, monospace"
    fontSize: "12px"
    fontWeight: 400
rounded:
  segment: "10px"
  field: "12px"
  control-track: "13px"
  nav: "14px"
  button: "15px"
  search: "16px"
  card: "18px"
  rail: "22px"
  panel: "24px"
  full: "999px"
spacing:
  rail-gap: "4px"
  panel-top: "10px"
  row-y: "10px"
  button-x: "14px"
  panel-x: "16px"
  card-x: "16px"
  stack: "16px"
  pane-x: "20px"
components:
  button-action:
    backgroundColor: "{colors.tint-default}"
    textColor: "{colors.on-tint-dark}"
    rounded: "{rounded.full}"
    padding: "4px 12px"
  button-play:
    backgroundColor: "{colors.tint-default}"
    textColor: "{colors.on-tint-dark}"
    rounded: "{rounded.full}"
    size: "clamp(36px, 24cqh, 46px)"
  button-window:
    backgroundColor: "{colors.button-veil}"
    textColor: "{colors.ink-on-dark}"
    rounded: "{rounded.button}"
    height: "30px"
    padding: "0 14px"
  segmented-selected:
    backgroundColor: "{colors.tint-default}"
    textColor: "{colors.on-tint-dark}"
    rounded: "{rounded.segment}"
    height: "26px"
  field:
    backgroundColor: "{colors.field-veil}"
    textColor: "{colors.ink-on-dark}"
    rounded: "{rounded.field}"
    height: "32px"
  card:
    backgroundColor: "{colors.card-veil}"
    textColor: "{colors.ink-on-dark}"
    rounded: "{rounded.card}"
    padding: "0 16px"
  nav-item-active:
    backgroundColor: "{colors.tint-wash}"
    textColor: "{colors.ink-on-dark}"
    rounded: "{rounded.nav}"
    height: "34px"
  rail:
    backgroundColor: "{colors.plum-room}"
    textColor: "{colors.ink-on-dark}"
    rounded: "{rounded.rail}"
  rail-item-active:
    backgroundColor: "{colors.tint-wash}"
    textColor: "{colors.tint-default}"
    rounded: "{rounded.full}"
---

# Design System: Keby Island

## Overview

**Creative North Star: "The Night-Light in a Dark Room"**

The island is a dark room lit by one small creature. Keby is a silicone night-light that glows from inside, and its light is the colour of the room: everything else stays plum-black, or warm cream in the light theme. At rest Keby sits in the pill, breathing, its eyes following the real cursor. One hover opens the room, one thing per panel, with Keby reacting from its corner.

The feel is cute and playful, carried by expensive restraint. Type is rounded, corners are generous, controls are rubbery and squash when pressed. Density stays low: forecast days and empty states lose their boxes, and no panel carries an app-name label. Settings is the same room as a window, plum and flat, with the same light pooling behind Keby in the sidebar. The look refuses the coloured gradient pill and the mascot-as-sticker.

Two looks coexist. V2, everything scoped to `[data-ui="v2"]` with its specifics in `src/v2/`, is the current design direction and is what this document describes. V1, the gradient pill and the macOS-styled Settings in the unscoped rules of `src/styles.css` and `src/settings/settings.css`, is kept as a selectable legacy look. It stays user-selectable, with the same data and features, and V2 work does not change it. New visual rules go inside the V2 scope. V1 rules are the base layer V2 overrides, so they are neither guidance for new work nor something to clean up.

**Key Characteristics:**
- Flat plum-black ground, faintly stained by the song, with one soft pool of light spilling from Keby.
- Tint from the album cover or the chosen preset, used for what is live or actionable.
- Keby Rounded at four weights, always.
- Rubbery controls with an inner highlight that squash on press and spring back.
- Keby's eyes track the cursor across the whole screen, and the mood changes the face.
- Mac traffic lights on the Settings window, pinned by the user.

## Colors

One runtime light on a nearly colourless room, with a small fixed set of colours that belong to Keby, to errors, and to the window controls.

### Primary
- **The Lamp Tint** (`--tint`, shown here at the Aurora default, `tint-default`): the only interface accent. It marks progress, the play button, solid actions, the selected segment, the current rail item, focus rings, carets, links and the checked task. It is computed, never picked per component: from the album cover while music follows the song, otherwise from the preset's most colourful stop at 85% saturation and 70% lightness.
- **Lamp Tint on Cream** (`tint-default-on-cream`): the same tint at 55% of each channel, so it still reads on the cream room. Keby's body does not darken with it. `--lamp` keeps the lit colour on both themes.
- **Lamp Amber** (`lamp-amber`): the fallback light whenever the source is grey, such as the Midnight preset or a colourless cover.

### Neutral
- **Plum Room** (`plum-room`): the island ground with no song, mixed with 5% of the tint. **Song Plum** (`plum-room-song`) is the base when following a cover, mixed with 22% of the cover colour.
- **Midnight Room** (`midnight-room`): the Midnight preset, the one ground that stays unstained.
- **Cream Room** (`cream-room`): the light-theme ground, mixed with 5% of the tint, or 25% of the cover when following a song.
- **Window Sidebar** and **Window Pane** (`window-sidebar`, `window-pane`): the Settings surfaces. Settings is plum on both themes.
- **Plum Ink** and **Cream-Theme Ink** (`ink-on-dark`, `ink-on-cream`): text is tinted plum, never pure white or black.
- **Muted Ink** and **Faint Ink** (`ink-muted`, `ink-faint`): hints and group labels in Settings.
- **On-Tint Ink** (`on-tint-dark`, `on-tint-cream`): text and icons on a solid tint. `src/v2/lamp.test.ts` guards near-black on every preset's tint at 4.5:1.
- **Card, Field and Button Veils** (`card-veil`, `field-veil`, `button-veil`): the translucent white layers for cards, fields and neutral buttons. Separators use the field veil's value.

### Keby's Own Colours
- **Keby Ink** (`keby-ink`): eyes, mouth and headphones.
- **Cheek, Heart and Tongue** (`keby-cheek`, `keby-heart`, `keby-tongue`): fixed pinks inside the mascot only, drawn on the lit body whatever the tint.

### Errors and Window Controls
- **Island Error** and **Window Error** (`error-island`, `error-window`): failure text and destructive actions. Errors stay red because they must not read as "live or actionable".
- **Traffic Lights** (`light-close`, `light-minimize`, `light-maximize`, `light-unfocused`): the Settings window controls, user-pinned on 2026-11-02.

### Named Rules
**The One Light Rule.** Tint means live or actionable, nothing else. If an interface element takes the tint, it is either happening now or can be pressed.

**The Flat Ground Rule.** The room is one flat colour. `lampGround` returns two equal stops, so the shared two-stop gradient machinery renders flat. Atmosphere comes only from the radial pool of light.

**The Computed Light Rule.** Components read `--tint`, `--lamp` and `--on-tint`. No V2 component stores a hue of its own.

## Typography

**Display and Body Font:** Keby Rounded, the bundled M PLUS Rounded 1c (with Segoe UI Variable, Segoe UI, system-ui)
**Readout Font:** Cascadia Mono (with Cascadia Code, Consolas)

**Character:** A single friendly rounded family carries everything, with weight doing the hierarchy. It is soft enough for the mascot and clear enough to read at a glance over other work.

Only weights 400, 500, 700 and 800 ship. The shared views often ask for 600, which renders as 700.

### Hierarchy
- **Display** (700, 30px, 1.2): the one big glanceable number, the current temperature on the Weather panel. Tabular figures.
- **Headline** (800, 22px, 1.4): the Settings pane title.
- **Title** (700, clamp(14px, 7cqh, 18px), 1.25): the song title, scaling with the panel. Fixed-size titles elsewhere, such as notification titles, sit at 13 to 15px.
- **Brand** (800, 15px): the "Keby" name beside the Settings window lights.
- **Body** (400, 13px, 1.4): rows, list items and Settings text.
- **Label** (700, 12px): card section titles, with navigation group labels at 11px in the same weight. Sentence case.
- **Meta** (400, 11px): secondary lines such as the artist in the compact pill and clipboard ages.
- **Readout** (12px, tabular): numeric values in Settings, such as the preview readout and shortcut keycaps.

### Named Rules
**The Quiet Stays Readable Rule.** Quiet text dims by opacity on ink, and V2 raises the floor: the shared 30, 40, 50 and 60 steps render at 55, 62, 68 and 74% on dark, and 64, 70, 76 and 82% on cream. Quiet never means unreadable.

**The Tabular Time Rule.** Times, temperatures, counts and levels use tabular figures so they don't jitter as they change.

## Layout

The island is anchored flush to the top edge of the screen and scales as a whole through the user's size setting. Compact is 280×44 at 100%. Expanded is 460×230 (620×380 on the Calendar tab) with one thing per panel and 10px top, 16px side and bottom padding. The rail floats beside the panel as a separate capsule, 6px below the top edge, and its items keep the same order and position on every tab.

Keby decides where the light goes. On Music with a song playing Keby sits at the panel's top-right at 64px, and title and artist reserve 68px for it. On every other panel Keby sits in a socket joined to the top of the rail, and the light enters from that side. On an empty panel Keby moves into the panel at 52px, leaves the rail, and the pool centres behind it. Near the far-right screen edge the socket would leave the screen, so it is dropped.

Music content sizes through container units, so it holds at every panel size set in Settings. Settings is a fixed two-column window: a 232px sidebar and a pane with a centred column up to 640px wide, 16px between groups. Spacing is loose and sparing, and separation comes from space rather than boxes wherever the content allows.

## Elevation & Depth

A hybrid in which light does the work of shadow. The ground is flat and the pool of light gives the room its depth. Real shadows are few: one lifts the island off the screen, and the rest make controls feel moulded. Settings is tonal, with translucent veils on the plum pane and no card shadows.

### Shadow Vocabulary
- **Island Lift** (`filter: drop-shadow(0 12px 24px rgb(0 0 0 / 0.45))`): under the whole island shape, with the top edge flush to the screen.
- **Lower Rim** (`box-shadow: inset 0 -1px 0 rgb(255 255 255 / 0.07)`): the faint lit bottom edge of the panel.
- **Lamp Glow** (`filter: drop-shadow(0 0 7px rgb(var(--tint) / 0.75))`): around Keby's body, always.
- **Moulded Play** (`box-shadow: 0 6px 16px rgb(var(--tint) / 0.42), inset 0 2px 2px rgb(255 255 255 / 0.45), inset 0 -3px 5px rgb(0 0 0 / 0.18)`): the primary control, a lit silicone button.
- **Moulded Action** (`box-shadow: inset 0 1px 1px rgb(255 255 255 / 0.35)`): solid tint actions and selected segments.
- **Cover Glow** (`background: rgb(var(--tint) / 0.4); filter: blur(16px)`): the light behind the album cover.

### Named Rules
**The One Pool Rule.** The room has one pool of light, a radial spill at 34% of the tint fading out by 72%, and it comes from wherever Keby sits. It breathes over 3.6s between full and 68% strength on the dark theme, and holds still on cream.

**The Inner Highlight Rule.** A pressable tint surface has an inner top highlight. That is what makes it silicone rather than a flat fill.

## Shapes

Everything is soft and generous. Corners run from 10px on segments to a fully round play button, and nothing pressable is square. The island is a notch rather than a floating card: its top is flush with the screen, with small ears echoing Keby's own, and its lower corners follow the user's corner setting (`panel`, 24px by default). The compact pill rounds to half its height.

Keby is one fixed silhouette, a rounded body with two ears, drawn at the same scale for every mood. The rail is a capsule (`rail`), and its socket shares the rail's colour, joins behind it, and rounds only on its outer side, 24px.

## Components

### Keby the Night-Light (signature)
A silicone lamp lit from inside, drawn as inline SVG in `src/v2/KebyLamp.tsx`.
- **Body:** a radial gradient from white at the centre, through a half-white mix, to the lit tint at the edge, with two highlights on the ears and the Lamp Glow around it.
- **Living eyes:** the pupils offset toward the real cursor anywhere on screen, through the Rust cursor stream, in viewBox units so the glance is the same share of the face at every size. They ease over 140ms.
- **Moods:** idle, vibe (headphones and sway), nom, yay (heart eyes and a hop), whoa (wide eyes and a pop), hmm, oops and sleep (a yawn, then a drifting z). The eyes and mouth carry the expression, with the body bobbing in time with the breathing light.
- **Sizes:** 64px in the Music corner, 52px in an empty panel, 38px in the Settings brand, 36px in the rail socket, and 22 to 32px in the pill and in rows.

### Buttons
- **Shape:** fully round in the island; 15px at 30px tall in Settings.
- **Play:** the one big solid tint control (Moulded Play), with on-tint ink.
- **Action:** the actions the shared views draw as pale tint pills go solid in V2, weight 700, with Moulded Action, scaling to 1.04 on hover.
- **Icon buttons:** bare ink icons in round hover areas.
- **Press:** every button squashes to `scale(0.92, 0.86)` in 70ms and springs back over 240ms on the press curve.
- **Window button:** a button-veil pill for neutral Settings actions.

### Cards / Containers
- **Corner Style:** softly rounded (18px), matching the Settings preview stage.
- **Background:** the card veil with no border. Rows inside are separated by a hairline.
- **Shadow Strategy:** none. See Elevation & Depth.
- **Internal Padding:** 16px at the sides, rows at least 46px tall.
- **Island panels** don't use cards. Forecast days and empty states lose their boxes, and only the file drop zone keeps a dashed frame.

### Inputs / Fields
- **Style:** the field veil with no border, 12px radius, 32px tall. The Settings search is a 32px pill at 16px radius.
- **Focus:** a 2px tint outline. Elsewhere in Settings, `:focus-visible` is a 2px tint outline at 2px offset.
- **Details:** the caret takes the tint. Placeholders are readable at 72% of the ink on dark and 82% on cream.
- **Switch:** 44×26 with a white 20px thumb that springs over 300ms on the press curve, tint when on.
- **Segmented:** a 13px track holding 26px, 10px-radius segments. The selected one is solid tint with on-tint ink at 700 and Moulded Action.
- **Sliders:** tint fill in Settings on a 6px track with a white thumb; in the island the volume track and thumb use the ink colour, with progress in tint.

### Navigation
- **Rail:** a plum capsule beside the panel with round icon items, ink at 60% and full on hover, scaling to 1.1 on the press curve. The current item takes the tint with a 22% tint wash. Items hold their position on every tab. It enters by sliding in 12px over 320ms on the spring.
- **Rail label:** a small fully round tooltip on the rail's own colour, 12px at weight 500.
- **Settings sidebar:** the traffic lights top-left and the Keby brand on the same row, with a tint pool behind Keby. Items are 34px tall at 14px radius with monochrome icons. Hover nudges 2px right on a faint veil. The current page takes the tint wash, weight 700 and a tint icon.

### Window Lights
Mac-style close, minimise and maximise dots at 12px, 8px apart, at the Settings window's top-left. They are user-pinned, and they stay on Settings in V2.

## Do's and Don'ts

### Do:
- **Do** scope every V2 style under `[data-ui="v2"]`, with V2-specific code in `src/v2/`.
- **Do** treat V1 as a kept, selectable legacy look: leave the unscoped rules in `src/styles.css` and `src/settings/settings.css` as they render today.
- **Do** keep a V1/V2 switch in the first Settings card, with the same data and features in both looks.
- **Do** keep Mac traffic lights on the Settings window, as pinned by the user.
- **Do** read the light from `--tint`, `--lamp` and `--on-tint`, and put a solid tint control's text in on-tint ink.
- **Do** move the pool of light (`--sx`, `--sy`) whenever Keby moves.
- **Do** use the spring `cubic-bezier(0.3, 1.25, 0.5, 1)` for opening and the rail, and the press curve `cubic-bezier(0.3, 1.7, 0.5, 1)` for controls and the switch.
- **Do** put a new mood in Keby's eyes and mouth, keeping the same body at the same scale.
- **Do** disable V2 animation and transitions under `prefers-reduced-motion` and the Settings animations toggle.
- **Do** give failures a real red message that says what to do.

### Don't:
- **Don't** give the island a coloured gradient ground. The room is flat, and its only gradient is the pool of light.
- **Don't** use Keby as a sticker: it is lit, it reacts, and the room's light comes from it.
- **Don't** use tint for decoration, categories or emphasis. It means live or actionable.
- **Don't** add an app-name label or header bar over an island panel.
- **Don't** move rail items between tabs to make room for Keby. The socket exists so they never shift.
- **Don't** darken Keby's body for the cream theme. Only `--tint` darkens, and `--lamp` stays lit.
- **Don't** change V1's appearance as part of V2 work.

# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

Windows desktop app rendered in WebView2 (Tauri 2). The island is a native overlay window; Settings is a separate desktop window. Must respect Windows conventions (DPI scaling, multi-monitor, tray, startup, global shortcuts).

## Users

The author, using it daily on their own Windows 11 PC (laptop + external monitor, mixed DPI). Later: public release to other Windows users, so nothing should assume private knowledge or hard-code the author's setup.

Daily jobs, all equally primary:
- Control music (see what's playing, play/pause, next/previous) without opening Spotify.
- Park files temporarily on the shelf and drag them into other apps.
- Recall something copied earlier (text, URL, image) from clipboard history.
- Glance at time and weather.

## Product Purpose

Keby Island is a Dynamic Island for Windows: a small dark overlay attached to the top edge of the screen that expands on hover into quick tools. Success means the user reaches music, files, clipboard and weather in one hover instead of switching apps, and the island never gets in the way (click-through outside the pill, never steals focus on hover, hides for fullscreen apps on its monitor).

## Positioning

A notch-style island that is part of the screen edge, not a floating widget: it grows out of the top bezel, opens on hover, and works with any file type and any media app via native Windows APIs.

## Operating Context

- Lives always-on-top over whatever the user is doing; interactions are seconds long.
- Opened by hover (primary), keyboard Enter, or a global shortcut (default Ctrl+Alt+K).
- Settings is visited rarely, to tune the island and connect integrations.
- Music comes from Windows Media Session (GSMTC) — Spotify desktop and other players — with no account setup (user-approved); Spotify Web API OAuth only if queue/playlist features are wanted later. Volume = system output volume (Core Audio).
- Weather location is automatic via Windows location service by default, with manual city search as fallback.

## Capabilities and Constraints

- Built: island core (compact / expanded / drop), top-edge anchoring across monitors and DPI, hover open/close, click-through; floating icon rail; universal file shelf (references only; never deletes, moves or executes originals; thumbnails; drag-out as copy/link); clipboard history (local only; search, pin, clear, privacy; drag items into other apps, pasted automatically into WhatsApp and Discord, which overwrites the clipboard; copy text out of images with Windows OCR, on-device; quick paste with a global shortcut and 1-9); music via Windows media session + system volume; weather (auto location or city, °C/°F, forecast, cache, offline); Settings window; tray, startup, global shortcut; system indicators (Caps Lock, volume, laptop brightness, Bluetooth, Wi-Fi); Keby mascot; song-coloured gradient notch; countdown timer with focus and break presets, shown in the pill; calendar tasks with optional reminder times, picked from hour and minute lists inside the panel.
- Lyrics (built): separate module; user's local .lrc files first, then LRCLIB (community, no key; user-chosen); off by default with attribution and a rights notice. For a public release, switch to a licensed provider.
- Planned: island position setting, NSIS installer verification.
- Not possible without MSIX packaging: showing other apps' desktop notifications in the notch.
- Storage: local SQLite with migrations. Secrets/tokens never stored in plaintext.
- Every feature needs real loading, empty, success and error states; no mockups.
- UI language: **English and Indonesian**, chosen in Settings (default English; user request 2026-10-27, replacing the earlier English-only decision). All UI strings live in `src/lib/i18n.ts`.

## Brand Commitments

- Name: Keby Island.
- Dark-first; minimal icons; short animations (from the original brief).
- Main look is V2 (user decision 2026-11-02): a dark room lit by Keby. Flat ground, no colour gradient; the light comes from the album cover while a song plays, otherwise a preset (Midnight keeps plain black). See DESIGN.md.
- Mascot: Keby, a silicone night-light glowing from inside, with living eyes that follow the cursor. Eight moods (idle, vibe, nom, yay, whoa, hmm, oops, sleep) that react to music, dropped files, copies, indicators, loading and errors. Cute and playful, still premium. The light follows the tint.
- Settings keeps the Mac close/minimize/zoom buttons (user-pinned 2026-11-02).
- V1 stays selectable in Settings: two-stop gradient pill and the island mascot in `assets/mascot/`. V2 work does not change it.

## Evidence on Hand

None. No users, testimonials, metrics or press exist; do not fabricate any.

## Product Principles

1. Never in the way: no focus stealing, no click blocking outside the pill, no surprise windows.
2. One hover to the thing: the most-used actions are reachable directly from the expanded island.
3. Local and safe by default: user data stays on the machine; files are referenced, not touched.
4. Honest states: every feature shows when it is loading, empty, failing or needs setup, and says what to do.
5. Ready for strangers: settings and errors are understandable without the author's context, for the eventual public release.

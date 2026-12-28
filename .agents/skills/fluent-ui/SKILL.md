---
name: fluent-ui
description: Use when creating or reviewing any RustyPhotos screen, control, icon, animation or theme. Not for image processing.
---
# Windows 11 Fluent 2 UI/UX Engineering Standard

## Visual System & Tokens
- **Corners:** `8px` controls/buttons/inputs, `10px–12px` cards/drawers/dialogs, `16px+` pills. Never sharp 0px boxes for modern surfaces.
- **Typography (`Segoe UI Variable`):** Title `18–26px` SemiBold, Section `14px` SemiBold, Body/Controls `13px` Regular/Medium, Secondary/Meta `12px`, Monospace (`Consolas`) `11px+` (never below `11px` for forensic/hex data).
- **Spacing scale:** `4 / 8 / 12 / 16 / 24px`. Never cram controls edge-to-edge.
- **Elevation & borders:** Use subtle layered neutrals (`canvas-bg` < `surface-bg` < `card-bg`) with crisp `1px` low-contrast borders (`border-subtle`). Avoid heavy black overlays or harsh high-contrast rectangles.
- **No jarring toast bars:** Never display full-width black floating toast banners over Light mode. Use quiet inline status bar text or subtle contextual badges.
- **Theme sync:** Default to `Auto` synced with Windows `AppsUseLightTheme`, with manual `Light`/`Dark` override and user-selectable accent presets (Rust Orange, Windows Blue, Emerald, Violet, Graphite).

## Layout & Anti-Overlap Rules (Mandatory)
1. **Explicit non-zero widths on segmented tabs & toolbar buttons** with `horizontal-stretch: 0;`; never rely on `space-between` alone without a `Rectangle { horizontal-stretch: 1; }` spacer.
2. **Never clip right edges of side drawers:** Compute inner `ScrollView` content width as `drawer_width - padding*2 - scrollbar_width (16px)` and wrap all text (`wrap: word-wrap` or `overflow: elide`).
3. **Never change window geometry on mode switch:** Mode views (`Viewer`, `Gallery`, `Edit`) must fill `parent` via stretch factors without mutating `preferred-width`/`preferred-height` so maximized/fullscreen state is always preserved.
4. **Vector icons everywhere:** Explicit `fill: transparent` on every outline SVG `<Path>`; zero Unicode symbol glyphs that can render as tofu boxes.
5. **Brand identity:** Use the exact original `RustyPhotos` logo for window icon, top bar, Welcome screen, About/Settings, and loading/placeholder thumbnails.

## Verification Gate
Capture real screenshots in Dark, Light, Empty Gallery, Loaded Gallery, Viewer, Edit, Inspector (General + Advanced), and Settings; inspect every pixel and confirm every button responds cleanly.

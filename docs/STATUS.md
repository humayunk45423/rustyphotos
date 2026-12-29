# RustyPhotos Project Status

**Last updated:** 2026-12-29  
**Current Release:** `v1.6.0` (`v1.0.0`–`v1.5.1` archived on Releases)

## Shipped in `v1.6.0`
- [x] **8 Theme Preset templates** (`Fluent Dark`/`Light`, `Midnight OLED`, `Catppuccin`, `Nordic Frost`, `Forest Canopy`, `Warm Paper`, `Sunset Studio`) + full **`Customize` tab** (8 accents, Glass/Mica/Acrylic, opacity slider, corners, toolbar size, font scale)
- [x] **Native Windows 11 DWM titlebar sync** (`win32_dwm.rs`, zero new deps) — Light titlebar in Light mode + exact caption color + Mica/Acrylic backdrop
- [x] **Real Windows 11 `Sort ▾` & `Group ▾` dropdown menus** in Gallery (replaced cycling buttons)
- [x] **Inline updater inside `Settings → About & Updates`** (deleted separate popup modal)
- [x] **Dynamic `info-sv.visible-width` Inspector** — zero clipping on `Location`, `Copy`, `SHA-256`, `BLAKE3`, hex dumps, or histogram
- [x] **Larger toolbar buttons (`38–42px`) + `18–20px` icons + hover tooltips**

## Fixed in `v1.5.1`
- [x] **Self-updater HTTP 403 bypass** via un-rate-limited `github.com/.../releases/latest` 302 redirect fallback (keeps strict HTTPS allowlist & mandatory SHA-256 verification) + `Content-Length` progress bar fallback

## Shipped in `v1.5.0`
- [x] **Two-column Windows 11 `Settings` modal** (prototyped in Stitch): nav rail (`Appearance`, `Viewer`, `Performance`, `Privacy`, `About & Updates`), live theme/accent mini-preview card, native animated `ToggleSwitch` controls
- [x] **Visual Forensic Inspector upgrades**: unified integrity card, Trailing Bytes status pill (`Clean · 0 bytes`), color-coded Shannon Entropy bar gauge, `12px` Consolas hashes/dumps
- [x] **Gallery count pill badges** & refined Stitch Fluent 2 tonal neutrals (`#121214` / `#18181b` / `#222226` / `#323238` / `#f66018`)
- [x] Keeps `v1.4.0` 83–102 ms instant launch, zero black toast, maximized-`Gallery` fix, exact original logo everywhere

## Shipped in `v1.4.0`
- [x] **83–102 ms instant launch** (`winit` + `software` default renderer, parallel `<= 2560px` display downscale, lazy full-res on zoom > `1.5×`, `180 ms` thumbnail yield) — down from `1,316–1,439 ms` on `femtovg-wgpu`
- [x] **Fixed maximized `Gallery` shrink** (`1936×1048` → `1936×1048`, `Zoomed=True`)
- [x] **Windows 11 Fluent 2 UI** (`8px`/`12px` rounded corners, zero floating black toast, quiet status bar messages, exact original logo in titlebar/placeholders/modals)
- [x] **Explorer-grade Gallery**: Sort By (`Name`/`Modified`/`Created`/`Size`/`Type` + `Asc/Desc`), Group By (`Date`/`Type`/`Size`/`Favorites`), Format & Size filters, safe file Rename (`F2` + modal + sidecar move)
- [x] **Dedicated Settings modal**: Theme (`Auto`/`Light`/`Dark`), 5 Accent presets (**Rust Orange** default), Card Size, Filmstrip toggle, Wheel mode, Slideshow interval, Loop Folder, RAM/Disk cache controls, Confirm Delete, Data Folder, Updates
- [x] **Inspector polish**: fixed `General | Advanced` tabs, widened `432px` drawer, `11–11.5px` Consolas forensic text, inline `SHA-256` & `BLAKE3` Copy buttons
- [x] Tests: **20/20 passing** | `clippy -D warnings`: **0 warnings** | `cargo deny`: **all ok**

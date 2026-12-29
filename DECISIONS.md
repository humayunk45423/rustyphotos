# Architecture & Upgrade Decisions (`1.8.0`)

## ADR-1801: Icon Set — Fluent UI System Icons (MIT)
- **Context:** `AGENTS.md` #6 originally forbade Microsoft assets/icons. `RustyPhotos 1.8.0.md` §2 requested **Fluent UI System Icons (MIT)**.
- **Decision (Human Approved):** On 2026-12-29 the user explicitly approved using Windows/Fluent UI System Icons (MIT, `microsoft/fluentui-system-icons`) for native Windows 11 recognition. Microsoft logos, trademarks, and brand artwork remain strictly excluded.
- **Attribution:** MIT license archived at `assets/licenses/FLUENT_ICONS_MIT.txt` and recorded in `THIRD_PARTY.md`.

## ADR-1802: Instant-Open Renderer Strategy (`software` Default)
- **Context:** On dual-GPU laptops (Ryzen 7 + RTX 3050), initializing `femtovg-wgpu` on cold start adds ~1.4 s of shader/dGPU wake-up. `v1.7.1` with `winit + software` opens the window in ~62 ms median.
- **Decision:** Keep `winit + software` as the default renderer so photo open stays blazingly fast. Heavy editor compositing/retouching runs on parallel `rayon` worker threads with instant preview downscaling and cancellation; users may still opt into GPU UI rendering via `SLINT_BACKEND=winit-femtovg-wgpu`.

## ADR-1803: Windows 11 Chrome & Mica Backdrop
- **Context:** `win32_dwm.rs` applies `DWMWA_USE_IMMUTABLE_DARK_MODE`, `DWMWA_CAPTION_COLOR`, `DWMWA_TEXT_COLOR`, `DWMWA_WINDOW_CORNER_PREFERENCE`, and `DWMWA_SYSTEMBACKDROP_TYPE` directly via `dwmapi.dll`/`user32.dll`.
- **Decision:** Keep `win32_dwm.rs` minimal and zero-overhead (no heavy `windows` crate compile cost) with solid theme fallback whenever glass mode is `Solid` or DWM refuses Mica. Test Mica visually across Light/Dark themes and high contrast.

## ADR-1804: Design Tokens & Radii
- **Decision:** Split `controls.slint` into a dedicated `ui/tokens.slint` (single source of truth: 4 px spacing grid, 32 px button height / 32×32 icon buttons / 20 px icons, default `4 px` control radius / `8 px` card radius) while preserving user-selectable radius/density/theme presets and adding full runtime `theme.toml` parsing.

## ADR-1805: `.rpx` Non-Destructive Project Format
- **Decision:** Store `.rpx` projects as clean JSON manifests referencing lossless layer PNG assets (atomic write via temp-and-rename; zero extra archive dependencies). Never mutate the source image file.

## ADR-1806: Pure-Rust PDF & SVG Export
- **Decision:** Implement a minimal, self-contained valid PDF 1.4 writer (embedded JPEG/image XObject + structured text for forensic reports) and clean SVG writer for vector shape layers so export works 100% offline with zero extra native DLLs or unclear licenses.

## ADR-1807: Local AI Model Packs (Optional, Off by Default)
- **Decision:** Never bundle weights or perform in-app downloads. Provide a verified local `.rpmodel`/folder importer checking SHA-256 and permissive license allowlist (explicitly rejecting `RMBG-1.4`, `InsightFace`, NC/ND). Include fast, zero-dependency local algorithms (Telea-style spot heal, flood/edge smart select, red-eye suppression) that work immediately with no pack installed.

## ADR-1808: Local-Only Branch Isolation
- **Decision:** Develop `1.8.0` on local branch `v1.8.0-local` inside separate worktree `f:\Me & My Docs\1. Recent Projects\rustyphotos-1.8.0`. Keep original `rustyphotos/` (`v1.7.1`, `main`) untouched. Do **not** push or upload to GitHub until explicitly requested by the user.

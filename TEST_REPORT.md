# RustyPhotos 1.9.3 — Release Gate & Test Report

**Branch:** `feat/v1.9.3-upgrade`
**Target Binary:** `D:\rustyphotos-build\release\rustyphotos.exe`

## 1. Automated Build, Lint & Unit Test Gate
| Check | Command | Result |
|---|---|---|
| Formatting | `cargo +1.98.1-x86_64-pc-windows-gnu fmt --all -- --check` | **PASS** (0 diffs) |
| Clippy & Workspace Tests | `.\scripts\build-fast.ps1 -Mode check` (`clippy -D warnings` + `cargo test`) | **PASS** — 0 warnings, **61 passed, 0 failed** (`28` app + `26` codec + `7` contracts; `1` ignored 24 MP bench) |
| 24 MP Tile CoW & Brush Latency Bench | `cargo +1.98.1-x86_64-pc-windows-gnu test -p rustyphotos-codec --release -- --ignored --nocapture` | **PASS** (`bench_p0_after`) |

### 24 MP Performance & Memory Numbers (`bench_p0_after`)
- **24 strokes Tile CoW Undo Memory (`64×64` tiles):** `98.04 MB` (down from `~2,197 MB` full-layer copies)
- **10-segment Brush Stroke Latency @ 24 MP:**
  - Size `20 px`: `1.67 ms`
  - Size `80 px`: `5.54 ms`
  - Size `300 px`: `29.52 ms`

## 2. Completed Architecture & Feature Scope (Steps 1–5)
- **Part E0 Patch:** Applied and verified on Windows (Type tool letter keys, focus recovery, `Ctrl + / - / 0 / 1`, checkerboard transparency, `Esc` closes Rename, fast plain-bottom-layer compositing).
- **P0 Fixes & Brush Engine:** Full-resolution `6000×4000` editing with `<=2560px` display proxy, `64×64` tile copy-on-write undo, and per-stroke coverage buffer with separate Opacity & Flow.
- **Type Engine (`parley` + `skrifa` + `tiny-skia`):** Point & area text box with 8 handles + rotation, `Ctrl+A` select-all, `Ctrl+Enter` commit, `Esc` cancel, English & Bangla complex shaping, 16 Warps, Character/Paragraph panels, **Vector (display-resolution crisp)** vs **Raster (presets + Custom %)** dropdown, `.rpx` roundtrip.
- **Part A & E UI/UX:** 4-way Move icon, non-sticky Undo/Redo, `Revert All` vs `Reset Adj.`, `Flatten` label, layer thumbnails, Edit header Info/Settings/Theme controls, single right-side fullscreen button with outward/inward corner icons, solid opaque popovers, 24×24 Photoshop-silhouette SVG icons + flyout variant icons.
- **Batch B–G Tools:** Marquee (Rect, Ellipse, Single Row, Single Column), Lasso (Freehand, Polygonal, Magnetic edge-snap) + `Shift` Add / `Ctrl` Subtract + `+`/`−` cursor badge + grab-drag-cut, Magic Wand + Quick Selection, Spot Heal / Red Eye / Healing Brush, Brush / Pencil / Color Replace, Clone Stamp, History Brush, Eraser / Magic Eraser (soft AA) / Background Eraser (`Alt` = erase to history), 5 Gradient modes + Paint Bucket, Blur / Sharpen / Smudge, Dodge / Burn / Sponge, Pen, Shapes + Pathfinder, Frame (`K`), `Alt+Drag` Move duplicate, `0–9`/`Shift+0–9` Opacity/Flow, `Ctrl+J`/`Ctrl+Shift+J`/`Ctrl+I`/`Ctrl+Shift+U`.

## 3. Manual Windows Checks (Awaiting User Sign-off)
- Subjective feel of Magnetic Lasso edge snapping and Healing Brush on real photos.
- Windows Ink stylus pressure curve on a physical pen tablet.
- Visual review of final `1.9.3` exe before merging `feat/v1.9.3-upgrade` into `main` or publishing a GitHub release.

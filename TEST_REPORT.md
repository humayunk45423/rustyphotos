# RustyPhotos 1.9.3 — Release Gate & Test Report

**Branch:** `feat/v1.9.3-upgrade`
**Target Binary:** `D:\rustyphotos-build\release\rustyphotos.exe`

## 1. Automated Build, Lint & Unit Test Gate
| Check | Command | Result |
|---|---|---|
| Formatting | `cargo +1.98.1-x86_64-pc-windows-gnu fmt --all -- --check` | **PASS** (0 diffs) |
| Clippy & Workspace Tests | `.\scripts\build-fast.ps1 -Mode check` (`clippy -D warnings` + `cargo test`) | **PASS** — 0 warnings, **62 passed, 0 failed** (`28` app + `27` codec + `7` contracts; `1` ignored 24 MP bench) |
| 24 MP Tile CoW & Brush Latency Bench | `cargo +1.98.1-x86_64-pc-windows-gnu test -p rustyphotos-codec --release -- --ignored --nocapture` | **PASS** (`bench_p0_after`) |
| Windows Release Build | `.\scripts\build-fast.ps1 -Mode release` | **PASS** (`D:\rustyphotos-build\release\rustyphotos.exe`) |
| Windows UI Screenshot QA | Automated `PrintWindow` across `1280×800` & `1024×640` (Viewer, Edit Brush, Wand+Rulers+Grid, Free Transform `Ctrl+T`, Compact Eraser) | **PASS** (all 22 left-dock icons, swatches, Quick Mask, `Compare` & `Save Copy` verified unclipped) |

### 24 MP Performance & Memory Numbers (`bench_p0_after`)
- **24 strokes Tile CoW Undo Memory (`64×64` tiles):** `98.04 MB` (down from `~2,197 MB` full-layer copies)
- **10-segment Brush Stroke Latency @ 24 MP:**
  - Size `20 px`: `1.70 ms`
  - Size `80 px`: `6.95 ms`
  - Size `300 px`: `30.96 ms`

## 2. Architecture, Tools & Part A–E Completion
- **Sharper Original Photoshop-Silhouette SVG Icons (`icons.slint`):** Rebuilt `brush`, `pencil`, `pen` (split fountain nib), `heal`, `patch`, `stamp`, `pattern-stamp`, `history`, `art-history`, `eraser`, `bg-eraser`, `blur`, `sharpen`, `smudge`, `tone`, `burn`, `sponge`, `select-move`, `lasso`, `poly-lasso`, `mag-lasso`, `quick-select`, `path-select`, `direct-select`, `frame`, `rotate-view`, and `quick-mask` using 100% original 24×24 vector geometry.
- **Complete 22-Slot Left Dock & Options Bar (`editor_bar.slint` + `TOOLS.md`):** Added missing `Frame (K)` and `Rotate View (R)` tiles, `has-sub` flyout indicators on all grouped slots, hover tooltips on swatches/Swap/Default/Flatten, Eraser Hardness, and Magic Wand / Magic Eraser / Paint Bucket `Contiguous`, `Anti-alias`, and `Sample All` checkboxes.
- **Free Transform (`Ctrl+T`), Rulers (`Ctrl+R`), Grid (`Ctrl+'`), & Sub-Tools (`layers.rs` + `v180_handlers.rs`):** Added live bilinear Free Transform (`W%`, `H%`, `Angle°`, corner drag handle, Flip H/V, +90°, `Enter`/`Esc`), `Pattern Stamp`, `Art History`, `Mixer Brush`, `Patch/Remove`, `Freeform` & `Curvature Pen`, `Horizontal/Vertical Type Mask` selection generation, Crop/Undo/Revert dimension sync, People & Albums live Gallery strips, and right-dock splitter sizing so `Layers`, `Compare`, and `Save Copy` never clip at `1024×640`.
- **P0 & Type Engine:** Full-resolution `6000×4000` editing with `<=2560px` display proxy, `64×64` tile copy-on-write undo, `parley` + `skrifa` + `tiny-skia` English/Bangla Type Engine with Vector vs Raster modes and `.rpx` editable text roundtrip.

## 3. Manual Checks Remaining
- Subjective stylus pressure curve on a physical Windows Ink tablet.
- Live GitHub updater check against a published `1.9.3` release tag if you decide to publish binaries.

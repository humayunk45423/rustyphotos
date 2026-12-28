# ADR-0001: Project License and Core UI/GPU Stack

- **Status:** Proposed (pending Phase 0 measured Slint+wgpu spike once MSVC Build Tools is installed)
- **Date:** 2026-12-29
- **Owners:** architect, ui-fluent, render-engine

## Context
RustyPhotos needs a fast, native-feeling Windows 11 UI with Fluent aesthetics, zero-copy GPU canvas rendering for 4K/24 MP editing, accessibility (UI Automation / Narrator), IME (including Bangla), and clear open-source licensing.

The repository originally had an MIT `LICENSE` file while `AGENTS.md` required `GPL-3.0-or-later`. Slint's free open-source license is `GPL-3.0-only`, and `rawler` (candidate RAW decoder) is `LGPL-2.1`.

## Decision
1. **Project license:** Standardize on **`GPL-3.0-or-later`** (canonical GNU GPLv3 text placed in root `LICENSE`). This resolves the conflict with `AGENTS.md` and permits using Slint under its GPL-3.0 option.
2. **UI + GPU stack (pending spike gate):**
   - `slint = 1.19.1` (`backend-winit`, `renderer-femtovg-wgpu`, `accessibility`, `unstable-wgpu-30`)
   - **`wgpu = 30.0.2`** (pinned below `31.0.1` so `Device`, `Queue`, and `Texture` are shared zero-copy with Slint via `Image::try_from<wgpu::Texture>()`)
   - `winit = 0.30.13`
   - `windows = 0.101.0` (WIC for HEIC/HEIF, Media Foundation, DWM Mica, DPAPI, Recycle Bin)
3. **Pure-Rust imaging first:** Start Phase 1 with `zune-jpeg`, `jxl-oxide`, `resvg`, and selected `image` codecs; only add C/assembly dependencies (`libjpeg-turbo`) if measured benchmarks fail budgets.
4. **RAW decoder hold:** Before adopting `rawler 0.8.0`, verify whether its source headers grant `LGPL-2.1-or-later` vs `LGPL-2.1-only` for GPLv3 compatibility, or evaluate dynamic linking / alternative decoders.

## Fallback
If the measured Slint + `wgpu 30.0.2` spike fails 4K pan/zoom frame budget, IME (Bangla), or Narrator accessibility tests, switch UI to `egui` with a custom Fluent-inspired theme and record a superseding ADR.

## Evidence
- [docs/research/stack-crates.md](../research/stack-crates.md)
- `crates.io` API queries and Context7 docs lookups dated 2026-12-29.
- **Pending:** Live Windows compile/run spike (blocked until Visual Studio Build Tools + Windows SDK is installed on this host).

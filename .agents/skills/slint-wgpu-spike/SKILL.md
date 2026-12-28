---
name: slint-wgpu-spike
description: Use when validating or integrating Slint Fluent UI with a shared wgpu D3D12 texture, winit, IME, Narrator, or DPI scaling.
---
# Procedure
1. Check current Slint and wgpu major versions via live docs (Context7 / crates.io) before writing spike code.
2. Verify license compatibility (`GPL-3.0-only`/`GPL-3.0-or-later` vs `Royalty-Free`/`Commercial` for Slint) and record in `THIRD_PARTY.md` and ADR.
3. Validate shared GPU texture/canvas path (no CPU readback per frame): measure 4K pan/zoom frame times (p50/p95) on both iGPU and dGPU.
4. Verify fallback when no hardware GPU is available (WARP / software adapter) and clean recovery on device lost.
5. Verify Windows-specific essentials: IME input (including Bangla/Unicode), Narrator/UI Automation tree, High Contrast theme, 100%/150%/200% DPI scaling, Mica backdrop, and resize without flicker.
6. Document exact measurements, compile times, binary size, and pass/fail against the Phase 0 gate in `docs/adr/`.

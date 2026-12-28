# Phase 0 Research: Core Rust Stack Crates

**Date:** 2026-12-29  
**Method:** Direct crates.io API queries (`https://crates.io/api/v1/crates/<name>`), Context7 documentation lookups (`docs.rs/slint`, `pykeio/ort`), and web cross-checks.  
**Confidence:** High (versions & SPDX strings directly from crates.io API on 2026-12-29).

## Verified Versions & Licenses

| Area | Crate | Latest (2026-12-29) | SPDX License | Phase 0 Decision / Notes |
|---|---|---|---|---|
| UI | `slint` | `1.19.1` | `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` | Use GPL-3.0 path; exposes `accessibility`, `renderer-femtovg-wgpu`, `unstable-wgpu-30` |
| GPU Canvas | `wgpu` | `31.0.1` (`30.0.2` on 30.x) | `MIT OR Apache-2.0` | **Pin `30.0.2`** to share `wgpu::Device`/`Queue`/`Texture` with Slint `1.19.1` (`unstable-wgpu-30`) |
| Windowing | `winit` | `0.30.13` | `Apache-2.0` | Matches Slint `unstable-winit-030` |
| Windows API | `windows` | `0.101.0` | `MIT OR Apache-2.0` | WIC (HEIC/HEIF), Media Foundation, DWM Mica, DPAPI, Recycle Bin, Default Apps |
| Catalog DB | `rusqlite` | `0.44.0` | `MIT` | Use `bundled` + FTS5 on dedicated worker thread with WAL mode |
| JPEG Decode | `zune-jpeg` | `0.5.19` | `MIT OR Apache-2.0 OR Zlib` | Pure Rust, SIMD-accelerated, zero C build deps |
| Image Meta/Fallback | `image` | `0.25.10` | `MIT OR Apache-2.0` | Fallback codecs; evaluate format-by-format with dimension caps |
| JXL Decode | `jxl-oxide` | `0.12.6` | `MIT OR Apache-2.0` | Pure Rust JPEG XL |
| RAW Decode | `rawler` | `0.8.0` | `LGPL-2.1` | **Verify exact `only` vs `or-later` & linking obligations before Phase 1** (`dnglab/dnglab`) |
| SVG | `resvg` | `0.51.0` | `Apache-2.0 OR MIT` | Pure Rust SVG rendering |
| AI Runtime | `ort` | `2.0.0-rc.15` | `MIT OR Apache-2.0` | Pre-release RC; pin exact version. Windows builds include DirectML EP; track Windows ML plugin path |
| Plugins | `wasmtime` | `52.0.1` | `Apache-2.0 WITH LLVM-exception` | Phase 8 sandboxed WASM plugins |
| Vector | `lyon` / `kurbo` / `vtracer` | `1.0.19` / `0.13.2` / `1.1.0` | `MIT OR Apache-2.0` | Phase 7 vector engine & image tracing |
| Errors | `thiserror` / `anyhow` | `2.0.27` / `1.0.105` | `MIT OR Apache-2.0` | `thiserror` in libs, `anyhow` in bins |
| Serialization | `serde` / `serde_json` | `1.0.230` / `1.0.157` | `MIT OR Apache-2.0` | Versioned edit graphs & sidecars |
| Parallelism | `rayon` / `crossbeam-channel` | `1.12.0` / `0.5.17` | `MIT OR Apache-2.0` | Bounded channels + work-stealing |
| Hashing | `blake3` | `1.8.9` | `CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception` | Content hashing & cache keys |
| Tracing | `tracing` / `tracing-subscriber` | `0.1.45` / `0.3.24` | `MIT` | Structured offline diagnostics |
| Testing/Bench | `criterion` / `proptest` | `0.8.2` / `1.12.0` | `Apache-2.0 OR MIT` / `MIT OR Apache-2.0` | Unit benches + property tests |
| Policy | `cargo-deny` | `0.22.3` | `MIT OR Apache-2.0` | CI license, advisory, and ban gate |

## Key Technical Findings
1. **Slint + wgpu version skew:** Latest `wgpu` on crates.io is `31.0.1`, while `slint 1.19.1` integrates with `wgpu 30.x` (`unstable-wgpu-30`). Pinning `wgpu = "30.0.2"` ensures zero-copy `Image::try_from<wgpu::Texture>()` and shared `Device`/`Queue` without CPU readback.
2. **Slint licensing:** Combined binary distributed under `GPL-3.0-or-later` satisfies Slint's `GPL-3.0-only` open-source license cleanly.
3. **ONNX Runtime (`ort`):** DirectML is in sustained engineering; `ort` Windows prebuilt binaries still ship with DirectML EP enabled (`ep::DirectML`) and fall back silently to CPU if registration fails. Track ONNX Runtime's Windows ML / plugin EP path as it stabilizes in Phase 4.
4. **Native build dependency warning:** `libjpeg-turbo` requires `cmake`/`nasm` when built from source; prefer pure-Rust `zune-jpeg` first in Phase 1 and benchmark against `libjpeg-turbo` before adding C/asm toolchain complexity.

## Sources
- https://crates.io/api/v1/crates/ (queried 2026-12-29)
- https://docs.rs/slint/latest/slint/wgpu_30/index.html (via Context7, 2026-12-29)
- https://docs.rs/slint/latest/slint/docs/cargo_features/index.html (via Context7, 2026-12-29)
- https://github.com/pykeio/ort (via Context7, 2026-12-29)
- https://onnxruntime.ai/docs/execution-providers/DirectML-ExecutionProvider.html (cited in master spec; re-verified 2026-12-29)

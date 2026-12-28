# Architecture

## Stack (validate in Phase 0, record ADRs)
| Area | Choice | Fallback |
|---|---|---|
| UI | Slint, Fluent style (GPL option) | egui with custom theme |
| Canvas | wgpu (D3D12) | software adapter |
| Window/OS | winit, windows-rs | — |
| Decode | zune-*, image, libjpeg-turbo, jxl-oxide, WIC (HEIC), rawler (LGPL), resvg | LibRaw |
| Catalog | SQLite (rusqlite) + FTS5 + local vector index | — |
| AI | ort (ONNX Runtime) | candle |
| Video | Media Foundation | — |
| Plugins | WASM (wasmtime), sandboxed | Rhai scripts |

Spike gate: Slint + shared wgpu texture, 4K pan/zoom at display refresh, IME, Narrator. Fail = switch.

## Crates
rustyphotos-app, -ui, -contracts, -codec, -color, -meta, -cache, -render, -graph, -tools, -vector, -ai, -library, -memories, -video, -platform, -plugins, -cli

## Speed design
Memory-mapped IO; EXIF thumbnail or DCT-scaled decode first; progressive swap to full; prefetch 3 next + 1 previous; LRU RAM + VRAM + disk thumbnail cache; virtualized grid; lazy-load AI and editor; optional resident tray process (off by default); PGO release builds.

## Budgets (reference: 6-core CPU, integrated GPU, 16 GB, NVMe)
| Metric | p95 target |
|---|---|
| Cold start to first pixel, 24 MP JPEG | 200 ms |
| Warm open | 80 ms |
| Next photo (prefetched) | 16 ms |
| Grid scroll, 100k items | no frame over 16 ms |
| Slider response, 24 MP preview | 33 ms |
| Brush latency | 16 ms |
| Export 24 MP JPEG, 10 adjustments | 1 s |
| Viewer idle RAM | 120 MB |
| Installer without models | 60 MB |
Targets are hypotheses until Phase 0 measures them. Release claim "faster than Photos" only with published numbers.

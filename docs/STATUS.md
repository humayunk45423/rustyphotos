# RustyPhotos Project Status

**Last updated:** 2026-12-29  
**Current Release:** `v1.4.0` (`v1.0.0` / `v1.1.0` / `v1.2.0` / `v1.3.0` / `v1.3.1` archived on Releases)

## Shipped in `v1.4.0`
- [x] **83–102 ms instant launch** (`winit` + `software` default renderer, parallel `<= 2560px` display downscale, lazy full-res on zoom > `1.5×`, `180 ms` thumbnail yield) — down from `1,316–1,439 ms` on `femtovg-wgpu`
- [x] **Fixed maximized `Gallery` shrink** (`1936×1048` → `1936×1048`, `Zoomed=True`)
- [x] **Windows 11 Fluent 2 UI** (`8px`/`12px` rounded corners, zero floating black toast, quiet status bar messages, exact original logo in titlebar/placeholders/modals)
- [x] **Explorer-grade Gallery**: Sort By (`Name`/`Modified`/`Created`/`Size`/`Type` + `Asc/Desc`), Group By (`Date`/`Type`/`Size`/`Favorites`), Format & Size filters, safe file Rename (`F2` + modal + sidecar move)
- [x] **Dedicated Settings modal**: Theme (`Auto`/`Light`/`Dark`), 5 Accent presets (**Rust Orange** default), Card Size, Filmstrip toggle, Wheel mode, Slideshow interval, Loop Folder, RAM/Disk cache controls, Confirm Delete, Data Folder, Updates
- [x] **Inspector polish**: fixed `General | Advanced` tabs, widened `432px` drawer, `11–11.5px` Consolas forensic text, inline `SHA-256` & `BLAKE3` Copy buttons
- [x] Tests: **20/20 passing** | `clippy -D warnings`: **0 warnings** | `cargo deny`: **all ok**

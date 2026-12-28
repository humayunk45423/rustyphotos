# RustyPhotos Project Status

**Last updated:** 2026-12-29  
**Current Release:** `v1.0.0` (Offline-first Windows photo viewer)

## Shipped in `v1.0.0`
- [x] License: canonical **GNU GPL v3.0 (`GPL-3.0-or-later`)**
- [x] Governance & OSS docs: `README.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `THIRD_PARTY.md`, `.github/workflows/ci.yml`, `.github/ISSUE_TEMPLATE/`
- [x] `crates/rustyphotos-contracts`: shared cross-crate contracts, 9/9 performance budget constants, edit-graph schema v1, `CancelToken` (7/7 unit tests passing, zero `unsafe`)
- [x] `crates/rustyphotos-codec`: dimension-bomb-safe probing, EXIF orientation, PNG/JPEG/GIF/BMP/TIFF/WebP/ICO/DDS decoding (2/2 unit tests passing, zero `unsafe`)
- [x] `crates/rustyphotos-app`: Slint Fluent dark/light viewer (`rustyphotos.exe`), background decode thread, keyboard shortcuts, zoom/fit/100%/rotate/flip, folder navigation, Info pane
- [x] `clippy --workspace --all-targets -- -D warnings` clean
- [x] `cargo deny check advisories bans licenses sources` passing (exit 0)
- [x] Packaged locally with Inno Setup 6.7.3 (`RustyPhotos-Setup-1.0.0-x64.exe` + portable `rustyphotos.exe` + `SHA256SUMS.txt`)

## Roadmap (Not Yet Implemented in `v1.0.0`)
- [ ] Viewer idle RAM optimization (measured ~142 MB vs 120 MB target)
- [ ] Remaining formats: AVIF, JPEG XL (`jxl-oxide`), SVG (`resvg`), PSD preview, HEIC (WIC/MSVC), RAW (pending `rawler` LGPL-2.1 `only` vs `or-later` verification)
- [ ] Pan/drag canvas, pixel grid, thumbnail filmstrip, HDR/color management, editable metadata, Recycle Bin delete, print/share/wallpaper
- [ ] Library/SQLite catalog, timeline, albums, search, duplicates, Locked Folder
- [ ] Non-destructive Simple & Pro Editor, Vector tools, Offline AI, Memories & Video Studio, WASM plugins, CLI/MCP, code signing

# RustyPhotos Project Status

**Last updated:** 2026-12-29  
**Current Release:** `v1.2.0` (Published as Latest on GitHub Releases; `v1.0.0` and `v1.1.0` also archived on Releases)

## Shipped in `v1.2.0`
- [x] **Manual SHA-256-verified GitHub self-updater** (`src/updater.rs`, `ureq 3.6.1` native-tls + `sha2 0.11.3`, offline by default, HTTPS-only, strict host allowlist, progress bar, cancel, Install & Restart)
- [x] Compact Fluent 2 **About & Updates** modal (screenshot-verified)
- [x] Full Fluent 2 **Viewer** + **Gallery grid** + **Live Non-Destructive Edit dock** + **RGB Histogram Info drawer** + **Vector SVG icons**
- [x] Unit tests: **14/14 passing** (`rustyphotos-contracts`: 7, `rustyphotos-codec`: 4, `rustyphotos-app`: 3)
- [x] `clippy --workspace --all-targets -- -D warnings`: **0 warnings**
- [x] `cargo deny check advisories bans licenses sources`: **all ok** (exit 0)
- [x] Packaged locally with Inno Setup 6.7.3 (`RustyPhotos-Setup-1.2.0-x64.exe`, 8.84 MB + portable `rustyphotos.exe`, 21.96 MB + `SHA256SUMS.txt`)

## Next Toward Full v2.0 Production
- [ ] Viewer RAM optimization (measured ~247 MB with preview + thumbs + Slint renderer; target `<= 120 MB` idle)
- [ ] Additional formats: AVIF, JPEG XL (`jxl-oxide`), SVG (`resvg`), PSD preview, HEIC (WIC/MSVC), Camera RAW
- [ ] Persistent SQLite library catalog (`L01`–`L04`), timeline scrubber, albums, smart search
- [ ] Free-form interactive crop handle box, undo/redo history stack, sidecar persistence (`.rphoto`)
- [ ] Offline AI, Memories/Video Studio, Vector tools, WASM plugins, CLI/MCP, code signing

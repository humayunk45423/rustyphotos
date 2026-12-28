# RustyPhotos Project Status

**Last updated:** 2026-12-29  
**Current Build:** `v1.1.0` (Fluent 2 UI overhaul — built & visually screenshot-verified locally)

## Shipped in `v1.1.0`
- [x] Crisp original **vector SVG `<Path>` icons** (`ui/icons.slint`, explicit `fill: transparent` — zero Unicode tofu boxes)
- [x] Proper Windows 11 Fluent 2 scale (`13–15px` labels, `36px` rounded pills, borders, Dark/Light theme synced to Slint `Palette.color-scheme`)
- [x] **Viewer mode:** mouse-wheel zoom, drag-to-pan, double-click Fit/100%, floating circular Prev/Next arrows, scrollable thumbnail filmstrip (lazy LRU cache for large 3,400+ photo folders), Slideshow (3s), Fullscreen (`F11`), toast banners
- [x] **Gallery mode:** responsive visual thumbnail card grid with live search input, Favorites filter, Name/Size/Date sort, `Open Folder` picker
- [x] **Live Non-Destructive Edit mode:** 9 parallel (`rayon`) sliders (Exposure, Brightness, Contrast, Highlights, Shadows, Saturation, Warmth, Sharpness, Vignette), 10 one-click filter presets + strength, 6 centered crop aspect ratios, Rotate L/R, Flip H/V, hold `Compare`, `Reset`, `Save Copy…` (originals never modified)
- [x] **Info & Histogram drawer:** live RGB + Luminance histogram, file properties, megapixels, camera/lens/ISO/aperture/shutter/focal length/date EXIF, `Reveal in Explorer`, `Copy Path`, `Copy Image`, `Delete to Recycle Bin` (with confirmation bar)
- [x] Persistent local Favorites & theme (`%LOCALAPPDATA%\RustyPhotos\state.json`, zero network)
- [x] Unit tests: **11/11 passing** (`rustyphotos-contracts`: 7, `rustyphotos-codec`: 4)
- [x] `clippy --workspace --all-targets -- -D warnings`: **0 warnings**
- [x] `cargo deny check advisories bans licenses sources`: **all ok** (exit 0)

## Next Toward Full v2.0 Production
- [ ] Viewer RAM optimization (measured ~247 MB with preview + thumbs + Slint renderer; target `<= 120 MB` idle)
- [ ] Additional formats: AVIF, JPEG XL (`jxl-oxide`), SVG (`resvg`), PSD preview, HEIC (WIC/MSVC), Camera RAW
- [ ] Persistent SQLite library catalog (`L01`–`L04`), timeline scrubber, albums, smart search
- [ ] Free-form interactive crop handle box, undo/redo history stack, sidecar persistence (`.rphoto`)
- [ ] Offline AI, Memories/Video Studio, Vector tools, WASM plugins, CLI/MCP, code signing

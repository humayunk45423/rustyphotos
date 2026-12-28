# Changelog

All notable changes to **RustyPhotos** are documented in this file.  
Format follows [Keep a Changelog](https://keepachangelog.com/) and [Semantic Versioning](https://semver.org/).

## [1.2.0] - 2026-12-29

### Added
- **Manual GitHub Releases self-updater (`updater.rs`):**
  - Offline by default: zero background or startup network calls; checks only when the user clicks **Check for Updates**.
  - HTTPS-only requests via `ureq 3.6.1` with Windows native Schannel TLS and strict GitHub domain allowlist.
  - Numeric SemVer comparison (ignoring drafts and prereleases).
  - Mandatory SHA-256 verification against `SHA256SUMS.txt` (`sha2 0.11.3`), streaming progress bar, cancellation support, and 128 MiB size cap; deletes file immediately on mismatch.
  - One-click **Install & Restart** launching Inno Setup cleanly (`/SILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS`) and **Release Notes** link.
- Compact Fluent 2 **About & Updates** modal triggered from the top bar.
- 3 new updater unit tests (SemVer comparison, `SHA256SUMS.txt` parsing, URL allowlist).

### Security & Audits
- `cargo deny check advisories bans licenses sources` passing (`CDLA-Permissive-2.0` allowed for `webpki-root-certs`).

## [1.1.0] - 2026-12-29

### Added
- **Fluent 2 UI redesign** with original vector SVG `<Path>` icons (`ui/icons.slint`, explicit `fill: transparent` — zero Unicode tofu boxes), readable `13–15px` typography, `36px` rounded buttons, borders, and synced Dark/Light `Palette.color-scheme`.
- **Viewer mode enhancements:** mouse-wheel zoom, drag-to-pan, double-click Fit/100%, floating circular Prev/Next arrows, lazy LRU **thumbnail filmstrip** (handles 3,400+ photo folders), Slideshow (3s), Fullscreen (`F11`), toast banners.
- **Gallery mode:** top-aligned responsive **thumbnail card grid**, custom bordered Search input, Favorites filter, Name/Size/Date sort, and `Open Folder` picker.
- **Live Non-Destructive Edit mode:** parallel (`rayon`) engine with 9 sliders (Exposure, Brightness, Contrast, Highlights, Shadows, Saturation, Warmth, Sharpness, Vignette), 10 filter presets + strength, 6 centered crop aspect ratios, Rotate L/R, Flip H/V, hold **Compare**, **Reset**, and **Save Copy…** (originals never modified).
- **Info & Histogram drawer:** live RGB + Luminance histogram, megapixels, extended EXIF (camera, lens, ISO, aperture, shutter, focal length, date), **Reveal in Explorer**, **Copy Path**, **Copy Image**, **Delete to Recycle Bin** (with confirmation bar), and persistent local Favorites (`%LOCALAPPDATA%\RustyPhotos\state.json`).
- 2 new codec unit tests (crop/filter preset pipeline and fixed histogram dimensions).

### Fixed
- Eliminated broken Unicode rotate icons (`▯`).
- Fixed Details drawer horizontal clipping on long file paths.
- Fixed Gallery search input contrast in Light mode and top alignment on small folders.
- Fixed filled-interior artifact on outline vector icons (`zoom-in`, `zoom-out`, `flip-h`, `flip-v`, `play`).

## [1.0.0] - 2026-12-29

### Added
- Initial tagged Windows release: offline-first Slint photo viewer (`rustyphotos.exe`) and per-user Inno Setup installer (`RustyPhotos-Setup-1.0.0-x64.exe`).
- Safe dimension-checked decoding for JPEG, PNG, GIF, BMP, TIFF, WebP, ICO, and DDS with EXIF orientation and background worker thread + `CancelToken`.
- `rustyphotos-contracts` shared crate (edit-graph schema v1, 9 performance budget constants, `CancelToken`), `THIRD_PARTY.md`, `deny.toml`, GitHub Actions CI, and `GPL-3.0-or-later` license.

## [0.1.0] - 2026-12-29 (local milestone)
- First local working viewer build and Inno Setup packaging milestone on Desktop before tagging `v1.0.0`.

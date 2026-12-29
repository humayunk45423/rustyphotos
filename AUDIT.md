# RustyPhotos — Phase 0 Audit (`v1.7.1` → `1.8.0` Readiness)

> **Scope:** Phase 0 read-only audit per [`RustyPhotos 1.8.0.md`](file:///C:/Users/Humayoun/Desktop/RustyPhotos%201.8.0.md) (§0.2 & §8).
> **Code changes made:** **None.** Only this file (`AUDIT.md`) was added.
> **Audited revision:** `1727224` (`v1.7.1`, tag `v1.7.1`), 2026-12-29.
> **Status:** Stopped for human review before Phase 1.

---

## 1. Repository, Modules & Architecture

### Workspace Layout (3 crates)
| Crate | Role | Rust Version / Edition / License | Direct Dependencies |
|---|---|---|---|
| `rustyphotos-contracts` | Shared types (`MediaId`, `ImageFormat`, `Dimensions`, `EditGraph`, `BlendMode`, `CancelToken`, `PERFORMANCE_BUDGETS`) | `1.98` / `2024` / `GPL-3.0-or-later` | `serde`, `serde_json`, `thiserror` |
| `rustyphotos-codec` | Safe dimension-checked decoding (`zune-jpeg` + `image`), EXIF, non-destructive edits, histogram, thumbnails, forensic byte analyzer, `.rphoto.json` sidecar | `1.98` / `2024` / `GPL-3.0-or-later` | `blake3`, `image` (`png,gif,bmp,tiff,webp,ico,jpeg,dds`), `kamadak-exif`, `rayon`, `rustyphotos-contracts`, `serde`, `serde_json`, `sha2`, `thiserror`, `zune-core`, `zune-jpeg` |
| `rustyphotos-app` (`rustyphotos.exe`) | Slint Fluent 2 GUI (`winit` + `software` default renderer), Explorer gallery, Viewer, Edit dock, Forensic Inspector, Theme Studio, Win32 DWM chrome, manual GitHub updater | `1.98` / `2024` / `GPL-3.0-or-later` | `anyhow`, `arboard`, `dirs`, `open`, `rfd`, `rustyphotos-codec`, `rustyphotos-contracts`, `serde`, `serde_json`, `sha2`, `slint` (`1.19.1`), `trash`, `ureq` (`3.6.1`, `native-tls`) |

### File Inventory (non-empty lines via `Measure-Object -Line` / exact byte size)
| File | Lines (non-empty) | Bytes | Responsibility |
|---|---:|---:|---|
| [app.slint](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/ui/app.slint) | 2,899 (3,131 raw) | 188,017 | Monolithic UI shell (Welcome, Viewer, Gallery, Edit dock, Inspector, Settings modal, Updater UI, Rename & Custom Filter modals) |
| [main.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/main.rs) | 1,993 (2,058 raw) | 78,309 | Startup, backend selection, async worker threads, UI callbacks, edit/export/forensic/updater wiring |
| [controls.slint](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/ui/controls.slint) | 590 (662 raw) | 24,295 | `Theme` global tokens + 10 shared widgets (`IconBtn`, `PrimaryBtn`, `ModeTab`, `DropdownBtn`, `MenuOption`, `AdjSlider`, `InfoRow`, `ChipBtn`, `ToggleSwitch`, `SettingsNavItem`) |
| [editor.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-codec/src/editor.rs) | 651 (701 raw) | 23,735 | `EditParams`, 10 `FilterPreset`, 6 `CropPreset`, `apply_edits`, `render_histogram_rgba`, `fast_downscale_rgba`, `save_rgba_copy` |
| [icons.slint](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/ui/icons.slint) | 409 (412 raw) | 21,516 | 42 custom original vector `Path` icons (`VectorIcon`) |
| [updater.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/updater.rs) | 490 (541 raw) | 18,825 | Manual click-only GitHub Releases updater with 302 fallback + SHA-256 verification |
| [forensic.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-codec/src/forensic.rs) | 449 (485 raw) | 17,185 | Read-only byte analyzer (`SHA-256`, `BLAKE3`, magic/mismatch, Shannon entropy, trailing bytes, chunk/marker map, 64 B hex dump, raw EXIF dump, marker scan) + `SidecarMeta` (`.rphoto.json`) |
| [actions.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/actions.rs) | 387 (415 raw) | 14,422 | Folder scan, Explorer sort/group/filter, safe rename, clipboard copy, Explorer reveal, Recycle Bin delete |
| [codec/lib.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-codec/src/lib.rs) | 342 (369 raw) | 12,891 | Dimension-checked probing, `DEFAULT_MAX_DECODE_PIXELS` (250 MP), `zune-jpeg` fast path + EXIF thumbnail preview |
| [theme_engine.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/theme_engine.rs) | 276 (292 raw) | 9,603 | Live Windows DWM `AccentColor`, WCAG 2.0 `readable_accent`, `#RRGGBB` parser, 12 preset chrome tables, `themes\` folder bootstrap |
| [graph.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-contracts/src/graph.rs) | 256 (277 raw) | 8,215 | Defined edit-graph schema & 27 `BlendMode` enum variants (contract ready; not yet wired into `editor.rs`) |
| [state.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/state.rs) | 225 (243 raw) | 8,123 | `LocalPrefs` (`%LOCALAPPDATA%\RustyPhotos\state.json`), `ThemeMode::Auto/Light/Dark`, favorites |
| [media.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-contracts/src/media.rs) | 234 (256 raw) | 7,634 | `MediaId`, `ImageFormat` (14 variants), `Dimensions`, `Orientation`, `MetadataSnapshot` |
| [thumbs.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/thumbs.rs) | 213 (232 raw) | 7,620 | Two-tier RAM LRU + disk `.rawt` thumbnail cache (`%LOCALAPPDATA%\RustyPhotos\thumbcache`) |
| [win32_dwm.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/win32_dwm.rs) | 157 (172 raw) | 5,750 | Raw Win32 FFI (`dwmapi.dll` + `user32.dll`) for dark titlebar, caption/text color, rounded corners, Mica/Acrylic backdrop |
| [budget.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-contracts/src/budget.rs) | 92 (97 raw) | 2,753 | 9 performance budget constants |
| `meta.rs`, `library.rs`, `error.rs`, `job.rs`, `build.rs`, `contracts/lib.rs` | 15–62 each | 451–2,492 | EXIF details, library contract stubs, `CancelToken`, error types, `windres` icon embed |

### Renderer & `unsafe` Audit
- **Default renderer ([main.rs:1971-1976](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/main.rs#L1971-L1976)):** Uses `winit` + `software` when `SLINT_BACKEND` is unset (chosen intentionally to avoid ~1.4 s DX12/wgpu dual-GPU wake-up).
- **Only `unsafe` in workspace:** [win32_dwm.rs:8](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/win32_dwm.rs#L8) (`#[allow(unsafe_code)]`) calling `DwmSetWindowAttribute`, `EnumWindows`, `GetWindowThreadProcessId`, `IsWindowVisible`, `GetWindowTextLengthW`, `GetWindowRect`, and `RedrawWindow`. Workspace root denies `unsafe_code = "deny"`.

### Packaging, Assets & Existing Docs
- Installer: [packaging/rustyphotos.iss](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/packaging/rustyphotos.iss), [packaging/rustyphotos.ico](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/packaging/rustyphotos.ico), [crates/rustyphotos-app/build.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/build.rs) (`windres`).
- Branding assets: `assets/rustyphotos.svg` (605,922 B, exact original logo untouched), `assets/rustyphotos.ico` (57,824 B), `assets/logo-256.png` (32,940 B), `assets/logo-64.png` (4,875 B).
- Existing docs: `README.md`, `LICENSE`, `THIRD_PARTY.md`, `models/registry.toml`, `docs/{AI,ARCHITECTURE,EDITOR,FEATURES,ROADMAP,STATUS,UI}.md`, `docs/adr/{0001,0002}.md`, `docs/design/ControlSystemSpec.html`, `docs/handoffs/phase0-gate.md`, `docs/research/{ai-models-licenses,stack-crates}.md`.
- **Missing required docs:** `PRIVACY.md` (`False`), `DECISIONS.md` (`False`).

---

## 2. Existing Features vs `RustyPhotos 1.8.0.md` Gap Matrix

| Area | Implemented in `v1.7.1` | Partial | Not Implemented Yet |
|---|---|---|---|
| **Formats / Decode** | JPEG (`zune-jpeg` + EXIF thumb fast path), PNG, GIF, BMP, TIFF, WebP, ICO, DDS; 250 MP bomb cap; EXIF orientation | `ImageFormat` enum knows AVIF, HEIC, JXL, SVG, PSD, RAW, but `is_decodable_now()` rejects them | AVIF, HEIC, JXL, SVG (`resvg`), PSD reader, RAW |
| **Viewer** | Instant open + `DISPLAY_MAX_EDGE = 2560` worker downscale, Prev/Next, Zoom/Fit/100%, Rotate/Flip (non-destructive), Favorite, Copy, Reveal Explorer, Recycle Bin delete (confirm option), Slideshow, Fullscreen (`F11`), Rename (`F2`), Filmstrip toggle, keyboard shortcuts | `…` overflow menu not used (actions are icon pill docks); no Print button | Print, video playback, color-managed ICC rendering |
| **Gallery** | Folder scan (capped at `GALLERY_MAX_ITEMS = 160`), search box, Explorer `Sort` (`Name/Date Modified/Date Created/Size/Type` + asc/desc), `Group` (`None/Date Month/Type/Size/Favorites`), `Filter ▾` dropdown + `Custom Filter…` modal, two-tier thumb cache | No persistent catalog/DB yet; only current opened folder (no multi-folder index) | Left nav (`Gallery, Favourites, People, Albums, Memories, Create, Folders`), SQLite catalog, >160 items virtualization, Memories/Recaps, Albums, People |
| **Edit (Non-destructive)** | 9 sliders (`AdjSlider`: Exposure, Brightness, Contrast, Highlights, Shadows, Saturation, Warmth, Sharpness, Vignette), 10 `FilterPreset` + strength slider, 6 `CropPreset`, Compare original, Reset, Save Copy (via `image::DynamicImage::save`), live RGB histogram, `.rphoto.json` sidecar metadata | `graph.rs` defines 27 `BlendMode` & `EditGraph` contracts, but `editor.rs` applies flat `EditParams` only | Left tool bar (19 tool groups: Move, Marquee, Lasso, Smart Select, Crop/Perspective/Slice, Eyedropper/Ruler/Count, Heal/Clone/History Brush, Eraser, Fill, Focus, Tone, Pen, Text, Path Select, Shape, Hand/Rotate/Zoom, FG/BG/Quick Mask); Layers/Masks/Properties/History panels; command-based undo/redo; autosave; `.rpx` format; SVG/PDF export; Illustrator vector suite (Pathfinder, Shape Builder, Offset Path, Image Trace, Artboards, Repeat); tiled GPU canvas |
| **Inspector / Forensic** | `General` + `Advanced` tabs; `SHA-256`, `BLAKE3`, magic vs extension mismatch warning, Shannon entropy, trailing/appended bytes, container map (PNG chunks / JPEG segments), embedded text (`COM`/`tEXt`/`iTXt`), 64 B hex header dump, all raw EXIF tags, GPS decimal coordinates (no map tiles), marker byte scan (`EXIF/XMP/C2PA/ICC/IPTC/JFIF/GIMP/Google/ZIP`), plain-text report copy | `C2PA` & `XMP` & `IPTC` are detected as marker strings only — not parsed/verified | Read-only lock indicator + before/after hash check, full XMP/IPTC parsing, embedded thumbnail compare, offline C2PA manifest/signature check, appended-data extractor, JPEG quantization tables, ELA / noise map / bit-plane / clone detection (labeled indicators), side-by-side & diff compare, batch hash manifest, PDF/JSON report export, hash-chained case log, metadata cleaner (copy) |
| **Theme & Settings** | 12 curated presets + Auto (Windows sync), 8 accents + live Windows DWM `AccentColor` + custom `#RRGGBB` + WCAG `readable_accent`, glass modes (Solid/Mica/Acrylic/Glass), opacity/tint/border/radius/density/font-scale controls, 5 Settings tabs (`Appearance`, `Viewer`, `Performance`, `Privacy`, `About & Updates`), inline GitHub updater | `theme_engine.rs` creates `%LOCALAPPDATA%\RustyPhotos\themes\README-themes.txt`, **but does NOT parse/load `theme.toml` color overrides at runtime** (`list_theme_folders` has `#[allow(dead_code)]`) | `Settings → AI & Models`, `Settings → Shortcuts`, `Settings → Privacy → Offline lock` toggle, high-contrast theme mode, Snap Layouts verification, 100–200% full matrix testing |
| **Create** | — | — | JSON templates, Collage (2–9), Meme, Social presets (10 sizes), editable slots, local import/export |
| **Local AI** | `models/registry.toml` schema exists (all 5 candidates `enabled = false`, zero weights bundled) | — | Offline model pack file loader + SHA-256 verifier, bundled ONNX Runtime (DirectML/CPU, telemetry disabled), YuNet+SFace People, BiRefNet/U²-Net, SAM 2, LaMa/Telea, Real-ESRGAN, CLIP search, OCR, AI disclosure metadata |
| **Privacy & Updater** | Offline by default; zero telemetry/accounts; manual click-only `ureq` updater with GitHub host allowlist + SHA-256 check against `SHA256SUMS.txt` | Updater does **not** show URL confirmation before clicking `Check for Updates`; no `Offline lock` toggle | `PRIVACY.md`, `cargo deny` network-crate ban rule, OneDrive online-only guard, packet-monitor release verification |

---

## 3. Measured Performance Baseline (`v1.7.1` Release Build)

**Artifacts measured:**
- [dist/rustyphotos.exe](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/dist/rustyphotos.exe): `26,857,984` bytes (`25.6 MB`)
- [dist/RustyPhotos-Setup-1.7.1-x64.exe](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/dist/RustyPhotos-Setup-1.7.1-x64.exe): `9,897,234` bytes (`9.4 MB`)
- Test images: `bench_12mp.jpg` (`3,036,052` B), `bench_24mp.jpg` (`6,066,494` B)
- Unit tests present (by `#[test]` count): **26 total** (`rustyphotos-contracts`: 7, `rustyphotos-codec`: 6, `rustyphotos-app`: 13)

**Cold start & Working Set RAM (5 runs each, `Start-Process` → visible `HWND` + non-empty `MainWindowTitle`; WS measured after 1.5 s settle):**

| Scenario | Runs (ms) | Median (ms) | `WorkingSet64` Median (MB) | `1.8.0.md` §9 Target | Status |
|---|---:|---:|---:|---|---|
| Cold start — Welcome (empty) | 187, 67, 61, 62, 62 | **62 ms** | **29.2 MB** | < 700 ms (`budget.rs` idle RAM < 120 MB) | Pass (window+title) |
| Cold start — `bench_12mp.jpg` | 67, 63, 62, 77, 77 | **67 ms** | **116.6 MB** | < 700 ms | Pass (window+title; see caveat) |
| Cold start — `bench_24mp.jpg` | 73, 61, 60, 62, 94 | **62 ms** | **158.6 MB** | < 700 ms (`budget.rs` idle RAM < 120 MB) | **Caveat:** window+title only; 24 MP WS is **158.6 MB** |

> **Honest measurement caveats (do not misreport as verified):**
> - The PowerShell timer stops when the window handle and title appear (`bench_24mp.jpg — RustyPhotos`), **not** at GPU/software first-pixel present of the decoded 24 MP bitmap (decode runs asynchronously with EXIF thumbnail fast path). Phase 1/2 should add an in-app timestamp log (gated behind an env flag or bench harness) to measure true **first-pixel** time.
> - **Not yet measured on `v1.7.1`:** Next photo latency (target `< 50 ms`; `budget.rs` `< 16 ms`), gallery scroll / panel switch fps (target `60 fps`), slider preview latency (target `< 33 ms`), brush latency (target `< 20 ms`, no brush yet), export 24 MP JPEG time.
> - Because `v1.7.1` is already fast on launch, its baseline (not just 700 ms) becomes the regression bar per §9.

---

## 4. Network Calls, Subprocesses & `unsafe` Audit

### Network Access (full workspace grep for `ureq|reqwest|hyper|TcpStream|UdpSocket|std::net|http://|https://`)
**Only HTTP client in workspace:** `ureq` (`3.6.1`, `default-features = false, features = ["native-tls", "gzip", "json"]`), imported **only** in [updater.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/updater.rs). Zero telemetry, zero background timers, zero startup requests.

| File:Line | Mechanism | Exact Destination / Purpose | Trigger |
|---|---|---|---|
| [updater.rs:23](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/updater.rs#L23), [238-243](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/updater.rs#L238-L243) | `ureq::Agent::get` (TLS) | `https://api.github.com/repos/humayunk45423/rustyphotos/releases/latest` | Explicit click only (*Check Updates*) |
| [updater.rs:26](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/updater.rs#L26), [168-179](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/updater.rs#L168-L179) | `ureq::Agent::get` (TLS) | `https://github.com/humayunk45423/rustyphotos/releases/latest` (302 redirect fallback on HTTP 403/error) | Explicit click fallback |
| [updater.rs:208-210](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/updater.rs#L208-L210), [359-384](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/updater.rs#L359-L384) | `ureq::Agent::get` (TLS) | Allowlisted hosts only: `github.com`, `api.github.com`, `release-assets.githubusercontent.com`, `objects.githubusercontent.com` (`SHA256SUMS.txt` + `RustyPhotos-Setup-*-x64.exe`, max 128 MiB) | Explicit click (*Download*) |
| [forensic.rs:399](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-codec/src/forensic.rs#L399) | Literal byte slice (not network) | `b"http://ns.adobe.com/xap"` (XMP marker detection) | Local byte scan |

### Subprocesses (`Command::new` / `open::that`)
| File:Line | Command | Purpose |
|---|---|---|
| [build.rs:30](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/build.rs#L30) | `windres` | Build-time Windows icon resource compilation |
| [state.rs:74](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/state.rs#L74) | `reg query ... AppsUseLightTheme` | Startup/auto detect Windows light/dark mode (`CREATE_NO_WINDOW`) |
| [theme_engine.rs:84](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/theme_engine.rs#L84) | `reg query ... AccentColor` | Detect Windows DWM accent color when enabled (`CREATE_NO_WINDOW`) |
| [actions.rs:300](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/actions.rs#L300) | `explorer.exe /select,` | User action: reveal file in Explorer |
| [actions.rs:310](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/actions.rs#L310) | `open::that` | Non-Windows fallback reveal folder |
| [main.rs:974](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/main.rs#L974), [983](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/main.rs#L983) | `open::that` | User click: open local app data / `themes\` folder |
| [main.rs:1260](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/main.rs#L1260) | `open::that` | User click: open GitHub Release Notes URL in default browser |
| [updater.rs:454](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/updater.rs#L454) | `Command::new(installer_path)` | Launch SHA-256-verified Inno Setup installer (`/SILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS`) |

**Privacy gap vs §1:** No URL preview prompt before *Check for Updates*; no `Offline lock` toggle in `Settings → Privacy`; `main.rs:1260` opens browser URL directly without offline-lock gating; no packet-monitor test artifact yet.

---

## 5. Dependencies, Licenses & `cargo-deny` Result

### `cargo-deny check --hide-inclusion-graph`
- **Result:** `advisories ok, bans ok, licenses ok, sources ok` (exit code **`0`**).
- **Warnings / gaps found:**
  1. **Target mismatch:** [deny.toml:5-8](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/deny.toml#L5-L8) lists `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc`; local portable toolchain is `x86_64-pc-windows-gnu`.
  2. **Unmatched allowances:** `LGPL-2.1-or-later` and `LGPL-3.0-or-later` trigger `warning[license-not-encountered]` (unused right now).
  3. **Duplicate crate versions (`multiple-versions = "warn"`):** `glow` (`0.17.0`/`0.18.0`), `hashbrown` (`0.14.5`/`0.16.1`/`0.17.2`), `syn` (`2.0.119`/`3.0.12`), `windows-link` (`0.2.1`/`0.101.0`), `windows-sys` (`0.52.0`/`0.61.2`/`0.101.0`).
  4. **Missing network-crate ban:** `deny.toml` does not yet ban networking crates (`reqwest`, `hyper`, `curl`, `surf`, `isahc`, etc.) or scope `ureq` to an optional updater feature.

### `THIRD_PARTY.md` Drift
- [THIRD_PARTY.md](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/THIRD_PARTY.md) lists `rawler` (`0.8.0`) and `ort` (`2.0.0-rc.15`), neither of which is in `Cargo.toml` or `Cargo.lock`.
- Workspace `Cargo.toml` pins `wgpu`, `winit`, `windows`, `jxl-oxide`, `resvg`, `rusqlite`, `criterion`, `proptest`, `crossbeam-channel`, `tracing`, `tracing-subscriber` — **none are directly depended upon by any workspace crate yet** (though `wgpu`/`winit` enter transitively via `slint`).
- `kamadak-exif`, `zune-core`, `image`, `rfd`, `slint-build`, `thiserror` are directly linked in crates but omitted from `THIRD_PARTY.md`'s highlighted summary list.
- `theme_engine.rs` notes inspiration from `gelenmedya/rustyfiles` (MIT — original implementation); worth explicitly recording in `THIRD_PARTY.md` if kept.

---

## 6. UI Token & §9 Polish Audit

### Tokenization & Hardcoded Literals
- **No `tokens.slint` file exists** — `Theme` lives inside [controls.slint:11-172](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/ui/controls.slint#L11-L172).
- Hardcoded literals counted across UI files:

| File | `border-radius: Npx` | `padding*: Npx` | `spacing: Npx` | `font-size: Npx` | `height: Npx` | `#RRGGBB` hex | `rgba(` |
|---|---:|---:|---:|---:|---:|---:|---:|
| `app.slint` | 13 | 92 | 138 | 117 | 99 | 33 | 0 |
| `controls.slint` | 6 | 12 | 8 | 12 | 10 | 94 | 1 |
| `icons.slint` | 0 | 0 | 0 | 0 | 0 | 1 | 0 |

### Specific §2 / §9 Deltas
- **Button sizing:** `Theme.btn-h` is `34 / 38 / 42 px` (`Compact / Standard / Large`), `Theme.icon-px` is `18 / 19 / 21 px`. §9 targets a single `32 px` button family (`32×32` icon buttons, `20 px` icons).
- **Corner radii:** Currently user-configurable (`0/4/8/12/16 px`, default `8 px`). §2 specifies `4 px` controls / `8 px` cards; decide whether to keep user-selectable radius presets with `4/8` default.
- **Typography:** Uses `"Segoe UI Variable Text"` / `"Segoe UI Variable Display"` (matches §2) and `"Consolas"` for forensic hex/monospace.
- **Icons:** 42 custom original `VectorIcon` paths (see conflict below).
- **Tooltips & shortcuts:** 15 `tooltip:` properties in `app.slint`; several toolbar buttons lack keyboard shortcuts (`Rotate Left`, `Flip H`, `Flip V`, `Slideshow`, `Reveal in Explorer`, `Settings & Updates`).
- **Accessibility:** Only **19** `accessible-*` attributes across all `.slint` files — far below full Narrator/screen-reader coverage for Gallery cards, sliders, Settings tabs, and dialogs.
- **Screenshot matrix:** Not yet automated across all themes × `100/125/150/200%` × min/`1366×768`/`1920×1080`/4K × states.
- **Monolith risk:** `app.slint` (2,899 non-empty lines) and `main.rs` (1,993 non-empty lines) are too large to add 19 tool groups, Create, and Forensic UI safely without modularizing into `tokens.slint` + screen/component files first.

---

## 7. Decisions & Conflicts Requiring Human Review Before Phase 1

1. **Icon Pack Conflict (`AGENTS.md` #6 vs `1.8.0.md` §2):**
   - `AGENTS.md` #6 forbids **Microsoft** assets/icons/artwork.
   - `RustyPhotos 1.8.0.md` §2 explicitly asks for **Fluent UI System Icons (MIT)** (`microsoft/fluentui-system-icons`).
   - *Options:* (A) Explicitly amend `AGENTS.md` #6 to allow MIT-licensed Fluent UI System Icons with attribution in `THIRD_PARTY.md`, **or** (B) expand our original `VectorIcon` set (or use Lucide/ISC / Tabler/MIT — non-Microsoft) to keep `AGENTS.md` #6 strictly intact.
2. **Renderer & GPU Canvas (`software` vs `wgpu`):**
   - Keeping `winit` + `software` as default preserves ~62 ms window open.
   - Phase 3 asks for **tiled GPU rendering** (layers, masks, brush `< 20 ms` at 24 MP) and §2 asks to test Mica backdrop.
   - *Proposal:* Keep `software` default for instant Viewer launch, and lazily initialize/switch to a `wgpu` canvas (or hybrid D3D12/offscreen texture) **only** when entering Editor/brush mode — record choice in `DECISIONS.md` after testing Mica under `software`.
3. **Win32 DWM FFI vs `windows` crate:**
   - [win32_dwm.rs](file:///f:/Me%20&%20My%20Docs/1.%20Recent%20Projects/rustyphotos/crates/rustyphotos-app/src/win32_dwm.rs) uses raw `unsafe extern "system"` FFI (`#[allow(unsafe_code)]`), while `windows = "0.101.0"` is already in workspace `Cargo.toml`. Switching removes custom raw ABI structs at a small compile-time cost.
4. **`theme.toml` & Radius Spec:**
   - Keep `theme.toml` runtime parsing (currently missing — only folder bootstrap exists) and decide whether §2's `4 px controls / 8 px cards` replaces the user-selectable radius selector or simply becomes the default preset.
5. **`deny.toml` Targets:**
   - Add `x86_64-pc-windows-gnu` (our active local toolchain) alongside `msvc` targets, remove unused LGPL allowances until `rawler` is actually added, and add `[bans.deny]` for networking crates outside the updater.
6. **Modularizing `app.slint` / `main.rs`:**
   - Confirm whether Phase 2 may split `controls.slint` → `tokens.slint` + shared components and split `app.slint` into per-screen `.slint` files (`viewer.slint`, `gallery.slint`, `editor.slint`, `inspector.slint`, `settings.slint`, `dialogs.slint`) without changing behavior.
7. **Updater UX & `Offline lock` (Phase 1):**
   - Confirm exact UX: clicking *Check for Updates* opens an inline URL preview confirmation showing both endpoints (`api.github.com` + `github.com` redirect fallback), and `Settings → Privacy → Offline lock` disables both update checks and external release-notes browser launches.

---

## 8. Evidence Summary (Commands Run)
- `cargo-deny check --hide-inclusion-graph`: exit `0` — `advisories ok, bans ok, licenses ok, sources ok` (2 unused-license warnings, 5 duplicate-crate warnings).
- Cold-start PowerShell benchmark on `dist\rustyphotos.exe` (`v1.7.1`, 5 runs each): Welcome median `62 ms` / `29.2 MB` WS; `bench_12mp.jpg` median `67 ms` / `116.6 MB` WS; `bench_24mp.jpg` median `62 ms` / `158.6 MB` WS.
- Static workspace scans: zero networking crates besides `ureq` in `updater.rs`; only `win32_dwm.rs` has `#[allow(unsafe_code)]`; `26` `#[test]` unit tests; `42` `VectorIcon` glyphs; `19` `accessible-*` attributes.
- `git status --short`: clean except new untracked `AUDIT.md`.

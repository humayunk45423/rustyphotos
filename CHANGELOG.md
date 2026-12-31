# Changelog

All notable changes to **RustyPhotos** are documented in this file.  
Format follows [Keep a Changelog](https://keepachangelog.com/) and [Semantic Versioning](https://semver.org/).

## [1.9.5] - 2026-12-31

### Highlights
- **Real `Save` in Original Format (with `.bak` backup):** `Save ▾` menu now shows `Save` and `Save as copy` (no `.rpx project`). `Save` prompts for confirmation, writes a `.bak` backup beside the original, and atomically replaces the original file in its native format (`PNG`, `JPG`, `WebP`, `TIFF`, `BMP`).
- **Flush-Right `Compare` & `Save ▾`:** Removed `alignment: start` on `EditorOptionsBar` so `Compare` and `Save ▾` align flush right directly above `Edit Photo` with full button sizing across every tool.
- **Working Layer Drag-and-Drop Reorder:** Deferred `select-layer` to pointer-up so dragging no longer destroys the row `TouchArea` mid-drag; added hover `⋮⋮` grab grip and 2.5px blue drop indicator line.
- **Mathematically Proportional Layers Toolbar:** Replaced fixed/mismatched buttons with 6 equal `1/6`-width `LayerToolbarBtn` controls (`276px` min dock width, zero overflow). Shows icon + label (`New`, `Copy`, `Up`, `Down`, `Del`, `Flatten`) when expanded (`≥ 410px` inner width) and centered icons when contracted.
- **27-Mode Photoshop Blend Mode Dropdown:** Replaced the cycle button with a scrollable, grouped 27-mode dropdown with active checkmark (`on_layer_set_blend`).
- **Symmetric Effects Presets & Full-Width Blend Dropdown:** Enforced equal `(parent.width - 8px) / 2` widths on all 5 Effect preset rows (`Original`/`Auto`, etc.) and full dock-width `Blend:` dropdown.
- **Bulletproof 4-Sided Blue Segmented Borders:** Switched `OptionsIconGroup` to `spacing: 0px` with a dedicated `z: 15` 4-sided blue border overlay on the active segment.
- **Curated Release Notes Pipeline:** Raised in-app updater notes summary from `10` to `30` lines and updated `release.yml` to publish curated notes from `docs/releases/vX.Y.Z.md`.

## [1.9.4] - 2026-12-31

### Highlights
- **Crisp GPU Vector Lasso & Animated Marching Ants:** Replaced pixel-rasterized selection/lasso outlines with screen-space 1px dual-contrast SVG `Path` overlays and a `140ms` marching-ants timer (razor-sharp even on zoomed low-res photos).
- **Part-by-Part Text Styling (`TextStyleSpan`):** Added per-range style overrides (color, size, font family/style, bold, italic, underline), `Shift+Arrow`/`Shift+Home`/`Shift+End`/`Shift+Click` selection, highlight overlay, and `.rpx` round-trip persistence.
- **Real Vertical Type & Type Mask (`HM`/`VM`):** Implemented top-to-bottom column layout, hit-testing, horizontal caret bar, red mask preview tint, and commit-to-selection alpha extraction.
- **Pinned Layers Controls, Context Menu & Resizable Dock:** Pinned toolbar, `Blend:`, and `Layer Opacity` above the scrollable layer rows; added solid opaque right-click Layer Context Menu; added `col-resize` left-edge dock resizing persisted in `LocalPrefs::editor_dock_w`.
- **Dynamic Zero-Drift Popovers & Exact Sub-Tool Cursor Badges:** Anchored all 8 Options Bar popovers dynamically to the clicked button's coordinates, mapped `(editor-tool, editor-sub-tool)` to exact cursor badge icons, added live `+`/`−` modifier badges, and widened `AA` dropdown to `84px` so `"Smooth"` never elides.

## [1.9.3] - 2026-12-31

### Highlights
- **Full-Resolution Non-Destructive Editing & CoW Tile Undo:** 24 MP photos preserve full native resolution on export while using a fast scaled display proxy and 64×64 copy-on-write tile undo (`98.04 MB` after 24 strokes @ 24 MP).
- **Photoshop-Grade Type Engine (`parley` + `skrifa` + `tiny-skia`):** Live on-canvas text editing with English & Bangla shaping, 15 Warp presets, Character/Paragraph panels, searchable system font picker, Vector/Raster resolution mode, outline, and drop shadow.
- **Complete Toolset & Sharpened Original Icons:** Added Free Transform (`Ctrl+T`), Rulers (`Ctrl+R`), Grid (`Ctrl+'`), Magic Wand/Eraser flags, remaining sub-tools, `Alt+Right-Click` brush size/hardness HUD, and sharp original vector tool icons.

## [1.9.2] - 2026-12-30

### Highlights
- **Full-codebase bug bounty (60+ real bugs fixed):** Comprehensive audit across `rustyphotos-contracts`, `rustyphotos-codec`, `rustyphotos-app`, and all Slint UI files — zero new dependencies, zero bloat.
- **Safer `.rpx` projects, updater, and forensic logs:** Blocks zip-slip/path-traversal and dimension mismatches in `.rpx`, tightens GitHub updater URL/size validation, enforces offline lock directly inside update checks, and hardens SHA-256 forensic case-log chaining with canonical JSON payloads.
- **Zero-mismatch Gallery right-click & Delete:** Gallery context menu actions (`Favorite`, `Rotate`, `Copy`, `Reveal`, `Info`, `Delete`) now act synchronously on the exact right-clicked photo instead of racing the previous active photo, and deleting the last photo wipes all stale caches cleanly.
- **Sharper Editor undo, locking & crop behavior:** Fixes double-undo orphans on Text/Shape/Pen/Gradient layers, enforces layer locks across all mutating operations, keeps masks and History Brush snapshots aligned after crop/move, and hoists tool flyouts out of the clipped toolbar.
- **Faster, race-free async decoding & thumbnails:** Generation-checked thumbnail cache insertion (`insert_if_gen`), proper cancellation of startup decode and folder scans, OneDrive placeholder skips across every code path, and smooth `Space` temporary Hand pan.

### Fixed
- **Contracts & Codec (`rustyphotos-contracts`, `rustyphotos-codec`):**
  - `EditGraph::validate` now rejects `active_count > nodes.len()`.
  - `apply_edits` vignette fixed `u16::try_from` truncation on large canvases.
  - `parse_png_chunks` checked addition prevents 32-bit overflow; `parse_jpeg_segments` skips `0xFF` fill bytes and handles standalone markers cleanly.
  - `compute_ela_rgba` guards non-finite `gain`; `compute_noise_map_rgba` & `compute_clone_heatmap_rgba` use checked buffer math; `compute_diff_rgba` aligns RGBA length to 4-byte pixels.
  - `append_case_log` & `verify_case_log` use canonical JSON array payloads (immune to `|` delimiter injection) and fail loudly on corrupt tail lines instead of resetting to `GENESIS`.
  - `decode_jpeg_fast` validates `pixels.len() == expected`.
  - `LayerStack`: `add_layer` / `duplicate_active_layer` / `move_active_layer` push undo cleanly (no duplicate trailing undo); layer lock checked before `push_undo`/mutation across `cut_selection`, `flood_fill_or_erase`, `delete_active_layer`, `apply_pathfinder_top_two`, `draw_shape_bbox`, `stroke_pen_path`, `fill_pen_path`, and `render_text_on_active`; `translate_active_layer` shifts `layer.mask`; `crop_all_layers` crops `layer.mask` and re-bases `original_rgba` offsets; `clone_dab` & `history_brush_dab_ex` respect `self.selection`; `spot_heal` alpha-weights sampling; `reduce_red_eye` uses `i64` math; `select_magic_wand` compares alpha; `flood_fill_or_erase` preserves & intersects active selection.
  - `save_rpx` / `load_rpx` persist `offset_x`, `offset_y`, `mask_file`, `svg_path`, `active_index`, `fg_color`, `bg_color`, clean stale PNGs, validate manifest version & dimensions, block path traversal, and probe PNG dimensions before decode.
- **App Logic & Security (`rustyphotos-app`):**
  - `updater.rs`: rejects embedded credentials/ports (`@`/`:`) in GitHub URLs, scopes redirect tag parsing to `GITHUB_REPO`, rejects invalid asset filename chars, stages downloads in `%LOCALAPPDATA%\RustyPhotos\update\`, and enforces exact installer byte size.
  - `ai_packs.rs` & `ai_runtime.rs`: token-boundary matching for short banned tokens so legitimate names like `encoder` aren't falsely rejected; streaming SHA-256 with 2 GiB cap; atomic JSON save; rejects invalid IDs and re-verifies after copy.
  - `actions.rs`: blocks reserved Windows names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`) and trailing dots/spaces on rename while allowing case-only renames (`photo.jpg` → `Photo.jpg`).
  - `state.rs` & `memories.rs`: atomic `.json.tmp` + rename writes; `fast_exif_epoch` skips cloud placeholders and validates calendar leap days; `on_memories_build` guards cancel races.
  - `thumbs.rs` & `main.rs`: added `insert_if_gen` / `mark_failed_if_gen` / `remove`, LRU refresh on hit, OneDrive placeholder skip inside `thumbs`, `early_decode`, `create_add_photos`, `forensic_batch_hash`, and `memories_play_recap`; fixed `spawn_fast_decode_worker` fallback spinner; fixed `on_open_folder` scan/thumb cancellation; fixed `Rotate`/`Flip`/`Compare` in Edit mode; reset stale Edit UI properties on `request_load`; enforced `offline_lock` in `on_update_check`; cleared old caches on rename/delete; fixed startup `eff_dark`.
  - `v180_handlers.rs`: cleared `last_stroke_px` on tool switches & Magic Eraser; fixed Zoom tool `dragging` & label sync; cleared Ruler `drag_line` on pointer up; cleared stale pins/anchors on crop; eliminated no-op `"Move Layer"` undo on 0 px clicks; respected Quick Mask flag across all layer actions; guarded `on_forensic_overlay` against stale async writes.
- **UI & Shortcuts (`ui/*.slint`):**
  - Fixed Tokyo Night `text-muted` contrast (`#7aa2f7` → `#787c99`).
  - `AdjSlider` commits keyboard edits on blur (respecting `Esc` cancel) and removes duplicate `moved =>` emissions.
  - `ColorPickerDialog` submits typed hex value before confirming on `OK`.
  - `RecapPlayerOverlay` tints `close`/`prev`/`next` icons white for Light Mode legibility.
  - Hoisted `EditorToolBar` right-click flyout menu to `MainWindow` root with backdrop blocker; hid flyout triangles on single-variant tools; added `-`/`+` tolerance buttons to Paint Bucket; cleared `hover-tip` on column toggle.
  - Dynamic `popup-anchor-y` for Gallery Sort/Group/Filter menus + scrollable clamped Filter menu.
  - Responsive Settings modal size (`min(860px, width - 24px) × min(656px, height - 24px)`), accurate `Toolbar Density` labels (`32px`/`36px`/`40px`), auto-focus/select-all on rename input, `rotate-view` cursor icon, two-way `gallery-search` binding, eliding status bar text, and `Space` temporary Hand restore on release.
  - Gated `Ctrl+Z`, `Ctrl+Y`, and `Ctrl+D` to Edit mode; allowed `G` toggle from Gallery; cleared tooltips across mode/dialog switches and flipped side-right tooltips at the right edge.

## [1.9.1] - 2026-12-30

### Fixed
- **Per-layer History Brush snapshot (`Layer::original_rgba`):** Previously `original_rgba` was one global `LayerStack` buffer, so brushing with History Brush on any blank `New Layer`, `Pasted Layer`, or moved non-Background layer revealed the full unmoved `Background` photo. Each layer now stores its own untouched pixels (blank layers stay blank, pasted cutouts restore only the cutout at its moved position, cropped layers crop their own snapshot in sync).
- **Smooth History Brush dragging & hardness support:** Added `history_brush_segment` + `history_brush_dab_ex` so fast drags never leave gaps and respect the brush hardness setting.

## [1.9.0] - 2026-12-30

### Added
- **Keyboard-editable slider values (`AdjSlider`):** Click any adjustment, filter strength, or layer opacity readout to type exact numbers (`Enter` clamps and applies live, `Esc` cancels).
- **Photoshop-style red hardness cursor & HUD:** Brush tools show an inner red hardness ring on hover; `Alt + Right-Click` drag shows a translucent red radial hardness circle and `Size · Hard` readout.
- **Exit Fullscreen buttons:** Added reverse inward-corner `exit-fullscreen` button beside `Reset` in Edit fullscreen and as a floating top-right button in Viewer/Gallery fullscreen.
- **Custom Filmstrip toggle icon:** Hollow cutout icon matching a wide main frame over 4 thumbnail frames.

### Changed
- **Default Gallery sort:** Always defaults to **Date created · Descending (latest on top)**.
- **Zero-copy thumbnail & image caching:** Added UI-thread `slint::Image` LRU caching, 45 ms coalesced thumbnail arrival flushes, single SHA-256 disk-key lookup, and generation cancellation (`bump_generation`) to eliminate ~1s stalls when opening Gallery or cycling Viewer photos (`48 ms` cold launch first pixel).

### Fixed
- **Global top-level tooltip overlay:** Routed every button and left-toolbar tooltip through a single `TooltipState` overlay at `z: 120` with window-edge clamping and auto-flip so tooltips never render behind rows like `Blend: Normal`.
- **History Brush layer-offset tracking:** `Layer` tracks cumulative `offset_x`/`offset_y` (undo/redo safe) so History Brush restores the exact original image pixel at its moved position and leaves vacated areas untouched.
- **Portable Inno Setup script:** `packaging/rustyphotos.iss` now defaults to `..\dist\rustyphotos.exe` instead of a hardcoded `D:\` build path.

## [1.8.0] - 2026-12-30

### Added
- Pro Editor with 19+ interactive Photoshop/Illustrator-inspired tools, right-click flyouts, full shortcuts, Layers/History split dock, live non-destructive Adjustments/Effects preview, Create Studio, Smart Memories, Recap Player, lazy local AI runtime, and Forensic inspector tools.

## [1.7.1] - 2026-12-29

### Fixed
- **Rebuilt button & segmented-control system from Google Stitch export (`docs/design/ControlSystemSpec.html`):**
  - **Zero segmented-tab overflow at ANY density or text scale:** Introduced `Theme.tab-h` (`28/30/34px`) + `Theme.track-h = tab-h + 8px` (`4px` equal padding) and font-scaled container widths on `Viewer | Gallery | Edit`, `General | Advanced`, `Adjust | Filters | Crop`, and `Presets | Colors & Glass | Layout & Type`. Active pills never pop out of their track even at `Large` + `120%` text + `16px Soft` corners!
  - **Soft Fluent 2 translucent hairline borders:** Replaced harsh dark light-mode borders with Stitch's `rgba(0,0,0,0.085)` light / `rgba(255,255,255,0.10)` dark borders and soft `accent-soft-border` active rings.
  - **Uniform `Live Preview` button heights & concentric radii:** `Sample`, `Action`, and `Primary` now share the exact same `Theme.btn-h` height and `Theme.r-md` radius.
  - **Grouped toolbar pill docks scale with density:** Fixed `height: Theme.btn-h + 8px` on both top-bar pill docks so icons never touch top/bottom borders in `Large` mode.
  - **More breathing room in Settings (`600px → 656px`).**

## [1.7.0] - 2026-12-29

### Added
- **Full `rustyfiles`-inspired Theme Studio (`Settings → Appearance`):** Re-architected into 3 clean scrollable tabs:
  - **`Presets`:** 12 curated built-in themes in a 4×3 mini-swatch grid (`Fluent Dark`, `Fluent Light`, `OLED Black`, `Catppuccin`, `Nordic Frost`, `Forest Canopy`, `Warm Paper`, `Sunset Studio`, `Dracula`, `Tokyo Night`, `Rose Pine`, `Gruvbox`), `Auto/Light/Dark/OLED` sync, and a local `%LOCALAPPDATA%\RustyPhotos\themes` folder opener (`theme.toml` ready).
  - **`Colors & Glass`:** Live **Follow Windows Accent Color** (`HKCU\Software\Microsoft\Windows\DWM\AccentColor` with WCAG 2.0 `readable_accent` clamping), 8 swatches, custom `#RRGGBB` hex input, accent placement toggles (`Active Tabs`, `Toolbar Icons`, `Command Bar Tint`), 4 backdrop modes (`Solid`, `Mica`, `Acrylic`, `Glass Wash`), plus **Surface Opacity**, **Glass Tint Strength**, and **Border Contrast** sliders.
  - **`Layout & Type`:** **Corner Radius** (`0px` / `4px` / `8px` / `12px` / `16px`), **Toolbar Density** (`Compact 36px` / `Standard 40px` / `Large 44px`), **Text Size** (`85–120%`), **Gallery Cards**, **Show Filmstrip**, **Smooth UI Animations**, and a live unified **Preview** strip.

### Fixed
- **Unified concentric border-radius tokens everywhere:** Eliminated every hardcoded `8px`/`10px`/`12px`/`14px`/`16px` control/container radius across `app.slint` and `controls.slint` onto one scale (`Theme.r-xs/sm/md/lg/xl`), so `Edit`, `Adjust | Filters | Crop`, `Compare`, `Save Copy`, inputs, cards, dropdowns, and modals round together identically.
- **Classic 270° circular `Rotate Left` / `Rotate Right` arrows:** Replaced the bag/padlock-looking tile icons with unmistakable bold CCW/CW circular arrows.
- **Fixed `Custom Filter` modal height (`368px → 452px`):** `Reset` and `Apply Filter` buttons now sit cleanly inside the modal with generous bottom padding.
- **Fixed `Edit Photo` dock spacing:** Pinned slider `ScrollView` with `padding-bottom: 18px` so `Vignette` never crowds `Compare` / `Save Copy`, and matched `Compare` height & radius to `Save Copy`.

## [1.6.1] - 2026-12-29

### Added
- **Redesigned bold Windows 11-style icon set & grouped pill docks:** All top-bar action icons enlarged to `20–22px` (`40–44px` buttons, `62px` command bar) inside two clean rounded pill docks (`Favorite | Rotate/Flip` and `Rename/Slideshow/Copy/Explorer | Delete`). Distinct silhouettes: photo-tile rotate arrows, two-tone mirrored flip wedges, `[|]` F2 rename textbox, widescreen slideshow frame, offset document copy sheets, folder+launch explorer icon, and wide-lid trash bin.
- **Gallery `Filter ▾` floating dropdown + `Custom Filter…` modal:** Matches `Sort ▾` and `Group ▾` with checkmarks, dividers, file types (`JPEG`/`PNG`/`WebP`/`GIF`/`BMP/TIFF`), size buckets (`<1 MB`/`1–5 MB`/`>5 MB`), `Favorites only`, `Clear all filters`, and a `Custom Filter…` dialog (name contains, comma-separated extensions, min/max KB, favorites toggle).

### Fixed
- **Permanent Inspector right-edge fix (General + Advanced):** Hard-pinned inner content column and histogram to `376px` inside the `440px` drawer (`48px` right margin before scrollbar) and added zero-width soft break hints after `\`/`/`/`_` on `file-path-display` so long paths like `Gemini_Generated_Image_924d438231e85249.jpeg` wrap cleanly without clipping or corrupting `Copy Path`.
- **Clean bounded inline updater notes:** Stripped raw Markdown (`##`, `**`, backticks) in `updater.rs` and placed release highlights inside a scrollable `162px` box inside `Settings → About & Updates`.

## [1.6.0] - 2026-12-29

### Added
- **8 curated Theme Preset templates** (inspired by `gelenmedya/rustyfiles` & prototyped in Google Stitch): **`Fluent Dark`**, **`Fluent Light`**, **`Midnight OLED`**, **`Catppuccin`**, **`Nordic Frost`**, **`Forest Canopy`**, **`Warm Paper`**, and **`Sunset Studio`** in a visual 4×2 mini-swatch grid inside `Settings → Appearance → Theme Presets`.
- **Full `Customize` tab inside `Settings → Appearance`:** 8 WCAG-readable Accent swatches (`Rust`, `Blue`, `Emerald`, `Violet`, `Rose`, `Amber`, `Teal`, `Graphite`), **Glass Effect** (`Solid`, `Tinted (Mica)`, `Frosted (Acrylic)`), **Surface Glass Opacity slider** (`68–100%`), **Corner Style** (`4px` / `8px` / `12px` / `16px`), **Toolbar Size** (`Standard 38px` / `Large 42px`), and **Text Size** (`90%–120%`).
- **Native Windows 11 DWM titlebar sync (`win32_dwm.rs`):** zero-dep `dwmapi.dll` integration sets `DWMWA_USE_IMMUTABLE_DARK_MODE`, exact `DWMWA_CAPTION_COLOR`, `DWMWA_TEXT_COLOR`, rounded corner preference, and Mica/Acrylic `DWMWA_SYSTEMBACKDROP_TYPE` dynamically so **the titlebar is Light in Light mode and matches every theme preset**.
- **Real Windows 11 `Sort ▾` & `Group ▾` dropdown menus** in Gallery with active checkmarks and divider before `Ascending`/`Descending` (replaces cycling buttons).
- **Hover tooltips & larger toolbar icons** (`18–20px` crisp vector icons inside `38–42px` buttons with shortcut hints like `Rename (F2)`, `Rotate Right (R)`, `Favorite (F)`).

### Changed
- **Inline updater inside `Settings → About & Updates`:** removed the separate floating update popup completely — checking, release notes, download progress bar, SHA-256 verification, and `Install & Restart` all run seamlessly inside Settings' own screen.

### Fixed
- **Zero Inspector right-edge clipping:** dynamically bound `info-sv.visible-width - 20px` on both the Inspector content column and histogram so `Location`, `Copy`, `SHA-256`, `BLAKE3`, and hex dumps never clip under the scrollbar at any DPI or theme.
- Replaced remaining `Theme.dark ?` checks with `Theme.effective-dark ?` so Light presets switch every inner bar and tab surface cleanly.

## [1.5.1] - 2026-12-29

### Fixed
- **Self-updater HTTP 403 fix:** When anonymous `api.github.com` hits GitHub's 60 req/hr rate limit (HTTP 403), `check_for_updates()` now automatically falls back to the un-rate-limited `https://github.com/humayunk45423/rustyphotos/releases/latest` redirect while preserving strict HTTPS domain checks and mandatory `SHA256SUMS.txt` verification.
- Progress bar now falls back to the HTTP `Content-Length` header when downloading via the redirect path.

## [1.5.0] - 2026-12-29

### Added
- **Two-column Windows 11 `Settings` modal** (designed in Stitch): left navigation rail (`Appearance`, `Viewer`, `Performance`, `Privacy`, `About & Updates`) with active Rust Orange indicator, spacious right pane, **live mini-preview card** reflecting the active Theme & Accent preset in real time, and animated native **`ToggleSwitch`** controls for Filmstrip, Loop Folder, and Confirm Delete.
- **Visual Forensic Inspector upgrades (`Inspector → Advanced`):**
  - Unified integrity card with **Magic Signature & MIME**, green/red **Trailing Bytes status pill** (`Clean · 0 bytes` vs `N bytes appended`), and a **visual Shannon Entropy bar gauge** (color-coded green / amber / Rust Orange).
  - Bumped `SHA-256`, `BLAKE3`, Container Structure, Embedded Text, and Raw EXIF blocks to crisp **`12px` `Consolas`**.
- **Explorer Gallery group count pill badges:** crisp rounded item-count badges beside each group header.

### Changed
- Adopted refined **Stitch Fluent 2 tonal neutrals** (`#121214` canvas, `#18181b` surface, `#222226` card, `#323238` hairline border, `#f66018` Rust Orange accent, plus semantic green/amber/danger tokens) across Dark and Light modes.
- Added crisp vector icons (`palette`, `bolt`, `shield`) for the Settings navigation rail.

## [1.4.0] - 2026-12-29

### Added
- **Dedicated `Settings` modal:** Theme (`Auto (Windows)` / `Light` / `Dark`), 5 Accent presets (**Rust Orange** default, Windows Blue, Emerald, Violet, Graphite), Gallery Card Size (`Compact` / `Medium` / `Large`), Show Filmstrip toggle, Mouse Wheel mode (`Zoom` / `Next & Prev`), Slideshow interval (`2s` / `3s` / `5s` / `10s`), Loop Folder toggle, RAM Cache limit (`200` / `500` / `1000`), `Clear Thumbnail Cache` button, Confirm Delete toggle, `Open Data Folder`, and About / `Check Updates`.
- **Explorer-grade Gallery mode:** Windows Explorer **Sort By** (`Name`, `Modified`, `Created`, `Size`, `Type`) + **Asc/Desc** toggle, **Group By** (`None`, `Date (Month)`, `File Type`, `Size Bucket`, `Favorites`) with crisp section headers, expandable **Advanced Filter bar** (format chips + size buckets + `Clear`), and **safe file Rename** (modal + `F2` shortcut + hover pencil button, validates Windows chars, preserves extension, moves `.rphoto.json` sidecar).
- **Two-tier thumbnail cache:** RAM LRU + disk cache (`%LOCALAPPDATA%\RustyPhotos\thumbcache\*.rawt`, `sha2`-keyed) with embedded EXIF JPEG thumbnail fast-path and `180 ms` yield after active image load so the open photo gets 100% CPU & I/O.
- **Forensic Inspector upgrades:** inline **Copy** buttons on `SHA-256` and `BLAKE3` cards, widened drawer (`432px`), `11px–11.5px` crisp `Consolas` monospace blocks, and clean right-edge spacing.

### Changed
- **Instant-launch renderer (~13× faster cold open):** defaulted Slint `BackendSelector` to `winit` + `software` (eliminating the ~1.4 s DX12/`wgpu` dual-GPU wake-up lag while respecting explicit `SLINT_BACKEND` overrides). Measured cold visible window: **83 ms** (Welcome), **97 ms** (12 MP JPEG), **102 ms** (24 MP JPEG).
- **Parallel zero-clone display downscaler (`fast_downscale_rgba`):** caps initial display upload at `2560px` on the worker thread so the UI thread never clones 48–96 MB RGBA buffers; full-res loads lazily past `1.5×` zoom, clipboard copy, and `Save Copy`.
- **Modern Windows 11 Fluent 2 polish:** consistent `8px` / `12px` / `16px` rounded corners, dynamic accent presets, quiet inline status bar notifications (removed the floating black toast overlay completely), and exact original `RustyPhotos` logo in the window titlebar icon, top bar, Welcome screen, loading pill, filmstrip/gallery placeholders, Settings, and Updates.

### Fixed
- Fixed maximized window shrinking to half-width (`1936×1048` → `976×1048`) when clicking `Gallery` (removed finite `max-width` propagation from Gallery search box and added explicit `max-width`/`max-height` bounds on `MainWindow`).
- Fixed `Inspector` `General | Advanced` segmented tab squeeze/overlap with fixed `204px` width and equal-stretch tabs.
- Fixed forensic monospace text clipping/tiny `9px` hex font.
- Stripped leading UTF-8 BOM when reading `state.json` so hand-edited configs never fall back silently.

## [1.3.1] - 2026-12-29

### Fixed
- Restored the **exact byte-for-byte original** `rustyphotos.svg` logo (SHA-256 `f2d375f1...`, zero geometry changes, full original bevels/gradients/sun notch preserved) and regenerated crisp transparent `assets/logo-256.png`, `assets/logo-64.png`, and multi-res `assets/rustyphotos.ico`.

## [1.3.0] - 2026-12-29

### Added
- **Decode-first instant launch:** spawns image decode *before* `MainWindow::new()`, moves folder scanning to an async background thread (no more 3,400-file NTFS stall), adds direct `zune-jpeg` SIMD JPEG decoding + instant embedded EXIF thumbnail first-frame display, and defers edit preview resizing until edits start. Cold HWND measured `62.7–110.7 ms`.
- **Forensic Inspector (`Inspector → General | Advanced`):**
  - **General:** live RGB histogram, file specs, EXIF, GPS, **editable non-destructive sidecar metadata** (`.rphoto.json`: caption, tags, rating `1–5`, notes), and **Save Metadata-Stripped Copy**.
  - **Advanced (DFIR/CTF):** `SHA-256`, `BLAKE3`, magic-byte signature + extension-mismatch alert, Shannon entropy, trailing/stego appended bytes detector, `xxd`-style 64-byte header hex dump, PNG chunk / JPEG segment map, embedded text/comments/XMP/C2PA/ICC/ZIP markers, all raw EXIF tags, and **Copy Full Forensic Report**.
- **Windows `Auto` theme** (default): reads `HKCU\...\Personalize\AppsUseLightTheme` and cycles `Auto → Light → Dark`.
- **Pure-vector RustyPhotos logo & Windows `.ico`:** rebuilt the 605 KB traced SVG into a crisp 4.4 KB pure geometric vector (`assets/rustyphotos.svg`, notch-free circle sun, exact `k = 0.235` slant), generated multi-res `assets/rustyphotos.ico`, and embedded it into `rustyphotos.exe` (via `windres`), Inno Setup, and the in-app UI.

### Fixed
- Fixed empty Gallery toolbar overlap (`Favorites`, `Sort: Name`, `Open Folder`) with explicit widths and flexible spacer.
- Fixed Welcome card shortcut line truncation and Forensic Inspector hex/hash card width.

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

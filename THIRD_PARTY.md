# Third-Party Notices

Every external dependency, AI model weight, font, icon pack, and bundled audio file must be recorded here with its exact license and source.

## Project License
RustyPhotos is licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**.

## Fonts, Icons & Design References
| Asset | Source | License | Status |
|---|---|---|---|
| Segoe UI Variable | Windows system font (not bundled) | OS-provided | Reference only |
| Consolas | Windows system monospace font (not bundled) | OS-provided | Reference only |
| Fluent UI System Icons | https://github.com/microsoft/fluentui-system-icons | MIT | Bundled vector paths (approved by user 2026-12-29; see `assets/licenses/FLUENT_ICONS_MIT.txt`) |
| Theme Studio architecture inspiration | https://github.com/gelenmedya/rustyfiles | MIT | Inspiration only — original Rust/Slint implementation |

## Linked Rust Crates (directly used in workspace crates, verified by `cargo deny check`)
See `Cargo.toml` and `Cargo.lock` for exact pinned versions.

- `slint` (`1.19.1`) — GPL-3.0-only (compatible with GPL-3.0-or-later combined work)
- `slint-build` (`1.19.1`) — GPL-3.0-only (build-time UI compiler)
- `image` (`0.25.10`, `png,gif,bmp,tiff,webp,ico,jpeg,dds`) — MIT OR Apache-2.0
- `zune-jpeg` (`0.5.19`) / `zune-core` (`0.5.6`) — MIT OR Apache-2.0 OR Zlib
- `kamadak-exif` (`0.6.2`) — BSD-2-Clause
- `rayon` (`1.12.0`) — MIT OR Apache-2.0
- `blake3` (`1.8.9`) — CC0-1.0 OR Apache-2.0
- `sha2` (`0.11.3`) — MIT OR Apache-2.0
- `serde` (`1.0.230`) / `serde_json` (`1.0.157`) — MIT OR Apache-2.0
- `thiserror` (`2.0.27`) / `anyhow` (`1.0.105`) — MIT OR Apache-2.0
- `arboard` (`3.7.0`) — MIT OR Apache-2.0
- `dirs` (`7.0.0`) — MIT OR Apache-2.0
- `open` (`5.4.5`) — MIT
- `rfd` (`0.18.0`) — MIT
- `trash` (`5.4.2`) — MIT
- `ureq` (`3.6.1`, `native-tls`, `gzip`, `json`) — MIT OR Apache-2.0 (scoped strictly to `rustyphotos-app::updater`, click-only)
- `parley` (`0.12.0`, `std`, includes `fontique` & `harfrust`) — MIT OR Apache-2.0 (text shaping, Bangla/complex scripts, system font enumeration)
- `skrifa` (`0.50.0`) — MIT OR Apache-2.0 (glyph outline extraction)
- `tiny-skia` (`0.12.0`) — BSD-3-Clause (anti-aliased vector text, stroke outline, and warp rasterization)

## Planned / Optional Future Dependencies (not yet linked in `v1.8.0` binary)
- `rawler` (RAW decoding, pending LGPL-2.1 `only` vs `or-later` verification)
- `ort` (ONNX Runtime for optional user-installed offline model packs)
- `rusqlite` (`0.44.0`, MIT), `jxl-oxide` (`0.12.6`), `resvg` (`0.51.0`), `wgpu` (`30.0.2`), `winit` (`0.30.13`), `windows` (`0.101.0`) — declared in workspace `[workspace.dependencies]` (not directly linked by app crate unless enabled in a future phase)

## AI Models
Tracked in [models/registry.toml](models/registry.toml). No model weights are bundled in the repository or installer. Optional model packs are imported strictly from local files with SHA-256 and license verification.

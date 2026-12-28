# Third-Party Notices

Every external dependency, AI model weight, font, icon pack, and bundled audio file must be recorded here with its exact license and source.

## Project License
RustyPhotos is licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**.

## Fonts & Icons (planned — not yet bundled)
| Asset | Source | License | Status |
|---|---|---|---|
| Segoe UI Variable | Windows system font (not bundled) | OS-provided | Reference only |
| Fluent System Icons | https://github.com/microsoft/fluentui-system-icons | MIT | Planned (verify attribution) |

## Core Rust Crates (tracked by `cargo deny check`)
See `Cargo.toml` and `Cargo.lock` for exact versions. Key planned dependencies audited in [docs/research/stack-crates.md](docs/research/stack-crates.md):
- `slint` (`1.19.1`) — GPL-3.0-only option (compatible with GPL-3.0-or-later combined work)
- `wgpu` (`30.0.2`) — MIT OR Apache-2.0
- `winit` (`0.30.13`) — Apache-2.0
- `windows` (`0.101.0`) — MIT OR Apache-2.0
- `rusqlite` (`0.44.0`) — MIT
- `zune-jpeg` (`0.5.19`) — MIT OR Apache-2.0 OR Zlib
- `jxl-oxide` (`0.12.6`) — MIT OR Apache-2.0
- `rawler` (`0.8.0`) — LGPL-2.1 (pending exact `only` vs `or-later` verification before adoption)
- `resvg` (`0.51.0`) — Apache-2.0 OR MIT
- `ort` (`2.0.0-rc.15`) — MIT OR Apache-2.0
- `thiserror` (`2.0.27`), `anyhow` (`1.0.105`), `serde` (`1.0.230`), `serde_json` (`1.0.157`), `rayon` (`1.12.0`), `blake3` (`1.8.9`), `tracing` (`0.1.45`), `arboard` (`3.7.0`), `dirs` (`7.0.0`), `open` (`5.4.5`), `trash` (`5.4.2`), `ureq` (`3.6.1`, native-tls), `sha2` (`0.11.3`) — MIT / Apache-2.0 / CC0-1.0

## AI Models
Tracked in [models/registry.toml](models/registry.toml). No model weights are bundled in the base repository or installer.

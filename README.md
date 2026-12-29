# RustyPhotos

> **Status:** `v1.5.0` — Stitch-refined Windows 11 Fluent 2 UI with two-column Settings modal + live theme preview, visual Forensic entropy gauge & integrity pills, 83–102 ms instant open, Explorer-grade Gallery, non-destructive editor, and SHA-256-verified GitHub self-updater.

Fast, offline-first, open-source photo viewer, library, non-destructive editor, vector studio, and memories/video app for Windows — written in Rust.

## Principles
- **Offline by default:** No telemetry, no account, no network requests without explicit user action.
- **Originals are sacred:** Never modified in place; edits live in versioned non-destructive graphs/sidecars.
- **Speed is a contract:** Performance budgets in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) are tested in CI.
- **UI never blocks:** Decode, IO, database, and AI inference run off the UI thread.
- **License:** GNU General Public License v3.0 or later (`GPL-3.0-or-later`). See [LICENSE](LICENSE) and [THIRD_PARTY.md](THIRD_PARTY.md).

## Documentation
- [Constitution (AGENTS.md)](AGENTS.md)
- [Features](docs/FEATURES.md) | [Editor](docs/EDITOR.md) | [Architecture](docs/ARCHITECTURE.md) | [UI](docs/UI.md) | [AI](docs/AI.md) | [Roadmap](docs/ROADMAP.md)
- [Project Status](docs/STATUS.md)

## Development (Windows)
- Rust stable toolchain (`1.98.1-x86_64-pc-windows-msvc` recommended; see `rust-toolchain.toml` once frozen)
- Visual Studio Build Tools (C++ workload + Windows SDK)
- Recommended: set `CARGO_TARGET_DIR` to a drive with >= 40 GB free space
- Checks: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check`

## License
Copyright (C) 2026 Humayoun Kobir. Licensed under the [GNU GPL v3.0 or later](LICENSE).

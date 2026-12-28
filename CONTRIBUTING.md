# Contributing to RustyPhotos

Thank you for helping build a fast, offline-first, open-source photo app for Windows.

## Principles
- Offline by default: no telemetry, accounts, or unprompted network calls.
- Originals are never modified in place.
- UI thread never blocks (decode, IO, DB, and AI stay on worker threads).
- Performance budgets in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) are CI-enforced tests.
- All code, dependencies, models, fonts, icons, and audio must be license-compatible with **GPL-3.0-or-later** and recorded in `THIRD_PARTY.md` / `models/registry.toml`.

## Workflow
1. Check [docs/ROADMAP.md](docs/ROADMAP.md) and [docs/STATUS.md](docs/STATUS.md) for active phase tasks.
2. Open an issue or PR before cross-crate changes affecting `rustyphotos-contracts`.
3. Follow [.agents/rules/rust.md](.agents/rules/rust.md) and [.agents/rules/safety.md](.agents/rules/safety.md).
4. Before submitting a PR, ensure all pass:
   - `cargo fmt --check`
   - `cargo clippy --all-targets -- -D warnings`
   - `cargo test --workspace`
   - `cargo deny check`
5. Include evidence (command output, benchmark numbers, or screenshots for UI changes).

## License
By contributing, you agree that your contributions will be licensed under **GPL-3.0-or-later**.

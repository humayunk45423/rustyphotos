---
name: rust-workspace-ci
description: Use when configuring Cargo workspace, crate boundaries, clippy lints, cargo-deny, rust-toolchain, or GitHub Actions CI for RustyPhotos.
---
# Procedure
1. Keep the dependency graph strictly acyclic; cross-crate types live in `rustyphotos-contracts` (changes require architect approval).
2. Centralize versions and lints under `[workspace.dependencies]` and `[workspace.lints]` in root `Cargo.toml`.
3. Deny `unsafe_code` by default; allow only in `rustyphotos-platform`, `rustyphotos-codec`, and SIMD submodules with `// SAFETY:` comments and unit tests.
4. Library crates use `thiserror`; binary crates (`rustyphotos-app`, `rustyphotos-cli`) use `anyhow`. Avoid `unwrap`/`expect` outside tests and startup invariants.
5. Configure `deny.toml` to allow only approved licenses (`MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `MPL-2.0`, `LGPL-2.1+`, `LGPL-3.0+`, `GPL-3.0-or-later`, `CC0-1.0`, `Unicode-3.0`) and deny banned crates, duplicates where critical, and advisories.
6. CI checks on Windows (x64, and ARM64 cross/build where feasible): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check`.
7. Never commit machine-local paths (e.g., `D:\target`); respect `CARGO_TARGET_DIR`.

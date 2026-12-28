# Handoff: Phase 0 Setup & Gate Readiness

## Goal
Resolve repo/license blockers, promote agent kit to root, enrich workspace skills, complete Phase 0 research and contracts scaffold, and document exact remaining gate checks.

## Changed files
- Root: `LICENSE` (GPL-3.0-or-later), `README.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `THIRD_PARTY.md`, `.gitignore`, `rust-toolchain.toml`, `Cargo.toml`, `deny.toml`
- Promoted from `rustyphotos_agent_kit/` to root: `AGENTS.md`, `docs/`, `.agents/` (duplicate dir removed)
- Added skills: `.agents/skills/{rust-workspace-ci,sqlite-library,slint-wgpu-spike}/SKILL.md`
- CI & templates: `.github/workflows/ci.yml`, `.github/ISSUE_TEMPLATE/{bug_report,feature_request}.md`
- Research & ADRs: `docs/research/{stack-crates,ai-models-licenses}.md`, `docs/adr/{0001-license-and-stack,0002-contracts-and-crate-graph}.md`, `docs/STATUS.md`
- Registry & bench: `models/registry.toml`, `benches/measure_photos_baseline.ps1`
- Contracts crate: `crates/rustyphotos-contracts/{Cargo.toml,src/*.rs}`

## Evidence
- `rustup default 1.98.1-x86_64-pc-windows-msvc` -> succeeded (`rustc 1.98.1`, `cargo 1.98.1`, `clippy 0.1.98`, `rustfmt 1.9.0-stable`).
- `cargo fmt --all -- --check` -> `FMT EXIT: 0`.
- `cargo generate-lockfile` -> locked 13 packages cleanly.
- `cargo deny check advisories bans licenses sources` (`cargo-deny 0.22.3`) -> `advisories ok, bans ok, licenses ok, sources ok`, `DENY EXIT: 0` (only `license-not-encountered` warnings for planned future-phase licenses).
- `crates.io` API + Context7 verified versions/licenses (recorded in `docs/research/stack-crates.md`), including catching the `wgpu` `31.0.1` vs Slint `1.19.1` `unstable-wgpu-30` (`30.0.2`) version skew.
- `D:\rustyphotos-target` created (avoids filling `F:` which has 12.5 GB free).

## Open risks
- Local MSVC Build Tools / Windows SDK missing (`link.exe` not found) -> blocks local `cargo test`/`clippy` and live Slint+wgpu spike.
- `rawler 0.8.0` `LICENSE` header shows LGPL-2.1; exact `only` vs `or-later` wording in crate source headers must be verified before adding to `Cargo.toml`.
- `ort 2.0.0-rc.15` is a release candidate; pin exact version and track Windows ML / DirectML status.
- `cargo deny` prebuilt install and remote CI push pending.

## Next agent
- **orchestrator / platform-windows:** After user installs VS 2022 Build Tools (or pushes to run GitHub Actions CI), execute `cargo clippy`, `cargo test`, `cargo deny check`, run the Slint + `wgpu 30.0.2` spike, and run `benches/measure_photos_baseline.ps1` to pass the Phase 0 gate.

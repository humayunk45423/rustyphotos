# ADR-0002: Acyclic Workspace Layout and `rustyphotos-contracts`

- **Status:** Accepted
- **Date:** 2026-12-29
- **Owners:** architect

## Context
RustyPhotos spans 18 planned crates (UI, codec, color, meta, cache, render, graph, tools, vector, ai, library, memories, video, platform, plugins, cli, app, contracts). Without strict boundaries, parallel agents create cyclic dependencies and incompatible schemas.

## Decision
1. **Contracts crate:** `rustyphotos-contracts` sits at the root of the dependency DAG with minimal dependencies (`serde`, `serde_json`, `thiserror`), `unsafe_code = "forbid"`, and zero platform or UI imports.
2. **Enforced lints:** Root `Cargo.toml` sets Rust Edition `2024`, pinned toolchain `1.98.1`, `unsafe_code = "forbid"` by default, `clippy::pedantic`, and denies `unwrap_used`, `expect_used`, and `panic`.
3. **Safety primitives in contracts:**
   - `Dimensions::try_new` enforces non-zero bounds and a pixel cap (`DEFAULT_MAX_DECODE_PIXELS = 250_000_000`) plus overflow-checked byte sizing.
   - `EditGraph` is versioned (`SCHEMA_VERSION = 1`), deterministic, validates node opacity bounds, and extracts portable `Recipe`s cleanly.
   - `CancelToken` is required on every long-running worker job.
   - `PERFORMANCE_BUDGETS` encodes all 9 metrics from `docs/ARCHITECTURE.md`.
4. **License & advisory gate:** `deny.toml` enforces approved licenses, denies yanked/wildcard/unknown-registry deps, and runs in GitHub Actions CI.

## Consequences
- Cross-crate changes require updating `rustyphotos-contracts` first.
- Domain crates are added only when their roadmap phase begins (avoiding dead placeholder crates).

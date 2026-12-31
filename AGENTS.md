# RustyPhotos — Project Constitution

## Mission
Fastest, most capable open-source photo app on Windows: viewer, library, non-destructive pro editor, vector tools, offline AI, memories and video.

## Read order
docs/FEATURES.md, docs/EDITOR.md, docs/ARCHITECTURE.md, docs/UI.md, docs/AI.md, docs/ROADMAP.md. Read only the sections your task needs.

## Non-negotiables
1. Offline by default. No telemetry, no account, no network call without an explicit user action.
2. Originals are never modified. Edits live in a sidecar/database; export writes new files. "Save over" requires confirmation and keeps a backup.
3. Performance budgets (docs/ARCHITECTURE.md) are tests. A regression fails CI.
4. UI thread never blocks: no decode, IO, database or inference on it.
5. License GPL-3.0-or-later. Every dependency, model, font, icon and music file is recorded in THIRD_PARTY.md and models/registry.toml. Non-commercial or unclear licenses are rejected.
6. No Microsoft, Google or Adobe code, brand logos, or trademarks. **Exception approved by user (2026-12-29, see DECISIONS.md ADR-1801):** MIT-licensed Fluent UI System Icons (`microsoft/fluentui-system-icons`) are permitted with full license attribution in `THIRD_PARTY.md` and `assets/licenses/FLUENT_ICONS_MIT.txt`.
7. Never claim done without evidence: command output, benchmark numbers, screenshots.
8. Unknown or fast-changing facts (crate versions, APIs, model licenses) are looked up, then cited in docs/research/.
9. Stable Rust, `cargo fmt`, `clippy -D warnings`, `cargo deny`, tests green before merge.
10. Every release must include clear, professional release highlights in `CHANGELOG.md` and `docs/releases/vX.Y.Z.md` so both the GitHub Release page and the in-app Software Update notes box show exactly what changed.

## Ownership
One agent owns each crate. Cross-crate changes start as an interface change in `rustyphotos-contracts`, approved by the architect.

## Handoff format
Goal / Changed files / Evidence / Open risks / Next agent. Save to docs/handoffs/.

## Stop and ask the human
License conflicts, deleting user data, paid services, network features, signing keys, publishing.

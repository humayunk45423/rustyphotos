# RustyPhotos Privacy Contract

Effective version: **1.8.0** · License: **GPL-3.0-or-later**

RustyPhotos is built to run **100% offline by default**. You can inspect the source code, check `deny.toml`, and verify with a packet monitor that zero automatic traffic leaves your PC.

## Hard Guarantees

1. **Zero telemetry or tracking.** No analytics, usage metrics, crash uploads, accounts, logins, ads, cloud AI, or cloud sync.
2. **Your data never leaves this PC.** Photos, metadata, GPS coordinates, sidecars (`.rphoto.json`), editor projects (`.rpx`), face records, search terms, forensic reports, and case logs stay strictly on local disk.
3. **Zero automatic network calls.** Startup, viewing, browsing, editing, searching, Create, and Forensic mode make **zero** network requests.
4. **Manual-only updates with URL preview.** The *only* network capability in RustyPhotos is the optional GitHub Releases updater (`ureq` inside `crates/rustyphotos-app/src/updater.rs`):
   - It runs **only** after you click **Check Updates** *and* confirm the exact HTTPS URL preview dialog.
   - Allowed hosts are strictly allowlisted: `github.com`, `api.github.com`, `release-assets.githubusercontent.com`, and `objects.githubusercontent.com`.
   - Every installer download is verified against `SHA256SUMS.txt` before execution; mismatches are deleted immediately.
   - **Settings → Privacy → Offline lock** disables even manual update checks and blocks external release-notes browser launches.
5. **Local-only AI model packs.** Optional AI models are imported from local files you choose, verified by SHA-256 and permissive license allowlist (no non-commercial weights such as BRIA RMBG-1.4 or InsightFace pretrained models). There are **zero** in-app model downloads. Any bundled ONNX Runtime telemetry is disabled and Windows ML automatic EP download is never used.
6. **No remote assets.** No WebView, no online fonts, no map tiles (GPS displays strictly as decimal coordinates), no remote templates.
7. **OneDrive / cloud-placeholder protection.** Files flagged by Windows as `OFFLINE`, `RECALL_ON_OPEN`, or `RECALL_ON_DATA_ACCESS` are detected via safe `file_attributes()` **before** reading so RustyPhotos never silently triggers a cloud download.
8. **Originals are never modified.** Edits live in `.rphoto.json` sidecars or `.rpx` project bundles; exports and metadata cleaning always write to a new copy. Forensic mode opens files read-only and verifies `SHA-256` and `BLAKE3` hashes.

## Local Storage Locations

All persistent app data resides under `%LOCALAPPDATA%\RustyPhotos\`:

- `state.json` — preferences, theme, privacy flags, favorites
- `thumbcache\` — disposable thumbnail cache (`.rawt`)
- `themes\` — user custom `theme.toml` themes
- `autosave\` — crash-recovery drafts (never touches originals)
- `models\` — user-imported offline AI model registry
- `people\` — optional face-group database (off by default; wipeable via **Delete all face data**)
- `forensic\case_log.jsonl` — append-only SHA-256 hash-chained case log

## How to Verify Yourself

1. Run `cargo deny check` — confirms approved licenses and banned third-party networking crates.
2. Run `rustyphotos.exe` with Windows Firewall / Wireshark / Resource Monitor open — expect **0 bytes** sent or received during startup, browsing, editing, Create, and Forensic workflows.
3. Enable **Settings → Privacy → Offline lock** — even clicking *Check Updates* or *Release Notes* is refused locally.

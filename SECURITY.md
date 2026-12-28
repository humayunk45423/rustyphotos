# Security Policy

## Reporting a Vulnerability
If you discover a security vulnerability (especially in image/video parsers, metadata handling, plugin sandboxing, DPAPI/Locked Folder encryption, or the optional local MCP/CLI server), please **do not** open a public issue.

Use **GitHub Security Advisories** on this repository to report privately. Include:
- Affected component/crate and version
- Minimal reproduction steps (avoid sharing personal photos or secrets)
- Impact assessment

## Security Commitments
- Offline by default; zero background network calls.
- Untrusted file parsers are dimension-checked before allocation and fuzzed with `cargo-fuzz`.
- `unsafe` is restricted to platform, codec, and SIMD modules with documented `SAFETY:` invariants.
- Face data, locations, and local indexes stay on-device and encrypted with Windows DPAPI.
- AI-generated pixels are labelled in metadata.
- Delete moves files to the Recycle Bin; permanent deletion requires explicit confirmation.

# Rust rules
- Errors: `thiserror` in libraries, `anyhow` in binaries. No `unwrap`/`expect` outside tests and startup invariants.
- `unsafe` only in platform, codec and SIMD modules, each with a SAFETY comment and test.
- Parallelism: rayon for CPU, bounded channels between stages, cancellation token on every long job.
- Public APIs documented. No file over 600 lines without a reason.
- Parsers of untrusted files are fuzzed (cargo-fuzz) and size-limited.

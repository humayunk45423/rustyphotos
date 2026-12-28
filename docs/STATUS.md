# RustyPhotos Project Status

**Last updated:** 2026-12-29  
**Current Release:** `v1.3.1` (Exact original logo restored; `v1.0.0` / `v1.1.0` / `v1.2.0` / `v1.3.0` archived on Releases)

## Shipped in `v1.3.0`
- [x] Decode-first startup (`62.7–110.7 ms` cold HWND), async folder scan, `zune-jpeg` SIMD path, embedded EXIF thumbnail first-frame
- [x] **Forensic Inspector (`General | Advanced`)**: `SHA-256`, `BLAKE3`, magic mismatch alert, Shannon entropy, trailing bytes stego check, 64-byte hex dump, PNG/JPEG chunk map, all raw EXIF tags, Copy Full Forensic Report, editable `.rphoto.json` sidecar, Save Metadata-Stripped Copy
- [x] **Windows `Auto` theme** default (`Auto → Light → Dark`)
- [x] **Pure-vector logo** (`assets/rustyphotos.svg`, 4.4 KB vs 605 KB original) + multi-res `assets/rustyphotos.ico` embedded into `rustyphotos.exe` and Inno Setup
- [x] Fixed empty Gallery toolbar overlap, Welcome card width, and Forensic monospace wrapping
- [x] Tests: **17/17 passing** | `clippy -D warnings`: **0 warnings** | `cargo deny`: **all ok**

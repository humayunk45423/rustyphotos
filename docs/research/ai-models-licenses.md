# Phase 0 Research: Offline AI Model Licenses

**Date:** 2026-12-29  
**Confidence:** Medium-High (preliminary license audit; each exact ONNX checkpoint + SHA-256 + training-data card must be re-verified in Phase 4 before enabling download in `models/registry.toml`).

## Summary Matrix

| Task | Candidate | Code/Weights License | Status | Caution / Audit Note |
|---|---|---|---|---|
| Background removal | `BiRefNet-lite` / `BiRefNet` | `MIT` | Candidate | Verify exact converted ONNX repo & commit SHA |
| Click-to-select | `SAM 2` / `MobileSAM` | `Apache-2.0` | Candidate | Prefer `MobileSAM` or `SAM 2 Tiny` for CPU latency |
| Object erase | `LaMa` (`big-lama`) | `Apache-2.0` | Candidate (review training data) | Code & official weights are Apache-2.0; confirm training-data clauses (Places2) before shipping weights in any bundle |
| Upscale / enhance | `Real-ESRGAN` | `BSD-3-Clause` | Candidate | Retain copyright notice in `THIRD_PARTY.md` |
| Face detection | `YuNet` (OpenCV Zoo) | `MIT` | Candidate | Lightweight, fast on CPU |
| Face recognition | `SFace` / `AuraFace` | `Apache-2.0` | Candidate | Opt-in only; embeddings encrypted with DPAPI |
| Face restore | `GFPGAN` | `Apache-2.0` | Hold (verify bundled deps) | Check bundled facexlib/detection weights; avoid InsightFace components |
| Semantic search | `SigLIP 2` | `Apache-2.0` | Candidate | Strong multilingual image-text retrieval |
| Depth estimation | `Depth Anything V2 Small` | `Apache-2.0` | **Small only** | Base/Large/Giant are `CC-BY-NC-4.0` — **strictly banned** |
| OCR (incl. Bangla) | `PaddleOCR` / `Tesseract` | `Apache-2.0` | Candidate | Verify Bangla (`ben`) accuracy & bundled model weights |
| Captions | `Florence-2` | `MIT` | Candidate | Large footprint; optional download pack only |
| Style transfer | `AdaIN` | `MIT` | Verify checkpoint | Audit exact pretrained VGG19/decoder weights license |

## Explicitly Banned
- `RMBG-1.4` / `RMBG-2.0` (non-commercial restrictions)
- `InsightFace` pretrained weights (`buffalo_*`, non-commercial/research restrictions)
- `Depth Anything V2` Base / Large / Giant (`CC-BY-NC-4.0`)
- Any checkpoint with missing, research-only, NC, or ND license terms

## Open Verification Tasks (Phase 4)
1. Pin exact ONNX export source URL, opset version, SHA-256, and bundled license file for each candidate.
2. Benchmark CPU vs DirectML/Windows ML latency and RAM on Ryzen 7 4800H + RTX 3050 Laptop.
3. Verify Bangla OCR recall on a CC0 test set.

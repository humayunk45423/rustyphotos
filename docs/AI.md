# Offline AI
Models download on user request (hash-verified) or ship in an optional offline pack. Candidates; license-audit re-verifies weights before adoption.

| Task | Candidate | Stated license |
|---|---|---|
| Background removal | BiRefNet-lite, BiRefNet (HQ) | MIT |
| Click-to-select | SAM 2 / MobileSAM | Apache-2.0 |
| Object erase | LaMa | Apache-2.0 |
| Upscale/enhance | Real-ESRGAN | BSD-3-Clause |
| Face detect | YuNet | MIT |
| Face recognition | SFace or AuraFace | Apache-2.0 |
| Face restore | GFPGAN (check bundled components and data) | verify |
| Semantic search | SigLIP 2 | Apache-2.0 |
| Depth (blur, relight, parallax) | Depth Anything V2 Small only | Apache-2.0 |
| OCR incl. Bangla | PaddleOCR; Tesseract for Bangla | Apache-2.0, verify coverage |
| Style transfer | AdaIN | MIT |
| Captions | Florence-2 | verify |

Banned: RMBG-1.4/2.0, InsightFace weights, any non-commercial weights.

"Help me edit" text commands (P3): map phrases to edit-graph operations with rules first, optional small local LLM later; always show the steps before applying.

Quality gates: cutout test set with hair, fur, glass; report IoU and edge error; manual refine brush always available. Every AI tool works on CPU, with progress and cancel.

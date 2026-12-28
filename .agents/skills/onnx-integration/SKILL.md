---
name: onnx-integration
description: Use when adding, converting, quantizing or running a local AI model.
---
# Procedure
1. license-audit passes. 2. Export/verify ONNX, record opset. 3. `ort` crate (pin exact version): Windows ML first, DirectML fallback, CPU last. 4. Tile large images with feathered overlap. 5. Lazy load, unload on idle, cancel support. 6. Compare output with reference framework. 7. Report latency and memory on CPU and GPU.

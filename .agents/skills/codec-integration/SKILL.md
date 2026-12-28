---
name: codec-integration
description: Use when adding or changing an image or video format, metadata or color profile handling.
---
# Procedure
1. License and patent check. 2. Probe dimensions before allocating. 3. Embedded preview first, full decode after. 4. Apply EXIF orientation and ICC. 5. Preserve metadata on export unless stripped by user. 6. Fuzz + corrupt-file tests. HEIC/HEVC: use the Windows codec via WIC (patent exposure), show a clear message if missing.

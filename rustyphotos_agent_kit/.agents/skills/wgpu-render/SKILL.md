---
name: wgpu-render
description: Use when writing WGSL shaders, canvas rendering, tiling or GPU compositing.
---
# Procedure
Linear-light 16-bit float working space; 512 px tiles with mip pyramid; recompute only dirty tiles; preview at screen resolution, full resolution on idle/export; handle device lost; software adapter fallback; CPU golden comparison with tolerance.

---
name: video-export
description: Use when rendering slideshows, highlight videos, Ken Burns motion, transitions or audio sync.
---
# Procedure
Timeline JSON -> wgpu frames -> Media Foundation hardware encoder (H.264/HEVC/AV1 if present). Detect beats, cut on beats. Face-aware framing keeps heads in view. Presets 16:9, 9:16, 1:1; 1080p/4K; 30/60 fps. Bundle only CC0 music; users may add their own.

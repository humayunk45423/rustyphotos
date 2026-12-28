# Editor specification
All tools non-destructive, maskable, undoable. 8/16-bit and float, linear-light compositing.

## Simple mode (P1)
| Tab | Contents |
|---|---|
| Crop | free and fixed ratios, social templates, straighten, rotate, flip, perspective, auto frame |
| Enhance | auto, exposure, brightness, contrast, highlights, shadows, whites, blacks, clarity, dehaze, temperature, tint, saturation, vibrance, sharpness, noise, vignette, grain; Relight (3 lights, color, focus point, presets incl. golden hour, depth-based) |
| Repair | object erase, spot fix, red eye, unblur, scratch removal |
| Stylize | filters with strength, LUTs, background blur/remove/replace, style transfer, markup (pen, highlighter, shapes, arrows, text) |

## Pro: raster
| ID | P | Group | Tools |
|---|---|---|---|
| E01 | 2 | Layers | pixel, adjustment, fill, group, text, vector, smart (linked/embedded); opacity; clipping; lock; align |
| E02 | 2 | Blend | normal, dissolve, darken, multiply, color burn, linear burn, darker color, lighten, screen, color dodge, linear dodge, lighter color, overlay, soft/hard/vivid/linear/pin light, hard mix, difference, exclusion, subtract, divide, hue, saturation, color, luminosity |
| E03 | 2 | Selection | rectangle, ellipse, lasso, polygon, magnetic, magic wand, quick select, color range, subject, sky, click-object; feather, grow, shrink, refine edge, save as channel |
| E04 | 2 | Masks | paint, gradient, luminosity, AI, vector |
| E05 | 2 | Paint | brush engine with pressure/tilt (Windows Ink), eraser, pencil, bucket, gradient, eyedropper, custom brushes |
| E06 | 2 | Retouch | clone stamp, healing, spot healing, patch, content-aware fill and move, dodge, burn, sponge, smudge, blur, sharpen |
| E07 | 2 | Adjust | levels, curves, HSL, color balance, selective color, channel mixer, photo filter, black and white, gradient map, posterize, threshold, invert, LUT |
| E08 | 2 | Transform | scale, rotate, skew, distort, perspective, warp, puppet, liquify |
| E09 | 3 | Filters | gaussian/lens/motion/radial blur, unsharp mask, high pass, noise, median, distort, pixelate, render, lens correction |
| E10 | 3 | Styles | shadow, inner shadow, glow, bevel, stroke, overlays |
| E11 | 2 | RAW | white balance, exposure, tone curve, demosaic choice, lens profile, denoise |
| E12 | 3 | Merge | HDR, panorama, focus stack |
| E13 | 2 | Automation | actions recorder, batch, export presets, watermark |
| E14 | 2 | Text | fonts, OpenType, complex scripts incl. Bangla (shaping via cosmic-text or parley) |
| E15 | 3 | Interop | PSD import/export with a documented fidelity table; native .rphoto format |

## Vector (Illustrator-relevant)
| ID | P | Tools |
|---|---|---|
| S01 | 3 | pen, curvature, anchor edit, pencil with smoothing |
| S02 | 3 | rectangle, rounded, ellipse, polygon, star, line, arrow |
| S03 | 3 | fill, stroke (dash, caps, joins, variable width), gradients, patterns |
| S04 | 3 | unite, subtract, intersect, exclude, divide, outline stroke, offset path |
| S05 | 3 | align, distribute, snapping, smart guides, rulers, artboards |
| S06 | 3 | text on path, convert text to outlines |
| S07 | 3 | image trace, SVG import/export, PDF export |

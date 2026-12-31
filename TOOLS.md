# RustyPhotos 1.9.3 — Tool Inventory & Implementation Audit

All 22 left-dock Photoshop/Illustrator tool groups, sub-tool flyout variants (`Right-Click` on icon or `Shift+<Key>`), and Options Bar controls implemented in `crates/rustyphotos-app` + `crates/rustyphotos-codec`.

| ID | Tool Group | Key | Cycle Sub-Tools (`Right-Click` / `Shift+Key`) | Options Bar Controls | Status |
|---:|---|---|---|---|---|
| 0 | **Move / Artboard** | `V` | Move Tool, `Alt+Drag` Duplicate Layer, Arrow Key Nudge (`1px`/`10px`) | Free Transform (`Ctrl+T`), Flip H/V | Working |
| 1 | **Marquee Select** | `M` | Rectangular, Elliptical, Single Row, Single Column (`Shift` Add, `Ctrl/Alt` Sub, Grab-Drag-Cut) | New/Add/Sub/Intersect, Shape Switch, Copy/Cut/Paste/In Place/Del/Invert/Clear | Working |
| 2 | **Lasso Select** | `L` | Freehand Lasso, Polygonal Lasso (vertex click + close), Magnetic Lasso (luminance edge snap) | New/Add/Sub/Intersect, Free/Poly/Mag, Clipboard & Selection Actions | Working |
| 3 | **Magic Wand / Quick Select** | `W` | Magic Wand (`flood_fill`), Quick Selection Brush | New/Add/Sub/Intersect, Wand/Quick, Tolerance (`2–150`), `Contiguous`, `Anti-alias`, `Sample All` | Working |
| 4 | **Crop** | `C` | Non-destructive Aspect & Custom Crop (`Enter` Apply, `Esc` Cancel, syncs Undo/Redo dims) | Original/1:1/4:3/16:9/3:2/9:16, Rotate 90°, Flip H/V, Cancel, Apply | Working |
| 5 | **Eyedropper / Ruler / Count** | `I` | Eyedropper (`FG` sample), Ruler (px + angle readout), Count (numbered pins) | Eyedropper / Ruler / Count segments | Working |
| 6 | **Healing Tools** | `J` | Spot Healing Brush, Red Eye Tool, Healing Brush (`Alt+Click` src), Patch / Remove Brush (3-pass harmonic inpaint) | Sub-tool segments, Size (`[ / ]`, `Alt+Right-Drag`) | Working |
| 7 | **Brush / Pencil / Mixer** | `B` | Brush (`per-stroke coverage`), Pencil (`99% hard`), Color Replacement (`hue/sat/lum`), Mixer Brush (`wet_mix`) | Sub-tool segments, Size, Hardness (`Shift+[ / ]`), Opacity (`0–9`), Flow (`Shift+0–9`) | Working |
| 8 | **Stamp Tools** | `S` | Clone Stamp (`Alt+Click` src + `Set Source`), Pattern Stamp (`Checker / Stripes / Dots / Grain`) | Clone / Pattern, Source Picker / Pattern Switcher, Size | Working |
| 9 | **History Tools** | `Y` | History Brush (tracks moved layer-local `original_rgba` coords), Art History Brush | History / Art History, Size | Working |
| 10 | **Eraser Tools** | `E` | Eraser (`Alt` = Erase to History), Magic Eraser, Background Eraser | Sub-tools, Size, Hardness, Opacity, Flow / Tolerance, `Contiguous`, `Anti-alias`, `Sample All` | Working |
| 11 | **Gradient / Paint Bucket** | `G` | Gradient (Linear, Radial, Angle, Reflected, Diamond), Paint Bucket (soft AA) | Gradient / Bucket, 5 Gradient Modes / Tolerance, `Contiguous`, `Anti-alias`, `Sample All` | Working |
| 12 | **Focus / Smudge** | `—` | Blur Tool, Sharpen Tool, Smudge Tool | Blur / Sharpen / Smudge, Size | Working |
| 13 | **Tone Tools** | `O` | Dodge Tool, Burn Tool, Sponge Tool | Dodge / Burn / Sponge, Size | Working |
| 14 | **Pen Tools** | `P` | Standard Pen (click anchors), Freeform Pen (drag trace), Curvature Pen (Catmull-Rom spline) | Pen / Freeform / Curvature, Stroke Path, Fill Path, Clear | Working |
| 15 | **Type Engine (`parley`/`skrifa`/`tiny-skia`)** | `T` | Horizontal Type, Vertical Type, Horizontal Type Mask, Vertical Type Mask (English + Bangla) | H/V/Mask, Font Picker (Search + Preview), Style, Pt Size, AA (`None..Subpixel`), Vector/Raster (`Custom %`), Align, Color, 16 Warps, Character/Paragraph Panel | Working |
| 16 | **Path / Direct Select** | `A` | Path Selection (whole layer pick/drag), Direct Selection (hollow cursor) | Path / Direct, Free Transform, Flip H/V | Working |
| 17 | **Shapes & Pathfinder** | `U` | Rectangle, Rounded Rectangle, Ellipse, Triangle, Star, Line | Shape Selector, Pathfinder Boolean Ops (`Unite`, `Subtract`, `Intersect`, `Exclude`) | Working |
| 18 | **Hand Pan** | `H` / `Space` | Canvas Drag Pan (temporary `Spacebar` hold anywhere) | `100%`, Fit Screen | Working |
| 19 | **Zoom** | `Z` | Click Zoom In, `Alt+Click` Zoom Out, `Ctrl + / - / 0 / 1`, Wheel Zoom | `100%`, Fit Screen | Working |
| 20 | **Frame Tool** | `K` | Drag to create rectangular placeholder Frame layer | Instructions hint | Working |
| 21 | **Rotate View** | `R` | Left 90° / Right 90° Canvas Rotation | `-90°`, `+90°` | Working |
| — | **Free Transform (`Ctrl+T`)** | `Ctrl+T` | Interactive bilinear scale / rotate / flip on active layer + corner handle drag | `W %`, `H %`, `Angle °`, Flip H/V, `+90°`, Cancel (`Esc`), Commit (`Enter`) | Working |
| — | **Guides & Color Swatches** | `D`/`X`/`Q`/`Ctrl+R`/`Ctrl+'` | Default B/W (`D`), Swap FG/BG (`X`), Quick Mask (`Q`), Rulers (`Ctrl+R`), Grid (`Ctrl+'`) | Hover tooltips on all swatches, micro buttons, Flatten, and Options Bar controls | Working |

# RustyPhotos 1.9.3 — Tool Options Bar Audit (`OPTIONS.md`)

Audit of every tool in `crates/rustyphotos-app/ui/editor_bar.slint` and `crates/rustyphotos-app/src/v180_handlers.rs` against `RustyPhotos 1.9.3 Options Bar.md` (Photoshop for Windows layout, controls, order, defaults, and shortcuts).

## Global Bar & Chrome Rules

| Item | Exists Now | Works | Control Type Now | Required |
|---|---|---|---|---|
| Tool preset icon + dropdown (`Reset Tool` / `Reset All`) | Partial (static `active-tool-name` pill) | No preset reset/save | Accent `Rectangle` badge | Tool-preset icon button + dropdown (`Reset Tool` / `Reset All`) |
| Unrelated Save / PDF / SVG / Undo / Redo / Zoom in bar | Yes (right end of `editor_bar.slint`) | Yes | `IconBtn` + `Text` | **Remove from Options Bar** (Undo/Redo already in top bar; Save/Export in File/Save menu) |
| Overflow `»` on narrow windows | No (`Flickable` on Type only; other tools clip) | Partial | `Flickable` (Type only) | Fixed `40 px` bar height, `26–28 px` controls, `»` overflow popover when narrow |
| Shared components (`Dropdown`, `NumberField`, `IconGroup`, `ColorSwatch`, `OptionsSeparator`, `Popover`) | No (ad-hoc `ChipBtn` + `IconBtn` `-`/`+` steppers) | Partial | Ad-hoc widgets | Build the 6 shared Slint components once and drive all tool bars from structured definitions |

---

## Tool-by-Tool Audit (Toolbar Order)

### 1. Type Tool (`15` — Horizontal / Vertical / Type Masks, `T`) — **Build First**

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Type | Tool preset + Orientation (`H` / `V`) | No | No | Static badge only | Tool-preset dropdown + `H` / `V` toggle |
| Type | Font Family | Yes | Yes | `ChipBtn` opening `show-font-picker` | Searchable `Dropdown` with live preview, recent & favourites |
| Type | Font Style (`Regular`, `Bold`, `Italic`, ...) | Yes | Yes (cycles 4 fixed styles) | `ChipBtn` (cycle button) | `Dropdown` listing only real faces the selected font has |
| Type | Font Size | Yes | Yes | `Text` + `-`/`+` steppers (`8..300`) | `NumberField` (`6–72 pt` presets dropdown + typed input + scrub + wheel + Shift×10) |
| Type | Anti-alias (`None`, `Sharp`, `Crisp`, `Strong`, `Smooth`) | Yes (2-state) | Yes (Smooth/Crisp only) | `ChipBtn` toggle (`AA:Smooth` / `AA:Crisp`) | `Dropdown` (`None`, `Sharp`, `Crisp`, `Strong`, `Smooth`) |
| Type | Alignment (`Left`, `Center`, `Right`) | Yes | Yes | 3 separate `ChipBtn` (`L`, `C`, `R`) | Joined `IconGroup` (align left / center / right icons) |
| Type | Text Colour | Yes | Yes | 24×24 `Rectangle` swatch | `ColorSwatch` opening Color Picker |
| Type | Warp Text | Yes | Yes (cycles 16 presets + bend `-`/`+`) | `ChipBtn` (cycle button) + `-`/`+` | Warp icon button opening **Warp Popover/Dialog** (Style `Dropdown`, H/V toggle, Bend + H/V Distortion sliders, live preview) |
| Type | Character & Paragraph Panel | Split onto bar (`B`, `I`, `U`, `Lead`, `Trk`, `Kern`) | Yes | Loose buttons & `-`/`+` steppers on bar | Single panel toggle icon opening **Character & Paragraph Popover** (Leading, Kerning, Tracking, V/H Scale, Baseline Shift, Faux Bold/Italic, Caps/Small Caps, Super/Subscript, Underline, Strikethrough, Justification, Indents, Paragraph Spacing) |
| Type | Outline & Shadow | Yes (on bar) | Yes | `-`/`+` steppers + swatch + `ChipBtn` | Move to **Layer Styles** (`Stroke`, `Drop Shadow`), remove from Options Bar |
| Type | Commit (`✓`) & Cancel (`⊘`) | Yes (`Done` / `Cancel` text buttons) | Yes | `PrimaryBtn` + `ChipBtn` | Compact `⊘` Cancel and `✓` Commit **icon buttons** (shown only while editing) |

---

### 2. Move (`0`, `V`) & Path/Direct Selection (`16`, `A`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Move | Auto-Select + Target (`Layer`/`Group`) | No | No | Hint `Text` only | Checkbox + `Dropdown` (`Layer` / `Group`) |
| Move | Show Transform Controls | No | No | — | Checkbox |
| Move | Align & Distribute + `…` | No | No | — | `IconGroup` (align/distribute) + `…` popover |
| Path/Direct Sel | Select (`Active Layers`/`All Layers`), Fill, Stroke, W, H, Operations, Align, Arrange, Constrain Path Dragging | No | No | Hint `Text` only | Shared vector controls (`Dropdown`, `ColorSwatch`, `NumberField`, `IconGroup`, Checkbox) |

---

### 3. Marquees (`1`, `M`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Marquee | Shape (`Rect`/`Elliptical`) | Yes | Yes | `ChipBtn` | In toolbar flyout; Options Bar starts with **Sel** |
| Marquee | Selection Mode (`New`/`Add`/`Subtract`/`Intersect`) | No | No | Missing (`Copy`/`Cut`/`Paste`/`InPlace`/`Del`/`Inv`/`Clear` chips shown instead) | Joined `IconGroup` (New / Add / Subtract / Intersect) |
| Marquee | Feather | No | No | — | `NumberField` (`0..250 px`) |
| Marquee | Anti-alias | No | No | — | Checkbox (Elliptical) |
| Marquee | Style (`Normal`/`Fixed Ratio`/`Fixed Size`), `W`, `H` | No | No | — | `Dropdown` + `NumberField` (`W`, `H`) |
| Marquee | Select and Mask | No | No | — | Action button (or hidden in `OPTIONS.md` if deferred) |

---

### 4. Lassos (`2`, `L`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Lasso | Selection Mode (`New`/`Add`/`Subtract`/`Intersect`) | No | No | Missing (clipboard chips shown instead) | Joined `IconGroup` |
| Lasso | Feather, Anti-alias, Select and Mask | No | No | — | `NumberField` + Checkbox + Button |
| Magnetic Lasso | Width, Contrast, Frequency, Pen Pressure | No | No | — | `NumberField`s + Pressure icon toggle |

---

### 5. Magic Wand / Quick Selection / Object Selection (`3`, `W`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Wand / Quick Sel / Obj Sel | Selection Mode (`New`/`Add`/`Subtract`/`Intersect`) | No | No | Missing (clipboard chips shown instead) | Joined `IconGroup` |
| Magic Wand | Sample Size (`Point`/`3×3`/`5×5`...) | No | No | — | `Dropdown` |
| Magic Wand | Tolerance | Yes | Yes | `Text` + `-`/`+` steppers | `NumberField` (`0..255`) |
| Magic Wand | Anti-alias, Contiguous, Sample All Layers, Select Subject | No | No | — | Checkboxes + `Select Subject` button |

---

### 6. Crop (`4`, `C`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Crop | Aspect Ratio (`Original`, `1:1`, `4:3`, `16:9`, `3:2`, `9:16`) | Yes | Yes | 6 `ChipBtn`s | `Dropdown` + `W` `NumberField` + swap icon + `H` `NumberField` + `Clear` |
| Crop | Straighten, Overlay (`Rule of Thirds`/`Grid`...), Settings gear | No | No | — | Straighten icon + Overlay `Dropdown` + Settings `Popover` |
| Crop | Delete Cropped Pixels, Content-Aware | No | No | — | Checkboxes |
| Crop | Rotate / Flip shortcuts | Yes | Yes | 4 `IconBtn`s | Keep in Image menu / Crop settings popover |
| Crop | Reset, Cancel (`⊘`), Commit (`✓`) | Partial (`Apply (Enter)` + `Cancel`) | Yes | Wide `Rectangle` + `ChipBtn` | Reset icon + `⊘` Cancel + `✓` Commit icons |

---

### 7. Eyedropper / Ruler / Count (`5`, `I`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Eyedropper | Sample Size, Sample (`Current`/`All`), Show Sampling Ring | No | No | Variant `ChipBtn`s only | `Dropdown` + `Dropdown` + Checkbox |
| Ruler | `X`, `Y`, `W`, `H`, `A`, `L`, `Straighten Layer`, `Clear` | Partial (status bar readout only) | Partial | None | Readouts + `Straighten` + `Clear` |
| Count | Count Group, Marker Size, Label Size, `Clear` | Partial (`count_marks`) | Partial | None | `Dropdown` + `NumberField`s + `Clear` |

---

### 8. Healing / Red Eye (`6`, `J`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Spot Healing | Brush (`Size`/`Hardness`), Mode, Type, Sample All Layers, Pressure | Size only | Yes | `Text` + `-`/`+` steppers | Brush tip `Popover` + `Dropdown`s + Checkbox + Pressure toggle |
| Red Eye | Pupil Size, Darken Amount | Size only | Partial | `Text` + `-`/`+` steppers | `NumberField` (Pupil Size %) + `NumberField` (Darken %) |

---

### 9. Brush / Pencil / Color Replacement (`7`, `B`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Brush | Brush tip (`Size`, `Hardness`, presets) | Size only | Yes | `Text` + `-`/`+` steppers | Brush tip `Dropdown`/`Popover` (size, hardness, presets) + Brush panel icon |
| Brush | Blend Mode | No | No | — | `Dropdown` (blend modes) |
| Brush | Opacity & Flow | Yes (`Op %`, `Flow %`) | Yes | `Text` + `-`/`+` steppers | `NumberField` (Opacity %) + Pressure-Opacity icon + `NumberField` (Flow %) |
| Brush | Airbrush, Smoothing + gear, Angle, Pressure-Size, Symmetry | No | No | — | Icon toggles + `NumberField`s + Symmetry `Dropdown` |
| Pencil | Auto Erase (instead of Flow) | No | No | Shares Brush row | Checkbox `Auto Erase` |
| Color Replace | Sampling, Limits, Tolerance | No | No | Shares Brush row | Sampling `IconGroup` + Limits `Dropdown` + `NumberField` (Tolerance) |

---

### 10. Clone Stamp (`8`, `S`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Clone Stamp | Brush tip, Mode, Opacity, Flow, Aligned, Sample (`Current`/`All`) | Size + `Set Source` chip | Yes | `ChipBtn` + `-`/`+` steppers | Brush tip `Popover` + `Dropdown`s + `NumberField`s + Checkbox `Aligned` |

---

### 11. History Brush (`9`, `Y`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| History Brush | Brush tip, Mode, Opacity, Flow | Size only | Yes | `Text` + `-`/`+` steppers | Brush tip `Popover` + `Dropdown` (Mode) + `NumberField`s (Opacity, Flow) |

---

### 12. Erasers (`10`, `E`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Eraser | Brush tip, Mode (`Brush`/`Pencil`/`Block`), Opacity, Flow, Smoothing, Erase to History | Size only (`Op`/`Flow` wired in Rust but not shown on bar) | Yes | `ChipBtn`s + `-`/`+` steppers | Brush tip `Popover` + Mode `Dropdown` + `NumberField`s (Opacity, Flow, Smoothing) + Checkbox `Erase to History` |
| Magic Eraser | Tolerance, Anti-alias, Contiguous, Sample All Layers, Opacity | No (uses `wand_tolerance`) | Partial | Hidden behind Eraser row | `NumberField` (Tolerance) + Checkboxes + `NumberField` (Opacity) |

---

### 13. Gradient & Paint Bucket (`11`, `G`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Gradient | Gradient preview, 5 type icons, Mode, Opacity, Reverse, Dither, Transparency, Method | No | Partial (Linear only) | Shares `Tol` row | Gradient preview `Dropdown` + 5-type `IconGroup` + Mode `Dropdown` + `NumberField` (Opacity) + Checkboxes + Method `Dropdown` |
| Paint Bucket | Fill (`FG`/`Pattern`), Mode, Opacity, Tolerance, Anti-alias, Contiguous, All Layers | `Tol` only | Partial | `Text` + `-`/`+` steppers | Fill `Dropdown` + Mode `Dropdown` + `NumberField`s (Opacity, Tolerance) + Checkboxes |

---

### 14. Blur / Sharpen / Smudge (`12`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Blur / Sharpen / Smudge | Brush tip, Mode, Strength, Sample All Layers, Finger Painting (Smudge) | Size only | Yes | `ChipBtn`s + `-`/`+` steppers | Brush tip `Popover` + Mode `Dropdown` + `NumberField` (Strength %) + Checkboxes |

---

### 15. Dodge / Burn / Sponge (`13`, `O`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Dodge / Burn | Brush tip, Range (`Shadows`/`Midtones`/`Highlights`), Exposure, Protect Tones | Size only | Yes | `ChipBtn`s + `-`/`+` steppers | Brush tip `Popover` + Range `Dropdown` + `NumberField` (Exposure %) + Checkbox `Protect Tones` |
| Sponge | Brush tip, Mode (`Desaturate`/`Saturate`), Flow, Vibrance | Size only | Yes | Shares Dodge/Burn row | Brush tip `Popover` + Mode `Dropdown` + `NumberField` (Flow %) + Checkbox `Vibrance` |

---

### 16. Pen (`14`, `P`) & Shapes (`17`, `U`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Pen | Mode (`Shape`/`Path`/`Pixels`), Fill, Stroke, Width, W, H, Path Ops, Align, Arrange, Auto Add/Delete | `Stroke` / `Fill` / `Clear` buttons | Yes | `PrimaryBtn` + `ChipBtn`s | Mode `Dropdown` + `ColorSwatch`es + `NumberField`s + `Dropdown`s + `Stroke`/`Fill`/`Clear` |
| Shapes | Mode, Fill, Stroke, Width, Stroke Style, W, Link, H, Path Ops, Align, Arrange, Radius/Sides | 6 shape `ChipBtn`s + 4 pathfinder symbols | Yes | `ChipBtn`s | Mode `Dropdown` + `ColorSwatch`es + `NumberField`s (`W`, `H`, `Width`, `Radius`/`Sides`) + `Dropdown`s |

---

### 17. Hand (`18`, `H`) & Zoom (`19`, `Z`)

| Tool | Option | Exists | Works | Control Type Now | Required |
|---|---|---|---|---|---|
| Hand | `Scroll All Windows`, `100%`, `Fit Screen`, `Fill Screen` | No | No | Hint `Text` only | `100%`, `Fit Screen`, `Fill Screen` buttons |
| Zoom | `Zoom In`/`Out` toggle, `Resize Windows`, `Scrubby Zoom`, `100%`, `Fit Screen`, `Fill Screen` | No | No | Hint `Text` only | `In`/`Out` `IconGroup` + Checkboxes + `100%` / `Fit` / `Fill` buttons |

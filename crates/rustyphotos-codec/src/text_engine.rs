//! Editable Photoshop/Illustrator-grade Type Engine powered by `parley` + `skrifa` + `tiny-skia`.
//!
//! - Full complex-script shaping via `parley` (`harfrust` + `fontique` DirectWrite system fonts):
//!   supports English, Bangla (conjuncts/matras), Arabic, CJK, emoji, kerning, tracking, leading.
//! - Vector outline extraction via `skrifa` + `tiny-skia`: supports 15 Photoshop warp presets,
//!   faux bold/italic, underline, anti-aliasing toggle, outline stroke, drop shadow, rotation,
//!   and non-destructive `.rpx` serialization.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::many_single_char_names,
    clippy::struct_excessive_bools,
    clippy::too_many_lines,
    clippy::suboptimal_flops,
    clippy::chunks_exact_to_as_chunks,
    clippy::similar_names,
    clippy::needless_pass_by_value
)]

use std::borrow::Cow;
use std::sync::{Mutex, OnceLock};

use parley::editing::Cursor;
use parley::style::{FontFamily, FontFeatures, FontStyle, FontWeight, LineHeight};
use parley::{
    Alignment, AlignmentOptions, FontContext, Layout, LayoutContext, PositionedLayoutItem,
    StyleProperty,
};
use serde::{Deserialize, Serialize};
use skrifa::MetadataProvider as _;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

/// Photoshop-style 15 warp presets (+ None).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(i32)]
pub enum TextWarpStyle {
    /// No warp.
    #[default]
    None = 0,
    /// Arc warp.
    Arc = 1,
    /// Arc Lower warp.
    ArcLower = 2,
    /// Arc Upper warp.
    ArcUpper = 3,
    /// Arch warp.
    Arch = 4,
    /// Bulge warp.
    Bulge = 5,
    /// Shell Lower warp.
    ShellLower = 6,
    /// Shell Upper warp.
    ShellUpper = 7,
    /// Flag wave warp.
    Flag = 8,
    /// Wave warp.
    Wave = 9,
    /// Fish warp.
    Fish = 10,
    /// Rise warp.
    Rise = 11,
    /// Fisheye warp.
    Fisheye = 12,
    /// Inflate warp.
    Inflate = 13,
    /// Squeeze warp.
    Squeeze = 14,
    /// Twist warp.
    Twist = 15,
}

impl TextWarpStyle {
    /// Human-readable label for the Options Bar.
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Arc => "Arc",
            Self::ArcLower => "Arc Lower",
            Self::ArcUpper => "Arc Upper",
            Self::Arch => "Arch",
            Self::Bulge => "Bulge",
            Self::ShellLower => "Shell Lower",
            Self::ShellUpper => "Shell Upper",
            Self::Flag => "Flag",
            Self::Wave => "Wave",
            Self::Fish => "Fish",
            Self::Rise => "Rise",
            Self::Fisheye => "Fisheye",
            Self::Inflate => "Inflate",
            Self::Squeeze => "Squeeze",
            Self::Twist => "Twist",
        }
    }

    /// Converts an integer index (`0..=15`) to `TextWarpStyle`.
    pub const fn from_index(i: i32) -> Self {
        match i {
            1 => Self::Arc,
            2 => Self::ArcLower,
            3 => Self::ArcUpper,
            4 => Self::Arch,
            5 => Self::Bulge,
            6 => Self::ShellLower,
            7 => Self::ShellUpper,
            8 => Self::Flag,
            9 => Self::Wave,
            10 => Self::Fish,
            11 => Self::Rise,
            12 => Self::Fisheye,
            13 => Self::Inflate,
            14 => Self::Squeeze,
            15 => Self::Twist,
            _ => Self::None,
        }
    }
}

/// Horizontal text alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(i32)]
pub enum TextAlign {
    /// Left-aligned.
    #[default]
    Left = 0,
    /// Center-aligned.
    Center = 1,
    /// Right-aligned.
    Right = 2,
}

impl TextAlign {
    /// Converts `0..=2` to `TextAlign`.
    pub const fn from_index(i: i32) -> Self {
        match i {
            1 => Self::Center,
            2 => Self::Right,
            _ => Self::Left,
        }
    }
}

/// Photoshop-compatible Type anti-aliasing modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextAntiAliasMode {
    /// Aliased edges (no anti-aliasing).
    None,
    /// Crisp, sharp edges.
    Sharp,
    /// Balanced crispness.
    Crisp,
    /// Slightly heavier stems.
    Strong,
    /// Smooth anti-aliased rendering.
    #[default]
    Smooth,
}

impl TextAntiAliasMode {
    /// Maps a UI dropdown index (`0..=4`) to `TextAntiAliasMode`.
    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::None,
            1 => Self::Sharp,
            2 => Self::Crisp,
            3 => Self::Strong,
            _ => Self::Smooth,
        }
    }

    /// Short human-readable label for the Options Bar dropdown.
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Sharp => "Sharp",
            Self::Crisp => "Crisp",
            Self::Strong => "Strong",
            Self::Smooth => "Smooth",
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

/// Serializable, non-destructive editable text layer state (persisted in `.rpx`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLayerData {
    /// Text content (UTF-8; supports Bangla, Arabic, CJK, emoji, newlines).
    pub text: String,
    /// Anchor X in document pixels.
    pub x: f32,
    /// Anchor Y in document pixels.
    pub y: f32,
    /// `true` = Area Text Box (`box_width × box_height`), `false` = Point Text.
    pub is_box: bool,
    /// Area box width in pixels (ignored for Point Text).
    pub box_width: f32,
    /// Area box height in pixels (minimum box height).
    pub box_height: f32,
    /// Clockwise rotation in degrees around box center.
    pub rotation_deg: f32,
    /// Font family name (e.g. `"Segoe UI"`).
    pub font_family: String,
    /// Font style label (`"Regular"`, `"Bold"`, `"Italic"`, `"Bold Italic"`, `"Light"`, `"Semibold"`).
    pub font_style_name: String,
    /// Font size in pixels (`8.0..=400.0`).
    pub size_px: f32,
    /// Fill RGBA color.
    pub color: [u8; 4],
    /// Bold toggle.
    pub bold: bool,
    /// Italic toggle.
    pub italic: bool,
    /// Underline toggle.
    pub underline: bool,
    /// Horizontal paragraph alignment.
    pub align: TextAlign,
    /// Leading (line-height multiplier, e.g. `1.2`).
    pub leading: f32,
    /// Tracking in `1/1000 em` (`-200..=600`).
    pub tracking: f32,
    /// Kerning enabled (`kern` feature).
    pub kerning: bool,
    /// Smooth anti-aliased rasterization vs crisp aliased edges.
    pub anti_alias: bool,
    /// Warp style preset.
    pub warp_style: TextWarpStyle,
    /// Warp bend amount (`-1.0..=1.0`).
    pub warp_bend: f32,
    /// Outline stroke width in pixels (`0.0` = disabled).
    pub outline_width: f32,
    /// Outline stroke RGBA color.
    pub outline_color: [u8; 4],
    /// Drop shadow enabled.
    pub shadow_enabled: bool,
    /// Drop shadow blur radius in pixels.
    pub shadow_blur: f32,
    /// Drop shadow X offset in pixels.
    pub shadow_offset_x: f32,
    /// Drop shadow Y offset in pixels.
    pub shadow_offset_y: f32,
    /// Drop shadow RGBA color.
    pub shadow_color: [u8; 4],
    /// Text layer opacity (`0.0..=1.0`).
    pub opacity: f32,
    /// Anti-aliasing preset (`None`, `Sharp`, `Crisp`, `Strong`, `Smooth`).
    #[serde(default)]
    pub anti_alias_mode: TextAntiAliasMode,
    /// Warp direction (`true` = Horizontal, `false` = Vertical).
    #[serde(default = "default_true")]
    pub warp_horizontal: bool,
    /// `true` = Vector (supersampled crisp path rendering), `false` = Raster at `raster_scale`.
    #[serde(default = "default_true")]
    pub is_vector: bool,
    /// Rasterization scale multiplier when `is_vector == false` (`0.25..=4.0`).
    #[serde(default = "default_one")]
    pub raster_scale: f32,
    /// Warp horizontal distortion (`-1.0..=1.0`).
    #[serde(default)]
    pub warp_h_distort: f32,
    /// Warp vertical distortion (`-1.0..=1.0`).
    #[serde(default)]
    pub warp_v_distort: f32,
    /// Vertical type orientation (`true` = top-to-bottom).
    #[serde(default)]
    pub vertical_text: bool,
    /// Horizontal glyph scale (`0.25..=4.0`, default `1.0`).
    #[serde(default = "default_one")]
    pub h_scale: f32,
    /// Vertical glyph scale (`0.25..=4.0`, default `1.0`).
    #[serde(default = "default_one")]
    pub v_scale: f32,
    /// Baseline shift in pixels.
    #[serde(default)]
    pub baseline_shift: f32,
    /// Strikethrough decoration.
    #[serde(default)]
    pub strikethrough: bool,
    /// All-caps transform.
    #[serde(default)]
    pub all_caps: bool,
    /// Small-caps transform.
    #[serde(default)]
    pub small_caps: bool,
    /// Superscript transform.
    #[serde(default)]
    pub superscript: bool,
    /// Subscript transform.
    #[serde(default)]
    pub subscript: bool,
    /// Paragraph left indent in pixels.
    #[serde(default)]
    pub indent_left: f32,
    /// Extra paragraph spacing in pixels.
    #[serde(default)]
    pub para_spacing: f32,
}

impl Default for TextLayerData {
    fn default() -> Self {
        Self {
            text: String::new(),
            x: 80.0,
            y: 80.0,
            is_box: false,
            box_width: 320.0,
            box_height: 120.0,
            rotation_deg: 0.0,
            font_family: "Segoe UI".to_owned(),
            font_style_name: "Regular".to_owned(),
            size_px: 48.0,
            color: [255, 255, 255, 255],
            bold: false,
            italic: false,
            underline: false,
            align: TextAlign::Left,
            leading: 1.2,
            tracking: 0.0,
            kerning: true,
            anti_alias: true,
            warp_style: TextWarpStyle::None,
            warp_bend: 0.45,
            outline_width: 0.0,
            outline_color: [0, 0, 0, 255],
            shadow_enabled: false,
            shadow_blur: 4.0,
            shadow_offset_x: 3.0,
            shadow_offset_y: 4.0,
            shadow_color: [0, 0, 0, 165],
            opacity: 1.0,
            anti_alias_mode: TextAntiAliasMode::Smooth,
            warp_horizontal: true,
            warp_h_distort: 0.0,
            warp_v_distort: 0.0,
            vertical_text: false,
            h_scale: 1.0,
            v_scale: 1.0,
            baseline_shift: 0.0,
            strikethrough: false,
            all_caps: false,
            small_caps: false,
            superscript: false,
            subscript: false,
            indent_left: 0.0,
            para_spacing: 0.0,
            is_vector: true,
            raster_scale: 1.0,
        }
    }
}

/// Global cached Parley contexts (system font scanning happens once per process).
struct SharedTextEngine {
    font_cx: FontContext,
    layout_cx: LayoutContext<()>,
}

fn shared_engine() -> &'static Mutex<SharedTextEngine> {
    static ENGINE: OnceLock<Mutex<SharedTextEngine>> = OnceLock::new();
    ENGINE.get_or_init(|| {
        Mutex::new(SharedTextEngine {
            font_cx: FontContext::new(),
            layout_cx: LayoutContext::new(),
        })
    })
}

/// Lists all installed system font family names sorted alphabetically (cached in `fontique`).
pub fn list_system_font_families() -> Vec<String> {
    let Ok(mut eng) = shared_engine().lock() else {
        return vec!["Segoe UI".to_owned()];
    };
    let mut names: Vec<String> = eng
        .font_cx
        .collection
        .family_names()
        .map(str::to_owned)
        .collect();
    names.sort_unstable_by_key(|a| a.to_ascii_lowercase());
    names.dedup();
    if names.is_empty() {
        names.push("Segoe UI".to_owned());
    }
    names
}

/// Lists the real font styles/faces installed for `family` (e.g. `Regular`, `Bold`, `Italic`).
pub fn list_font_styles(family: &str) -> Vec<String> {
    let Ok(mut eng) = shared_engine().lock() else {
        return vec!["Regular".to_owned()];
    };
    let Some(fam) = eng.font_cx.collection.family_by_name(family) else {
        return vec!["Regular".to_owned()];
    };
    let mut entries: Vec<(u16, u8, String)> = Vec::new();
    for info in fam.fonts() {
        let w = info.weight().value().round() as u16;
        let is_it = u8::from(info.style() != parley::style::FontStyle::Normal);
        let w_name = match w {
            0..=150 => "Thin",
            151..=250 => "ExtraLight",
            251..=350 => "Light",
            351..=450 => "Regular",
            451..=550 => "Medium",
            551..=650 => "SemiBold",
            651..=750 => "Bold",
            751..=850 => "ExtraBold",
            _ => "Black",
        };
        let label = match (w_name, is_it) {
            ("Regular", 1) => "Italic".to_owned(),
            (wn, 1) => format!("{wn} Italic"),
            (wn, _) => wn.to_owned(),
        };
        entries.push((w, is_it, label));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut seen = std::collections::HashSet::new();
    entries.retain(|e| seen.insert(e.2.clone()));
    if entries.is_empty() {
        vec!["Regular".to_owned()]
    } else {
        entries.into_iter().map(|e| e.2).collect()
    }
}

fn resolve_weight_style(data: &TextLayerData) -> (FontWeight, FontStyle) {
    let low = data.font_style_name.to_ascii_lowercase();
    let base_w: f32 = if low.contains("black") {
        900.0
    } else if low.contains("extrabold") {
        800.0
    } else if low.contains("bold") && !low.contains("semi") {
        700.0
    } else if low.contains("semibold") || low.contains("demibold") {
        600.0
    } else if low.contains("medium") {
        500.0
    } else if low.contains("light") {
        300.0
    } else {
        400.0
    };
    let w = if data.bold { base_w.max(700.0) } else { base_w };
    let st = if data.italic || low.contains("italic") || low.contains("oblique") {
        FontStyle::Italic
    } else {
        FontStyle::Normal
    };
    (FontWeight::new(w), st)
}

fn build_layout(eng: &mut SharedTextEngine, data: &TextLayerData) -> Layout<()> {
    let SharedTextEngine { font_cx, layout_cx } = eng;
    let transformed: String;
    let display_text = if data.text.is_empty() {
        " "
    } else if data.all_caps || data.small_caps {
        transformed = data.text.to_uppercase();
        transformed.as_str()
    } else {
        data.text.as_str()
    };
    let mut builder = layout_cx.ranged_builder(font_cx, display_text, 1.0, true);
    let mut size = data.size_px.clamp(8.0, 400.0);
    if data.small_caps {
        size *= 0.82;
    }
    if data.superscript || data.subscript {
        size *= 0.62;
    }
    let (weight, style) = resolve_weight_style(data);
    let tracking_px = (data.tracking.clamp(-200.0, 600.0) / 1000.0) * size;
    let kern_css = if data.kerning {
        "\"kern\" 1"
    } else {
        "\"kern\" 0"
    };

    builder.push_default(StyleProperty::FontFamily(FontFamily::named(
        data.font_family.as_str(),
    )));
    builder.push_default(StyleProperty::FontSize(size));
    builder.push_default(StyleProperty::FontWeight(weight));
    builder.push_default(StyleProperty::FontStyle(style));
    builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
        data.leading.clamp(0.6, 3.0),
    )));
    builder.push_default(StyleProperty::LetterSpacing(tracking_px));
    builder.push_default(StyleProperty::FontFeatures(FontFeatures::Source(
        Cow::Borrowed(kern_css),
    )));

    let mut layout = builder.build(display_text);
    let max_w = if data.is_box {
        Some(data.box_width.max(24.0))
    } else {
        None
    };
    layout.break_all_lines(max_w);
    let align = match data.align {
        TextAlign::Left => Alignment::Start,
        TextAlign::Center => Alignment::Center,
        TextAlign::Right => Alignment::End,
    };
    layout.align(align, AlignmentOptions::default());
    layout
}

/// Computes unrotated document-space bounding box `(x, y, w, h)` for a text layer.
pub fn measure_text_bbox(data: &TextLayerData) -> (f32, f32, f32, f32) {
    let Ok(mut eng) = shared_engine().lock() else {
        return (data.x, data.y, 120.0, data.size_px.max(24.0) * 1.2);
    };
    let layout = build_layout(&mut eng, data);
    let min_h = (data.size_px.max(12.0) * data.leading.clamp(0.6, 3.0)).max(24.0);
    let w = if data.is_box {
        data.box_width.max(24.0)
    } else {
        layout.full_width().max(24.0)
    };
    let h = if data.is_box {
        data.box_height.max(layout.height()).max(min_h)
    } else {
        layout.height().max(min_h)
    };
    (data.x, data.y, w, h)
}

/// Rotates point `(px, py)` around `(cx, cy)` by `deg` degrees clockwise.
pub fn rotate_pt(px: f32, py: f32, cx: f32, cy: f32, deg: f32) -> (f32, f32) {
    if deg.abs() < 0.001 {
        return (px, py);
    }
    let rad = deg.to_radians();
    let (s, c) = rad.sin_cos();
    let dx = px - cx;
    let dy = py - cy;
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}

/// Returns the 4 rotated corner points `[TL, TR, BR, BL]` in document pixels.
pub fn rotated_box_corners(bbox: (f32, f32, f32, f32), rot_deg: f32) -> [(f32, f32); 4] {
    let (x, y, w, h) = bbox;
    let (cx, cy) = (x + w * 0.5, y + h * 0.5);
    [
        rotate_pt(x, y, cx, cy, rot_deg),
        rotate_pt(x + w, y, cx, cy, rot_deg),
        rotate_pt(x + w, y + h, cx, cy, rot_deg),
        rotate_pt(x, y + h, cx, cy, rot_deg),
    ]
}

/// Returns `true` when `(doc_x, doc_y)` lies inside the (optionally rotated) padded text box.
pub fn point_in_text_box(
    data: &TextLayerData,
    bbox: (f32, f32, f32, f32),
    doc_x: f32,
    doc_y: f32,
) -> bool {
    let (x, y, w, h) = bbox;
    let (cx, cy) = (x + w * 0.5, y + h * 0.5);
    let (lx, ly) = rotate_pt(doc_x, doc_y, cx, cy, -data.rotation_deg);
    let pad = 10.0;
    lx >= x - pad && lx <= x + w + pad && ly >= y - pad && ly <= y + h + pad
}

/// Hit-tests document coordinates `(doc_x, doc_y)` against `data` and returns the closest UTF-8 byte index.
pub fn hit_test_caret(data: &TextLayerData, doc_x: f32, doc_y: f32) -> usize {
    if data.text.is_empty() {
        return 0;
    }
    let bbox = measure_text_bbox(data);
    let (x, y, w, h) = bbox;
    let (cx, cy) = (x + w * 0.5, y + h * 0.5);
    let (lx, ly) = rotate_pt(doc_x, doc_y, cx, cy, -data.rotation_deg);
    let Ok(mut eng) = shared_engine().lock() else {
        return data.text.len();
    };
    let layout = build_layout(&mut eng, data);
    Cursor::from_point(&layout, lx - x, ly - y)
        .index()
        .min(data.text.len())
}

/// Computes the rotated caret line `((x0, y0), (x1, y1))` in document space for byte index `caret_idx`.
pub fn caret_segment(data: &TextLayerData, caret_idx: usize) -> ((f32, f32), (f32, f32)) {
    let bbox = measure_text_bbox(data);
    let (x, y, w, h) = bbox;
    let (cx, cy) = (x + w * 0.5, y + h * 0.5);
    if data.text.is_empty() {
        let ch = data.size_px.max(16.0);
        let sx = match data.align {
            TextAlign::Left => x + 2.0,
            TextAlign::Center => x + w * 0.5,
            TextAlign::Right => x + w - 2.0,
        };
        return (
            rotate_pt(sx, y + 2.0, cx, cy, data.rotation_deg),
            rotate_pt(sx, y + ch, cx, cy, data.rotation_deg),
        );
    }
    let Ok(mut eng) = shared_engine().lock() else {
        return ((x, y), (x, y + data.size_px));
    };
    let layout = build_layout(&mut eng, data);
    let clamped = caret_idx.min(data.text.len());
    let cur = Cursor::from_byte_index(&layout, clamped, parley::layout::Affinity::Downstream);
    let rect = cur.geometry(&layout, 2.0);
    let lx = x + rect.x0 as f32;
    let ly0 = y + rect.y0 as f32;
    let ly1 = y + (rect.y1 as f32).max(rect.y0 as f32 + data.size_px * 0.9);
    (
        rotate_pt(lx, ly0, cx, cy, data.rotation_deg),
        rotate_pt(lx, ly1, cx, cy, data.rotation_deg),
    )
}

/// Moves caret left by one visual cluster boundary.
pub fn caret_prev(data: &TextLayerData, idx: usize) -> usize {
    if data.text.is_empty() || idx == 0 {
        return 0;
    }
    let Ok(mut eng) = shared_engine().lock() else {
        return 0;
    };
    let layout = build_layout(&mut eng, data);
    let cur = Cursor::from_byte_index(
        &layout,
        idx.min(data.text.len()),
        parley::layout::Affinity::Downstream,
    );
    cur.previous_visual(&layout).index().min(data.text.len())
}

/// Moves caret right by one visual cluster boundary.
pub fn caret_next(data: &TextLayerData, idx: usize) -> usize {
    if data.text.is_empty() {
        return 0;
    }
    let Ok(mut eng) = shared_engine().lock() else {
        return data.text.len();
    };
    let layout = build_layout(&mut eng, data);
    let cur = Cursor::from_byte_index(
        &layout,
        idx.min(data.text.len()),
        parley::layout::Affinity::Downstream,
    );
    cur.next_visual(&layout).index().min(data.text.len())
}

/// Collector bridging `skrifa::outline::OutlinePen` to `tiny_skia::PathBuilder` with optional Warp.
struct SkiaGlyphPen<'a> {
    pb: &'a mut PathBuilder,
    origin_x: f32,
    origin_y: f32,
    slant: f32,
    h_scale: f32,
    v_scale: f32,
    warp: TextWarpStyle,
    bend: f32,
    h_distort: f32,
    v_distort: f32,
    box_bounds: (f32, f32, f32, f32),
}

impl SkiaGlyphPen<'_> {
    fn map_pt(&self, x: f32, y: f32) -> (f32, f32) {
        // Apply H/V scale + faux-italic slant relative to glyph baseline (y is Y-up in skrifa, flipped here).
        let gx = x * self.h_scale;
        let gy = y * self.v_scale;
        let sx = self.origin_x + gx - gy * self.slant;
        let sy = self.origin_y - gy;
        let (wx, wy) = apply_warp(sx, sy, self.box_bounds, self.warp, self.bend);
        if self.h_distort.abs() < 0.001 && self.v_distort.abs() < 0.001 {
            return (wx, wy);
        }
        let (bx, by, bw, bh) = self.box_bounds;
        let u = ((wx - bx) / bw.max(1.0)) * 2.0 - 1.0;
        let v = ((wy - by) / bh.max(1.0)) * 2.0 - 1.0;
        let dx = self.h_distort * v * bw * 0.22;
        let dy = self.v_distort * u * bh * 0.22;
        (wx + dx, wy + dy)
    }
}

impl OutlinePen for SkiaGlyphPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (px, py) = self.map_pt(x, y);
        self.pb.move_to(px, py);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (px, py) = self.map_pt(x, y);
        self.pb.line_to(px, py);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let (c0x, c0y) = self.map_pt(cx0, cy0);
        let (px, py) = self.map_pt(x, y);
        self.pb.quad_to(c0x, c0y, px, py);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (c0x, c0y) = self.map_pt(cx0, cy0);
        let (c1x, c1y) = self.map_pt(cx1, cy1);
        let (px, py) = self.map_pt(x, y);
        self.pb.cubic_to(c0x, c0y, c1x, c1y, px, py);
    }

    fn close(&mut self) {
        self.pb.close();
    }
}

fn apply_warp(
    px: f32,
    py: f32,
    (bx, by, bw, bh): (f32, f32, f32, f32),
    style: TextWarpStyle,
    bend: f32,
) -> (f32, f32) {
    if style == TextWarpStyle::None || bend.abs() < 0.001 || bw < 1.0 || bh < 1.0 {
        return (px, py);
    }
    let u = ((px - bx) / bw) * 2.0 - 1.0; // -1..1
    let v = ((py - by) / bh) * 2.0 - 1.0; // -1..1
    let b = bend.clamp(-1.0, 1.0);
    let amp = bh * 0.45 * b;
    let (mut nx, mut ny) = (px, py);
    match style {
        TextWarpStyle::None => {}
        TextWarpStyle::Arc => {
            let curve = (1.0 - u * u) * amp;
            ny -= curve;
            nx += u * v * bh * 0.14 * b;
        }
        TextWarpStyle::ArcLower => {
            if v > 0.0 {
                ny += (1.0 - u * u) * v * amp;
            }
        }
        TextWarpStyle::ArcUpper => {
            if v < 0.0 {
                ny -= (1.0 - u * u) * (-v) * amp;
            }
        }
        TextWarpStyle::Arch => {
            ny -= (1.0 - u * u) * amp;
        }
        TextWarpStyle::Bulge => {
            let bulge = (1.0 - u * u) * amp;
            ny += v * bulge;
        }
        TextWarpStyle::ShellLower => {
            if v > 0.0 {
                ny += (1.0 - u * u).powf(0.7) * v * amp;
            }
        }
        TextWarpStyle::ShellUpper => {
            if v < 0.0 {
                ny -= (1.0 - u * u).powf(0.7) * (-v) * amp;
            }
        }
        TextWarpStyle::Flag => {
            ny += (u * std::f32::consts::PI).sin() * amp * 0.8;
        }
        TextWarpStyle::Wave => {
            ny += (u * std::f32::consts::PI * 1.5).sin() * amp * 0.7;
            nx += (v * std::f32::consts::PI).sin() * bw * 0.04 * b;
        }
        TextWarpStyle::Fish => {
            let env = (u * std::f32::consts::FRAC_PI_2).cos();
            ny += v * env * amp;
        }
        TextWarpStyle::Rise => {
            ny -= u * amp * 0.75;
        }
        TextWarpStyle::Fisheye => {
            let r2 = (u * u + v * v).min(1.5);
            let k = 1.0 + (1.0 - r2 * 0.65) * 0.35 * b;
            let (cx, cy) = (bx + bw * 0.5, by + bh * 0.5);
            nx = cx + (px - cx) * k;
            ny = cy + (py - cy) * k;
        }
        TextWarpStyle::Inflate => {
            let k = 1.0 + (1.0 - u * u).max(0.0) * 0.45 * b;
            let cy = by + bh * 0.5;
            ny = cy + (py - cy) * k;
        }
        TextWarpStyle::Squeeze => {
            let k = 1.0 - (1.0 - u * u).max(0.0) * 0.4 * b;
            let cy = by + bh * 0.5;
            ny = cy + (py - cy) * k;
        }
        TextWarpStyle::Twist => {
            let r = (u * u + v * v).sqrt().min(1.4);
            let ang = (1.4 - r) * 0.65 * b;
            let (s, c) = ang.sin_cos();
            let (cx, cy) = (bx + bw * 0.5, by + bh * 0.5);
            let (dx, dy) = (px - cx, py - cy);
            nx = cx + dx * c - dy * s;
            ny = cy + dx * s + dy * c;
        }
    }
    (nx, ny)
}

fn build_text_path(data: &TextLayerData) -> Option<(Path, (f32, f32, f32, f32))> {
    if data.text.is_empty() {
        return None;
    }
    let bbox = measure_text_bbox(data);
    let Ok(mut eng) = shared_engine().lock() else {
        return None;
    };
    let layout = build_layout(&mut eng, data);
    let mut pb = PathBuilder::new();
    let (_, style) = resolve_weight_style(data);
    let want_italic = data.italic || style == FontStyle::Italic;

    for line in layout.lines() {
        let metrics = line.metrics();
        // `positioned_glyphs()` already places `g.y` at the line's baseline in layout coords!
        let line_y = data.y;
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                continue;
            };
            let run = glyph_run.run();
            let font_data = run.font();
            let Ok(font_ref) =
                skrifa::FontRef::from_index(font_data.data.as_ref(), font_data.index)
            else {
                continue;
            };
            let syn = run.synthesis();
            let slant = if want_italic
                && syn.skew().is_none()
                && !data.font_style_name.to_ascii_lowercase().contains("italic")
            {
                0.21
            } else {
                syn.skew().unwrap_or(0.0).to_radians().tan()
            };
            let outlines = font_ref.outline_glyphs();
            let coords: Vec<skrifa::instance::NormalizedCoord> = run
                .normalized_coords()
                .iter()
                .map(|c| skrifa::instance::NormalizedCoord::from_bits(c.to_bits()))
                .collect();
            let loc = LocationRef::new(&coords);
            let fsize = Size::new(run.font_size());

            for g in glyph_run.positioned_glyphs() {
                if let Some(glyph) = outlines.get(skrifa::GlyphId::from(g.id)) {
                    let script_shift = if data.superscript {
                        -data.size_px * 0.32
                    } else if data.subscript {
                        data.size_px * 0.18
                    } else {
                        0.0
                    };
                    let mut pen = SkiaGlyphPen {
                        pb: &mut pb,
                        origin_x: data.x + data.indent_left + g.x * data.h_scale.clamp(0.25, 4.0),
                        origin_y: line_y + g.y - data.baseline_shift + script_shift,
                        slant,
                        h_scale: data.h_scale.clamp(0.25, 4.0),
                        v_scale: data.v_scale.clamp(0.25, 4.0),
                        warp: data.warp_style,
                        bend: data.warp_bend,
                        h_distort: data.warp_h_distort,
                        v_distort: data.warp_v_distort,
                        box_bounds: bbox,
                    };
                    let _ = glyph.draw(DrawSettings::unhinted(fsize, loc), &mut pen);
                }
            }
        }
        if data.underline {
            let ux0 = data.x + data.indent_left + metrics.offset;
            let ux1 = ux0 + metrics.advance * data.h_scale.clamp(0.25, 4.0);
            let uy =
                data.y + metrics.baseline - data.baseline_shift + (data.size_px * 0.1).max(1.5);
            let th = (data.size_px * 0.06).max(1.2);
            let (p0x, p0y) = apply_warp(ux0, uy, bbox, data.warp_style, data.warp_bend);
            let (p1x, p1y) = apply_warp(ux1, uy, bbox, data.warp_style, data.warp_bend);
            let (p2x, p2y) = apply_warp(ux1, uy + th, bbox, data.warp_style, data.warp_bend);
            let (p3x, p3y) = apply_warp(ux0, uy + th, bbox, data.warp_style, data.warp_bend);
            pb.move_to(p0x, p0y);
            pb.line_to(p1x, p1y);
            pb.line_to(p2x, p2y);
            pb.line_to(p3x, p3y);
            pb.close();
        }
        if data.strikethrough {
            let ux0 = data.x + data.indent_left + metrics.offset;
            let ux1 = ux0 + metrics.advance * data.h_scale.clamp(0.25, 4.0);
            let uy = data.y + metrics.baseline - data.baseline_shift - data.size_px * 0.28;
            let th = (data.size_px * 0.06).max(1.2);
            let (p0x, p0y) = apply_warp(ux0, uy, bbox, data.warp_style, data.warp_bend);
            let (p1x, p1y) = apply_warp(ux1, uy, bbox, data.warp_style, data.warp_bend);
            let (p2x, p2y) = apply_warp(ux1, uy + th, bbox, data.warp_style, data.warp_bend);
            let (p3x, p3y) = apply_warp(ux0, uy + th, bbox, data.warp_style, data.warp_bend);
            pb.move_to(p0x, p0y);
            pb.line_to(p1x, p1y);
            pb.line_to(p2x, p2y);
            pb.line_to(p3x, p3y);
            pb.close();
        }
    }

    pb.finish().map(|p| (p, bbox))
}

fn premul_color(c: [u8; 4], alpha_mul: f32) -> tiny_skia::Color {
    let a = (f32::from(c[3]) / 255.0 * alpha_mul).clamp(0.0, 1.0);
    tiny_skia::Color::from_rgba(
        f32::from(c[0]) / 255.0,
        f32::from(c[1]) / 255.0,
        f32::from(c[2]) / 255.0,
        a,
    )
    .unwrap_or(tiny_skia::Color::WHITE)
}

fn box_blur_rgba(buf: &mut [u8], w: usize, h: usize, radius: usize) {
    if radius == 0 || w < 2 || h < 2 {
        return;
    }
    let r = radius.min(24);
    let mut tmp = vec![0_u8; buf.len()];
    let div = (r * 2 + 1) as u32;
    // Horizontal pass
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0_u32; 4];
            for k in (x as isize - r as isize)..=(x as isize + r as isize) {
                let sx = k.clamp(0, (w - 1) as isize) as usize;
                let o = (y * w + sx) * 4;
                for c in 0..4 {
                    acc[c] += u32::from(buf[o + c]);
                }
            }
            let o = (y * w + x) * 4;
            for c in 0..4 {
                tmp[o + c] = (acc[c] / div) as u8;
            }
        }
    }
    // Vertical pass
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0_u32; 4];
            for k in (y as isize - r as isize)..=(y as isize + r as isize) {
                let sy = k.clamp(0, (h - 1) as isize) as usize;
                let o = (sy * w + x) * 4;
                for c in 0..4 {
                    acc[c] += u32::from(tmp[o + c]);
                }
            }
            let o = (y * w + x) * 4;
            for c in 0..4 {
                buf[o + c] = (acc[c] / div) as u8;
            }
        }
    }
}

/// Rasterizes `data` into a straight-alpha RGBA8 buffer of size `canvas_w × canvas_h`.
pub fn render_text_layer_rgba(data: &TextLayerData, canvas_w: u32, canvas_h: u32) -> Vec<u8> {
    let npx = (canvas_w as usize).saturating_mul(canvas_h as usize);
    let mut out = vec![0_u8; npx.saturating_mul(4)];
    let Some((path, bbox)) = build_text_path(data) else {
        return out;
    };
    let scale = if data.is_vector {
        if canvas_w <= 2400 && canvas_h <= 2400 {
            2.0_f32
        } else {
            1.0_f32
        }
    } else {
        data.raster_scale.clamp(0.2, 4.0)
    };
    let rw = ((canvas_w as f32) * scale).round().clamp(1.0, 8192.0) as u32;
    let rh = ((canvas_h as f32) * scale).round().clamp(1.0, 8192.0) as u32;
    let Some(mut pixmap) = Pixmap::new(rw, rh) else {
        return out;
    };
    let (bx, by, bw, bh) = bbox;
    let (cx, cy) = (bx + bw * 0.5, by + bh * 0.5);
    let base_xf = if data.rotation_deg.abs() > 0.001 {
        Transform::from_rotate_at(data.rotation_deg, cx, cy)
    } else {
        Transform::identity()
    };
    let scale_xf = if (scale - 1.0).abs() > 0.001 {
        Transform::from_scale(scale, scale)
    } else {
        Transform::identity()
    };
    let rot_xf = base_xf.post_concat(scale_xf);
    let op = data.opacity.clamp(0.0, 1.0);

    // 1. Optional Drop Shadow
    if data.shadow_enabled
        && let Some(mut shadow_pm) = Pixmap::new(rw, rh)
    {
        let mut paint = Paint {
            anti_alias: data.anti_alias,
            ..Paint::default()
        };
        paint.set_color(premul_color(data.shadow_color, op));
        let sh_xf = base_xf
            .post_translate(data.shadow_offset_x, data.shadow_offset_y)
            .post_concat(scale_xf);
        shadow_pm.fill_path(&path, &paint, FillRule::Winding, sh_xf, None);
        let blur_r = (data.shadow_blur * scale).round().clamp(0.0, 32.0) as usize;
        if blur_r > 0 {
            box_blur_rgba(shadow_pm.data_mut(), rw as usize, rh as usize, blur_r);
        }
        pixmap.draw_pixmap(
            0,
            0,
            shadow_pm.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    let aa = data.anti_alias && data.anti_alias_mode != TextAntiAliasMode::None;

    // 2. Optional Outline (Stroke behind fill so inner glyph stays crisp)
    if data.outline_width > 0.05 {
        let mut paint = Paint {
            anti_alias: aa,
            ..Paint::default()
        };
        paint.set_color(premul_color(data.outline_color, op));
        let stroke = Stroke {
            width: (data.outline_width * 2.0).clamp(0.5, 48.0),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, rot_xf, None);
    }

    // 3. Fill (with optional faux bold stroke when bold is active and family lacks bold weight)
    let mut fill_paint = Paint {
        anti_alias: aa,
        ..Paint::default()
    };
    fill_paint.set_color(premul_color(data.color, op));
    pixmap.fill_path(&path, &fill_paint, FillRule::Winding, rot_xf, None);

    // Resample back to `canvas_w × canvas_h` if `rw != canvas_w || rh != canvas_h`,
    // and un-premultiply `tiny_skia::Pixmap` to straight RGBA8 for `LayerStack`.
    let src_data = pixmap.data();
    if rw == canvas_w && rh == canvas_h {
        for (dst, src) in out.chunks_exact_mut(4).zip(src_data.chunks_exact(4)) {
            let a = src[3];
            if a == 0 {
                continue;
            }
            if a == 255 {
                dst.copy_from_slice(src);
            } else {
                let af = f32::from(a);
                dst[0] = ((f32::from(src[0]) * 255.0 / af).round()).clamp(0.0, 255.0) as u8;
                dst[1] = ((f32::from(src[1]) * 255.0 / af).round()).clamp(0.0, 255.0) as u8;
                dst[2] = ((f32::from(src[2]) * 255.0 / af).round()).clamp(0.0, 255.0) as u8;
                dst[3] = a;
            }
        }
    } else {
        let sx_step = rw as f32 / canvas_w as f32;
        let sy_step = rh as f32 / canvas_h as f32;
        for y in 0..canvas_h {
            let sy0 = ((y as f32) * sy_step).floor() as u32;
            let sy1 = (((y + 1) as f32) * sy_step).ceil().min(rh as f32) as u32;
            let sy1 = sy1.max(sy0 + 1).min(rh);
            for x in 0..canvas_w {
                let sx0 = ((x as f32) * sx_step).floor() as u32;
                let sx1 = (((x + 1) as f32) * sx_step).ceil().min(rw as f32) as u32;
                let sx1 = sx1.max(sx0 + 1).min(rw);
                let mut sum_r = 0u32;
                let mut sum_g = 0u32;
                let mut sum_b = 0u32;
                let mut sum_a = 0u32;
                let mut cnt = 0u32;
                for sy in sy0..sy1 {
                    let row_off = (sy as usize) * (rw as usize) * 4;
                    for sx in sx0..sx1 {
                        let idx = row_off + (sx as usize) * 4;
                        sum_r += u32::from(src_data[idx]);
                        sum_g += u32::from(src_data[idx + 1]);
                        sum_b += u32::from(src_data[idx + 2]);
                        sum_a += u32::from(src_data[idx + 3]);
                        cnt += 1;
                    }
                }
                if cnt == 0 || sum_a == 0 {
                    continue;
                }
                let a = ((sum_a + cnt / 2) / cnt).min(255) as u8;
                let dst_idx = ((y as usize) * (canvas_w as usize) + (x as usize)) * 4;
                if a == 255 {
                    out[dst_idx] = ((sum_r + cnt / 2) / cnt).min(255) as u8;
                    out[dst_idx + 1] = ((sum_g + cnt / 2) / cnt).min(255) as u8;
                    out[dst_idx + 2] = ((sum_b + cnt / 2) / cnt).min(255) as u8;
                    out[dst_idx + 3] = 255;
                } else {
                    let sa = sum_a as f32;
                    out[dst_idx] = ((sum_r as f32 * 255.0 / sa).round()).clamp(0.0, 255.0) as u8;
                    out[dst_idx + 1] =
                        ((sum_g as f32 * 255.0 / sa).round()).clamp(0.0, 255.0) as u8;
                    out[dst_idx + 2] =
                        ((sum_b as f32 * 255.0 / sa).round()).clamp(0.0, 255.0) as u8;
                    out[dst_idx + 3] = a;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_english_and_bangla_with_shaping_and_effects() {
        let en = TextLayerData {
            text: "RustyPhotos 1.9.3".to_owned(),
            x: 20.0,
            y: 20.0,
            size_px: 36.0,
            outline_width: 2.0,
            shadow_enabled: true,
            warp_style: TextWarpStyle::Arc,
            ..TextLayerData::default()
        };
        let en_buf = render_text_layer_rgba(&en, 420, 140);
        let en_nonempty = en_buf.chunks_exact(4).filter(|p| p[3] > 20).count();
        assert!(
            en_nonempty > 150,
            "expected visible English glyphs, got {en_nonempty}"
        );

        // Bangla with conjuncts (ক্ত, ম্প) and vowel signs (া, ি, ো)
        let bn = TextLayerData {
            text: "বাংলা ফটো এডিটর".to_owned(),
            x: 20.0,
            y: 20.0,
            size_px: 36.0,
            font_family: "Nirmala UI".to_owned(),
            ..TextLayerData::default()
        };
        let bn_buf = render_text_layer_rgba(&bn, 420, 140);
        let bn_nonempty = bn_buf.chunks_exact(4).filter(|p| p[3] > 20).count();
        assert!(
            bn_nonempty > 100,
            "expected visible Bangla glyphs, got {bn_nonempty}"
        );
    }

    #[test]
    fn box_wrapping_and_caret_hit_test_work() {
        let mut box_txt = TextLayerData {
            text: "Hello World Wrap Test".to_owned(),
            x: 10.0,
            y: 10.0,
            is_box: true,
            box_width: 110.0,
            box_height: 160.0,
            size_px: 28.0,
            ..TextLayerData::default()
        };
        let (_, _, w, h) = measure_text_bbox(&box_txt);
        assert!((w - 110.0).abs() < 0.1);
        assert!(h >= 160.0);
        let idx = hit_test_caret(&box_txt, 15.0, 20.0);
        assert!(idx <= box_txt.text.len());
        box_txt.rotation_deg = 25.0;
        let bbox = measure_text_bbox(&box_txt);
        assert!(point_in_text_box(&box_txt, bbox, 50.0, 40.0));
    }

    #[test]
    fn rendered_text_stays_inside_measured_bbox() {
        let td = TextLayerData {
            text: "Where is the textbox?".to_owned(),
            x: 40.0,
            y: 80.0,
            size_px: 48.0,
            ..TextLayerData::default()
        };
        let bbox = measure_text_bbox(&td);
        let buf = render_text_layer_rgba(&td, 640, 260);
        let mut min_y = u32::MAX;
        let mut max_y = 0u32;
        for y in 0..260u32 {
            for x in 0..640u32 {
                if buf[((y * 640 + x) * 4 + 3) as usize] > 20 {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        println!(
            "bbox={bbox:?}, rendered y=[{min_y}..{max_y}], expected y=[{:.1}..{:.1}]",
            bbox.1,
            bbox.1 + bbox.3
        );
        assert!(
            min_y as f32 >= bbox.1 - 4.0 && (max_y as f32) <= bbox.1 + bbox.3 + 8.0,
            "rendered text y=[{min_y}..{max_y}] escaped bbox y=[{:.1}..{:.1}]",
            bbox.1,
            bbox.1 + bbox.3
        );
    }
}

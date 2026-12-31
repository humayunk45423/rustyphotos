//! Full interactive layer compositor, 27 blend modes, 19 Photoshop/Illustrator tool engines,
//! live overlays (marching ants, Quick Mask, crop grid, Pen Bézier, Count pins),
//! command-based undo/redo history, `.rpx` bundles, SVG/PDF export, and read-only PSD inspector.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_lossless,
    clippy::many_single_char_names,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::doc_markdown,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::needless_range_loop,
    clippy::manual_midpoint,
    clippy::chunks_exact_to_as_chunks,
    clippy::manual_range_contains,
    clippy::index_refutable_slice,
    clippy::too_many_arguments,
    clippy::float_cmp,
    clippy::suboptimal_flops,
    clippy::uninlined_format_args,
    clippy::redundant_else,
    clippy::match_same_arms,
    clippy::items_after_statements,
    clippy::struct_excessive_bools,
    clippy::unused_self,
    clippy::trivially_copy_pass_by_ref,
    clippy::map_unwrap_or
)]
#![cfg_attr(
    test,
    allow(clippy::expect_used, clippy::unwrap_used, clippy::useless_vec)
)]

use std::collections::VecDeque;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use image::{DynamicImage, ImageBuffer, ImageFormat as ImgFmt, Rgba};
use rayon::prelude::*;
use rustyphotos_contracts::BlendMode;
use serde::{Deserialize, Serialize};

use crate::error::{CodecError, Result};

/// All 27 blend mode names in stable UI order (matching `rustyphotos_contracts::BlendMode`).
pub const BLEND_MODE_NAMES: &[&str] = &[
    "Normal",
    "Dissolve",
    "Darken",
    "Multiply",
    "Color Burn",
    "Linear Burn",
    "Darker Color",
    "Lighten",
    "Screen",
    "Color Dodge",
    "Linear Dodge",
    "Lighter Color",
    "Overlay",
    "Soft Light",
    "Hard Light",
    "Vivid Light",
    "Linear Light",
    "Pin Light",
    "Hard Mix",
    "Difference",
    "Exclusion",
    "Subtract",
    "Divide",
    "Hue",
    "Saturation",
    "Color",
    "Luminosity",
];

/// Converts a UI dropdown index (`0..=26`) to [`BlendMode`].
pub fn blend_mode_from_index(idx: i32) -> BlendMode {
    match idx {
        1 => BlendMode::Dissolve,
        2 => BlendMode::Darken,
        3 => BlendMode::Multiply,
        4 => BlendMode::ColorBurn,
        5 => BlendMode::LinearBurn,
        6 => BlendMode::DarkerColor,
        7 => BlendMode::Lighten,
        8 => BlendMode::Screen,
        9 => BlendMode::ColorDodge,
        10 => BlendMode::LinearDodge,
        11 => BlendMode::LighterColor,
        12 => BlendMode::Overlay,
        13 => BlendMode::SoftLight,
        14 => BlendMode::HardLight,
        15 => BlendMode::VividLight,
        16 => BlendMode::LinearLight,
        17 => BlendMode::PinLight,
        18 => BlendMode::HardMix,
        19 => BlendMode::Difference,
        20 => BlendMode::Exclusion,
        21 => BlendMode::Subtract,
        22 => BlendMode::Divide,
        23 => BlendMode::Hue,
        24 => BlendMode::Saturation,
        25 => BlendMode::Color,
        26 => BlendMode::Luminosity,
        _ => BlendMode::Normal,
    }
}

/// Converts a [`BlendMode`] to its UI index (`0..=26`).
pub fn blend_mode_to_index(mode: BlendMode) -> i32 {
    match mode {
        BlendMode::Normal => 0,
        BlendMode::Dissolve => 1,
        BlendMode::Darken => 2,
        BlendMode::Multiply => 3,
        BlendMode::ColorBurn => 4,
        BlendMode::LinearBurn => 5,
        BlendMode::DarkerColor => 6,
        BlendMode::Lighten => 7,
        BlendMode::Screen => 8,
        BlendMode::ColorDodge => 9,
        BlendMode::LinearDodge => 10,
        BlendMode::LighterColor => 11,
        BlendMode::Overlay => 12,
        BlendMode::SoftLight => 13,
        BlendMode::HardLight => 14,
        BlendMode::VividLight => 15,
        BlendMode::LinearLight => 16,
        BlendMode::PinLight => 17,
        BlendMode::HardMix => 18,
        BlendMode::Difference => 19,
        BlendMode::Exclusion => 20,
        BlendMode::Subtract => 21,
        BlendMode::Divide => 22,
        BlendMode::Hue => 23,
        BlendMode::Saturation => 24,
        BlendMode::Color => 25,
        BlendMode::Luminosity => 26,
    }
}

#[inline]
fn blend_channel(b: f32, s: f32, mode: BlendMode) -> f32 {
    match mode {
        BlendMode::Darken => b.min(s),
        BlendMode::Multiply => b * s,
        BlendMode::ColorBurn => {
            if s <= 0.0001 {
                0.0
            } else {
                (1.0 - (1.0 - b) / s).clamp(0.0, 1.0)
            }
        }
        BlendMode::LinearBurn => (b + s - 1.0).clamp(0.0, 1.0),
        BlendMode::Lighten => b.max(s),
        BlendMode::Screen => 1.0 - (1.0 - b) * (1.0 - s),
        BlendMode::ColorDodge => {
            if s >= 0.9999 {
                1.0
            } else {
                (b / (1.0 - s)).clamp(0.0, 1.0)
            }
        }
        BlendMode::LinearDodge => (b + s).clamp(0.0, 1.0),
        BlendMode::Overlay => {
            if b <= 0.5 {
                2.0 * b * s
            } else {
                1.0 - 2.0 * (1.0 - b) * (1.0 - s)
            }
        }
        BlendMode::SoftLight => {
            if s <= 0.5 {
                b - (1.0 - 2.0 * s) * b * (1.0 - b)
            } else {
                let d = if b <= 0.25 {
                    ((16.0 * b - 12.0) * b + 4.0) * b
                } else {
                    b.sqrt()
                };
                b + (2.0 * s - 1.0) * (d - b)
            }
        }
        BlendMode::HardLight => {
            if s <= 0.5 {
                2.0 * b * s
            } else {
                1.0 - 2.0 * (1.0 - b) * (1.0 - s)
            }
        }
        BlendMode::VividLight => {
            if s <= 0.5 {
                (1.0 - (1.0 - b) / (2.0 * s).max(0.0001)).clamp(0.0, 1.0)
            } else {
                (b / (2.0 * (1.0 - s)).max(0.0001)).clamp(0.0, 1.0)
            }
        }
        BlendMode::LinearLight => (b + 2.0 * s - 1.0).clamp(0.0, 1.0),
        BlendMode::PinLight => {
            if s <= 0.5 {
                b.min(2.0 * s)
            } else {
                b.max(2.0 * s - 1.0)
            }
        }
        BlendMode::HardMix => {
            if b + s >= 1.0 {
                1.0
            } else {
                0.0
            }
        }
        BlendMode::Difference => (b - s).abs(),
        BlendMode::Exclusion => b + s - 2.0 * b * s,
        BlendMode::Subtract => (b - s).clamp(0.0, 1.0),
        BlendMode::Divide => {
            if s <= 0.0001 {
                1.0
            } else {
                (b / s).clamp(0.0, 1.0)
            }
        }
        _ => s,
    }
}

#[inline]
fn lum(r: f32, g: f32, b: f32) -> f32 {
    0.3 * r + 0.59 * g + 0.11 * b
}

#[inline]
fn clip_color(mut r: f32, mut g: f32, mut b: f32) -> (f32, f32, f32) {
    let l = lum(r, g, b);
    let n = r.min(g.min(b));
    let x = r.max(g.max(b));
    if n < 0.0 {
        let d = (l - n).max(0.0001);
        r = l + (r - l) * l / d;
        g = l + (g - l) * l / d;
        b = l + (b - l) * l / d;
    }
    if x > 1.0 {
        let d = (x - l).max(0.0001);
        r = l + (r - l) * (1.0 - l) / d;
        g = l + (g - l) * (1.0 - l) / d;
        b = l + (b - l) * (1.0 - l) / d;
    }
    (r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0))
}

#[inline]
fn set_lum(r: f32, g: f32, b: f32, target: f32) -> (f32, f32, f32) {
    let d = target - lum(r, g, b);
    clip_color(r + d, g + d, b + d)
}

#[inline]
fn sat(r: f32, g: f32, b: f32) -> f32 {
    r.max(g.max(b)) - r.min(g.min(b))
}

fn set_sat(r: f32, g: f32, b: f32, target: f32) -> (f32, f32, f32) {
    let mut c = [r, g, b];
    let mut idx = [0_usize, 1, 2];
    idx.sort_by(|&i, &j| c[i].partial_cmp(&c[j]).unwrap_or(std::cmp::Ordering::Equal));
    let (lo, mid, hi) = (idx[0], idx[1], idx[2]);
    if c[hi] > c[lo] {
        c[mid] = ((c[mid] - c[lo]) * target) / (c[hi] - c[lo]);
        c[hi] = target;
    } else {
        c[mid] = 0.0;
        c[hi] = 0.0;
    }
    c[lo] = 0.0;
    (c[0], c[1], c[2])
}

/// Blends source RGB onto backdrop RGB using any of the 27 [`BlendMode`]s.
pub fn blend_rgb(
    base: (f32, f32, f32),
    src: (f32, f32, f32),
    mode: BlendMode,
    seed: usize,
) -> (f32, f32, f32) {
    match mode {
        BlendMode::Normal => src,
        BlendMode::Dissolve => {
            if (seed.wrapping_mul(2_654_435_761) & 0xFF) < 192 {
                src
            } else {
                base
            }
        }
        BlendMode::DarkerColor => {
            if lum(src.0, src.1, src.2) < lum(base.0, base.1, base.2) {
                src
            } else {
                base
            }
        }
        BlendMode::LighterColor => {
            if lum(src.0, src.1, src.2) > lum(base.0, base.1, base.2) {
                src
            } else {
                base
            }
        }
        BlendMode::Hue => {
            let (r, g, b) = set_sat(src.0, src.1, src.2, sat(base.0, base.1, base.2));
            set_lum(r, g, b, lum(base.0, base.1, base.2))
        }
        BlendMode::Saturation => {
            let (r, g, b) = set_sat(base.0, base.1, base.2, sat(src.0, src.1, src.2));
            set_lum(r, g, b, lum(base.0, base.1, base.2))
        }
        BlendMode::Color => set_lum(src.0, src.1, src.2, lum(base.0, base.1, base.2)),
        BlendMode::Luminosity => set_lum(base.0, base.1, base.2, lum(src.0, src.1, src.2)),
        other => (
            blend_channel(base.0, src.0, other),
            blend_channel(base.1, src.1, other),
            blend_channel(base.2, src.2, other),
        ),
    }
}

/// Optional vector shape metadata attached to a shape layer (for Pathfinder & SVG export).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ShapeKind {
    /// Axis-aligned rectangle.
    Rect,
    /// Rounded rectangle with corner radius.
    RoundedRect {
        /// Corner radius in pixels.
        radius: f32,
    },
    /// Circle or ellipse.
    Ellipse,
    /// Isosceles triangle.
    Triangle,
    /// Regular N-sided polygon.
    Polygon {
        /// Number of polygon sides.
        sides: u32,
    },
    /// Star polygon.
    Star {
        /// Number of star points.
        points: u32,
    },
    /// Straight line segment.
    Line,
}

/// Pathfinder boolean operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathfinderOp {
    /// Combine both shapes (A ∪ B).
    Union,
    /// Subtract second shape from first (A \ B).
    Subtract,
    /// Keep only overlap (A ∩ B).
    Intersect,
    /// Keep non-overlapping regions (A ⊕ B).
    Exclude,
}

/// Overlay geometry passed when rendering interactive editor preview.
#[derive(Debug, Clone, Default)]
pub struct CanvasOverlay<'a> {
    /// Classic Photoshop Quick Mask red rubylith mode (`Q`).
    pub quick_mask: bool,
    /// Live drag rectangle `(x0, y0, x1, y1)` for Marquee / Shape / Crop preview.
    pub drag_rect: Option<(u32, u32, u32, u32)>,
    /// Live line segment `(x0, y0, x1, y1)` for Gradient / Ruler / Line preview.
    pub drag_line: Option<(u32, u32, u32, u32)>,
    /// Live Pen tool anchor points (draws anchors + segments).
    pub pen_points: &'a [(f32, f32)],
    /// Live Lasso freehand contour (razor-thin 1px hairline, ZERO dots — matches Photoshop!).
    pub lasso_points: &'a [(f32, f32)],
    /// Live Count tool marker points.
    pub count_marks: &'a [(u32, u32)],
    /// Crop frame with rule-of-thirds guides.
    pub crop_frame: Option<(u32, u32, u32, u32)>,
    /// Clone stamp source indicator `(sx, sy)`.
    pub clone_source: Option<(u32, u32)>,
    /// Live Photoshop brush ring cursor `(cx, cy, radius_px)`.
    pub brush_cursor: Option<(f32, f32, f32)>,
    /// Active text layer bounding box `[TL, TR, BR, BL]` in document space.
    pub text_box_corners: Option<[(f32, f32); 4]>,
    /// Active text layer rotation handle stem `(top_mid, rot_knob)`.
    pub text_rot_handle: Option<((f32, f32), (f32, f32))>,
    /// Active text layer blinking caret segment `((x0, y0), (x1, y1))`.
    pub text_caret: Option<((f32, f32), (f32, f32))>,
}

/// Masked pixel patch copied or cut from a Marquee / Lasso / Magic Wand selection
/// (supports exact Photoshop `Ctrl+C`, `Ctrl+X`, `Ctrl+V`, and `Ctrl+Shift+V` Paste in Place!).
#[derive(Debug, Clone)]
pub struct SelectionClipboard {
    /// Patch width in pixels.
    pub width: u32,
    /// Patch height in pixels.
    pub height: u32,
    /// Original left pixel coordinate on source canvas (for Paste in Place).
    pub origin_x: u32,
    /// Original top pixel coordinate on source canvas (for Paste in Place).
    pub origin_y: u32,
    /// Tightly packed RGBA8 pixels (`width * height * 4`).
    pub rgba: Vec<u8>,
}

/// A single non-destructive layer inside a [`LayerStack`].
#[derive(Debug, Clone)]
pub struct Layer {
    /// Unique layer ID.
    pub id: u64,
    /// User-visible layer name.
    pub name: String,
    /// Visibility toggle.
    pub visible: bool,
    /// Opacity (`0.0..=1.0`).
    pub opacity: f32,
    /// Active blend mode.
    pub blend_mode: BlendMode,
    /// Optional locked flag.
    pub locked: bool,
    /// Tightly packed RGBA8 pixel buffer (`width * height * 4`).
    pub rgba: Vec<u8>,
    /// Optional single-channel raster mask (`width * height`, `255` = visible).
    pub mask: Option<Vec<u8>>,
    /// Vector shape metadata (for SVG export).
    pub shape_meta: Option<(ShapeKind, [u8; 3])>,
    /// Optional SVG path string (for Pen vector layers).
    pub svg_path: Option<String>,
    /// Cumulative layer pixel offset relative to original canvas (Move tool `V` / `A`).
    pub offset_x: i32,
    /// Cumulative layer pixel offset relative to original canvas (Move tool `V` / `A`).
    pub offset_y: i32,
    /// Per-layer untouched pixel snapshot for **History Brush (`Y`)** (never leaks another layer's image!).
    pub original_rgba: Option<Vec<u8>>,
    /// Editable vector/shaped text model when this layer is a Type Layer (persisted in `.rpx`).
    pub text_data: Option<crate::text_engine::TextLayerData>,
    /// Copy-on-write 64×64 RGBA tile cache for low-memory undo snapshots.
    pub(crate) tile_cache: Vec<Arc<Vec<u8>>>,
}

const UNDO_TILE_SIZE: u32 = 64;

fn tile_grid_dims(w: u32, h: u32) -> (u32, u32) {
    (
        w.div_ceil(UNDO_TILE_SIZE).max(1),
        h.div_ceil(UNDO_TILE_SIZE).max(1),
    )
}

fn tile_rect(w: u32, h: u32, tx: u32, ty: u32) -> (u32, u32, u32, u32) {
    let x0 = (tx * UNDO_TILE_SIZE).min(w);
    let y0 = (ty * UNDO_TILE_SIZE).min(h);
    let x1 = ((tx + 1) * UNDO_TILE_SIZE).min(w);
    let y1 = ((ty + 1) * UNDO_TILE_SIZE).min(h);
    (x0, y0, x1 - x0, y1 - y0)
}

fn extract_tile(rgba: &[u8], w: u32, h: u32, tx: u32, ty: u32) -> Vec<u8> {
    let (x0, y0, tw, th) = tile_rect(w, h, tx, ty);
    let row_bytes = (tw as usize) * 4;
    let mut out = vec![0_u8; row_bytes * (th as usize)];
    let stride = (w as usize) * 4;
    for r in 0..th as usize {
        let src = (y0 as usize + r) * stride + (x0 as usize) * 4;
        let dst = r * row_bytes;
        if src + row_bytes <= rgba.len() {
            out[dst..dst + row_bytes].copy_from_slice(&rgba[src..src + row_bytes]);
        }
    }
    out
}

fn tile_matches(rgba: &[u8], w: u32, h: u32, tx: u32, ty: u32, tile: &[u8]) -> bool {
    let (x0, y0, tw, th) = tile_rect(w, h, tx, ty);
    let row_bytes = (tw as usize) * 4;
    if tile.len() != row_bytes * (th as usize) {
        return false;
    }
    let stride = (w as usize) * 4;
    for r in 0..th as usize {
        let src = (y0 as usize + r) * stride + (x0 as usize) * 4;
        let dst = r * row_bytes;
        if src + row_bytes > rgba.len() || rgba[src..src + row_bytes] != tile[dst..dst + row_bytes]
        {
            return false;
        }
    }
    true
}

fn write_tile(rgba: &mut [u8], w: u32, h: u32, tx: u32, ty: u32, tile: &[u8]) {
    let (x0, y0, tw, th) = tile_rect(w, h, tx, ty);
    let row_bytes = (tw as usize) * 4;
    if tile.len() != row_bytes * (th as usize) {
        return;
    }
    let stride = (w as usize) * 4;
    for r in 0..th as usize {
        let dst = (y0 as usize + r) * stride + (x0 as usize) * 4;
        let src = r * row_bytes;
        if dst + row_bytes <= rgba.len() {
            rgba[dst..dst + row_bytes].copy_from_slice(&tile[src..src + row_bytes]);
        }
    }
}

fn sync_layer_tiles(layer: &mut Layer, w: u32, h: u32) -> Vec<Arc<Vec<u8>>> {
    let (nx, ny) = tile_grid_dims(w, h);
    let total = (nx as usize) * (ny as usize);
    if layer.tile_cache.len() == total {
        for ty in 0..ny {
            for tx in 0..nx {
                let idx = (ty * nx + tx) as usize;
                if !tile_matches(&layer.rgba, w, h, tx, ty, &layer.tile_cache[idx]) {
                    layer.tile_cache[idx] = Arc::new(extract_tile(&layer.rgba, w, h, tx, ty));
                }
            }
        }
    } else {
        layer.tile_cache.clear();
        layer.tile_cache.reserve(total);
        for ty in 0..ny {
            for tx in 0..nx {
                layer
                    .tile_cache
                    .push(Arc::new(extract_tile(&layer.rgba, w, h, tx, ty)));
            }
        }
    }
    layer.tile_cache.clone()
}

/// Undo/Redo history snapshot entry (tile-based copy-on-write for fast low-memory history).
#[derive(Debug, Clone)]
pub struct HistoryEntry {
    /// Short operation label shown in History panel.
    pub label: String,
    /// Canvas width at snapshot time.
    pub width: u32,
    /// Canvas height at snapshot time.
    pub height: u32,
    /// Active layer index at snapshot time.
    pub layer_idx: usize,
    /// Full layers snapshot for structural ops (crop, add/delete/reorder/flatten).
    pub full_layers: Option<Vec<Layer>>,
    /// Copy-on-write 64×64 tile snapshot for single-layer pixel edits.
    pub single_tiles: Vec<Arc<Vec<u8>>>,
    /// Fast single-layer offset backup when geometry didn't change.
    pub single_offset: (i32, i32),
}

/// Interactive Photoshop/Illustrator-grade document stack.
pub struct LayerStack {
    /// Canvas width in pixels.
    pub width: u32,
    /// Canvas height in pixels.
    pub height: u32,
    /// Bottom-to-top ordered layers.
    pub layers: Vec<Layer>,
    /// Currently selected layer index.
    pub active_index: usize,
    /// Optional single-channel selection mask (`width * height`, `0..=255`).
    pub selection: Option<Vec<u8>>,
    /// Untouched original image snapshot for **History Brush (`Y`)**.
    pub original_rgba: Vec<u8>,
    /// Foreground RGBA color.
    pub fg_color: [u8; 4],
    /// Background RGBA color.
    pub bg_color: [u8; 4],
    /// True if generative/inpaint tool was used on this document (`AI disclosure`).
    pub used_ai_or_inpaint: bool,
    /// Next unique layer id.
    next_id: u64,
    /// Command undo stack.
    undo_stack: VecDeque<HistoryEntry>,
    /// Command redo stack.
    redo_stack: VecDeque<HistoryEntry>,
    /// Per-stroke coverage buffer for Photoshop-accurate Opacity + Flow (never accumulates past Opacity).
    stroke_cov: Option<StrokeCoverage>,
}

#[derive(Default)]
struct StrokeCoverage {
    layer_idx: usize,
    base_tiles: HashMap<u32, Vec<u8>>,
    cov_tiles: HashMap<u32, Vec<f32>>,
}

const MAX_UNDO_STEPS: usize = 24;

/// How a new selection combines with an existing selection mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionOp {
    /// Replace any previous selection.
    Replace = 0,
    /// Union with the previous selection (`Shift`).
    Add = 1,
    /// Subtract from the previous selection (`Ctrl` / `Alt`).
    Subtract = 2,
    /// Intersect with the previous selection.
    Intersect = 3,
}

impl SelectionOp {
    /// Converts a UI mode index (`0..=3`) into a `SelectionOp`.
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Add,
            2 => Self::Subtract,
            3 => Self::Intersect,
            _ => Self::Replace,
        }
    }
}

impl LayerStack {
    /// Creates a new stack initialized from a single `Background` image layer.
    pub fn from_background(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        let orig = rgba.clone();
        let base = Layer {
            id: 1,
            name: "Background".to_owned(),
            visible: true,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            locked: false,
            rgba,
            mask: None,
            shape_meta: None,
            svg_path: None,
            offset_x: 0,
            offset_y: 0,
            original_rgba: Some(orig.clone()),
            text_data: None,
            tile_cache: Vec::new(),
        };
        Self {
            width,
            height,
            layers: vec![base],
            active_index: 0,
            selection: None,
            original_rgba: orig,
            fg_color: [242, 107, 33, 255],
            bg_color: [255, 255, 255, 255],
            used_ai_or_inpaint: false,
            next_id: 2,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            stroke_cov: None,
        }
    }

    /// Adds a transparent raster layer above the active layer and selects it (no undo push).
    fn add_layer_raw(&mut self, name: &str) -> usize {
        let len = (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(4);
        let layer = Layer {
            id: self.next_id,
            name: name.to_owned(),
            visible: true,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            locked: false,
            rgba: vec![0_u8; len],
            mask: None,
            shape_meta: None,
            svg_path: None,
            offset_x: 0,
            offset_y: 0,
            original_rgba: None,
            text_data: None,
            tile_cache: Vec::new(),
        };
        self.next_id += 1;
        let insert_at = (self.active_index + 1).min(self.layers.len());
        self.layers.insert(insert_at, layer);
        self.active_index = insert_at;
        insert_at
    }

    /// Adds a transparent raster layer above the active layer and selects it (undoable).
    pub fn add_layer(&mut self, name: &str) -> usize {
        self.push_full_undo(&format!("Add Layer: {name}"));
        self.add_layer_raw(name)
    }

    /// Duplicates the active layer cleanly (undoable).
    pub fn duplicate_active_layer(&mut self) -> Option<usize> {
        let src = self.layers.get(self.active_index)?.clone();
        self.push_full_undo("Duplicate Layer");
        let copy = Layer {
            id: self.next_id,
            name: format!("{} Copy", src.name),
            ..src
        };
        self.next_id += 1;
        let idx = self.active_index + 1;
        self.layers.insert(idx, copy);
        self.active_index = idx;
        Some(idx)
    }

    /// Flattens all visible layers into one `Background` layer (undoable).
    pub fn flatten_layers(&mut self) {
        self.push_full_undo("Flatten Image");
        let comp = self.composite_rgba();
        let orig = comp.clone();
        self.layers = vec![Layer {
            id: self.next_id,
            name: "Background".to_owned(),
            visible: true,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            locked: false,
            rgba: comp,
            mask: None,
            shape_meta: None,
            svg_path: None,
            offset_x: 0,
            offset_y: 0,
            original_rgba: Some(orig.clone()),
            text_data: None,
            tile_cache: Vec::new(),
        }];
        self.original_rgba = orig;
        self.next_id += 1;
        self.active_index = 0;
    }

    /// Removes the active layer (never removes the last remaining or locked layer).
    pub fn delete_active_layer(&mut self) -> bool {
        if self.layers.len() <= 1
            || self.active_index >= self.layers.len()
            || self.layers[self.active_index].locked
        {
            return false;
        }
        self.push_full_undo("Delete Layer");
        self.layers.remove(self.active_index);
        if self.active_index >= self.layers.len() {
            self.active_index = self.layers.len() - 1;
        }
        true
    }

    /// Moves active layer up (`+1`) or down (`-1`) (undoable).
    pub fn move_active_layer(&mut self, delta: i32) -> bool {
        let target = i32::try_from(self.active_index).unwrap_or(0) + delta;
        if target < 0 || target >= i32::try_from(self.layers.len()).unwrap_or(0) {
            return false;
        }
        let Ok(t) = usize::try_from(target) else {
            return false;
        };
        if t == self.active_index {
            return false;
        }
        self.push_full_undo("Reorder Layer");
        self.layers.swap(self.active_index, t);
        self.active_index = t;
        true
    }

    /// Moves layer at stack index `from` to stack index `to` (drag-and-drop reorder, undoable).
    pub fn reorder_layer(&mut self, from: usize, to: usize) -> bool {
        let len = self.layers.len();
        if from >= len || to >= len || from == to {
            return false;
        }
        self.push_full_undo("Reorder Layer");
        let layer = self.layers.remove(from);
        self.layers.insert(to, layer);
        self.active_index = to;
        true
    }

    /// Toggles the lock flag on layer `idx`, returning the new lock state.
    pub fn toggle_layer_lock(&mut self, idx: usize) -> Option<bool> {
        let l = self.layers.get_mut(idx)?;
        l.locked = !l.locked;
        Some(l.locked)
    }

    /// Records a fast tile-based copy-on-write snapshot before painting/retouching.
    pub fn push_undo(&mut self, label: &str) {
        let (w, h, idx) = (self.width, self.height, self.active_index);
        if let Some(layer) = self.layers.get_mut(idx) {
            let offset = (layer.offset_x, layer.offset_y);
            let tiles = sync_layer_tiles(layer, w, h);
            if self.undo_stack.len() >= MAX_UNDO_STEPS {
                self.undo_stack.pop_front();
            }
            self.undo_stack.push_back(HistoryEntry {
                label: label.to_owned(),
                width: w,
                height: h,
                layer_idx: idx,
                full_layers: None,
                single_tiles: tiles,
                single_offset: offset,
            });
            self.redo_stack.clear();
        }
    }

    /// Records a full-document snapshot before structural ops (crop, flatten, pathfinder, delete layer).
    pub fn push_full_undo(&mut self, label: &str) {
        if self.undo_stack.len() >= MAX_UNDO_STEPS {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(HistoryEntry {
            label: label.to_owned(),
            width: self.width,
            height: self.height,
            layer_idx: self.active_index,
            full_layers: Some(self.layers.clone()),
            single_tiles: Vec::new(),
            single_offset: (0, 0),
        });
        self.redo_stack.clear();
    }

    /// Reverts the last recorded edit.
    pub fn undo(&mut self) -> Option<String> {
        let entry = self.undo_stack.pop_back()?;
        let label = entry.label.clone();
        if let Some(saved_layers) = entry.full_layers {
            let cur = HistoryEntry {
                label: entry.label,
                width: self.width,
                height: self.height,
                layer_idx: self.active_index,
                full_layers: Some(std::mem::replace(&mut self.layers, saved_layers)),
                single_tiles: Vec::new(),
                single_offset: (0, 0),
            };
            self.width = entry.width;
            self.height = entry.height;
            self.active_index = entry.layer_idx.min(self.layers.len().saturating_sub(1));
            self.selection = None;
            self.redo_stack.push_back(cur);
        } else {
            let (w, h) = (self.width, self.height);
            let layer = self.layers.get_mut(entry.layer_idx)?;
            let prev_tiles = sync_layer_tiles(layer, w, h);
            let prev_offset = (layer.offset_x, layer.offset_y);
            let (nx, ny) = tile_grid_dims(w, h);
            if entry.single_tiles.len() == (nx as usize) * (ny as usize) {
                for ty in 0..ny {
                    for tx in 0..nx {
                        let t = (ty * nx + tx) as usize;
                        if !Arc::ptr_eq(&prev_tiles[t], &entry.single_tiles[t]) {
                            write_tile(&mut layer.rgba, w, h, tx, ty, &entry.single_tiles[t]);
                        }
                    }
                }
                layer.tile_cache.clone_from(&entry.single_tiles);
            }
            layer.offset_x = entry.single_offset.0;
            layer.offset_y = entry.single_offset.1;
            self.redo_stack.push_back(HistoryEntry {
                label: entry.label,
                width: w,
                height: h,
                layer_idx: entry.layer_idx,
                full_layers: None,
                single_tiles: prev_tiles,
                single_offset: prev_offset,
            });
            self.active_index = entry.layer_idx;
        }
        Some(label)
    }

    /// Re-applies the last undone edit.
    pub fn redo(&mut self) -> Option<String> {
        let entry = self.redo_stack.pop_back()?;
        let label = entry.label.clone();
        if let Some(saved_layers) = entry.full_layers {
            let cur = HistoryEntry {
                label: entry.label,
                width: self.width,
                height: self.height,
                layer_idx: self.active_index,
                full_layers: Some(std::mem::replace(&mut self.layers, saved_layers)),
                single_tiles: Vec::new(),
                single_offset: (0, 0),
            };
            self.width = entry.width;
            self.height = entry.height;
            self.active_index = entry.layer_idx.min(self.layers.len().saturating_sub(1));
            self.selection = None;
            self.undo_stack.push_back(cur);
        } else {
            let (w, h) = (self.width, self.height);
            let layer = self.layers.get_mut(entry.layer_idx)?;
            let prev_tiles = sync_layer_tiles(layer, w, h);
            let prev_offset = (layer.offset_x, layer.offset_y);
            let (nx, ny) = tile_grid_dims(w, h);
            if entry.single_tiles.len() == (nx as usize) * (ny as usize) {
                for ty in 0..ny {
                    for tx in 0..nx {
                        let t = (ty * nx + tx) as usize;
                        if !Arc::ptr_eq(&prev_tiles[t], &entry.single_tiles[t]) {
                            write_tile(&mut layer.rgba, w, h, tx, ty, &entry.single_tiles[t]);
                        }
                    }
                }
                layer.tile_cache.clone_from(&entry.single_tiles);
            }
            layer.offset_x = entry.single_offset.0;
            layer.offset_y = entry.single_offset.1;
            self.undo_stack.push_back(HistoryEntry {
                label: entry.label,
                width: w,
                height: h,
                layer_idx: entry.layer_idx,
                full_layers: None,
                single_tiles: prev_tiles,
                single_offset: prev_offset,
            });
            self.active_index = entry.layer_idx;
        }
        Some(label)
    }

    /// Approximate unique heap bytes retained by the undo/redo stacks (copy-on-write aware).
    pub fn undo_memory_bytes(&self) -> usize {
        let mut seen_ptrs: HashSet<usize> = HashSet::new();
        let mut total = 0usize;
        for entry in self.undo_stack.iter().chain(self.redo_stack.iter()) {
            total += entry.single_tiles.capacity() * std::mem::size_of::<Arc<Vec<u8>>>();
            for tile in &entry.single_tiles {
                let ptr = Arc::as_ptr(tile) as usize;
                if seen_ptrs.insert(ptr) {
                    total += tile.len();
                }
            }
            if let Some(fl) = &entry.full_layers {
                for l in fl {
                    total += l.rgba.len();
                }
            }
        }
        total
    }

    /// History labels from oldest to newest.
    pub fn history_labels(&self) -> Vec<String> {
        self.undo_stack.iter().map(|e| e.label.clone()).collect()
    }

    /// Returns whether undo is available.
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }
    /// Returns whether redo is available.
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Flattens all visible layers using exact 27 blend modes, opacities, and masks in parallel.
    pub fn composite_rgba(&self) -> Vec<u8> {
        self.composite_rgba_filtered(true)
    }

    fn composite_rgba_filtered(&self, include_vector_text: bool) -> Vec<u8> {
        let npx = (self.width as usize).saturating_mul(self.height as usize);
        let mut out = vec![0_u8; npx.saturating_mul(4)];
        let mut first = true;
        for layer in &self.layers {
            if !layer.visible || layer.opacity <= 0.001 || layer.rgba.len() != out.len() {
                continue;
            }
            if !include_vector_text && layer.text_data.as_ref().is_some_and(|td| td.is_vector) {
                continue;
            }
            // Fast path: a plain bottom layer over an empty canvas is a straight copy.
            if std::mem::take(&mut first)
                && layer.mask.is_none()
                && layer.opacity >= 0.999
                && layer.blend_mode == BlendMode::Normal
            {
                out.copy_from_slice(&layer.rgba);
                out.par_chunks_exact_mut(4).for_each(|p| {
                    if p[3] == 0 {
                        p.fill(0);
                    }
                });
                continue;
            }
            let op = layer.opacity.clamp(0.0, 1.0);
            let mode = layer.blend_mode;
            let mask_ref = layer.mask.as_deref();
            out.par_chunks_exact_mut(4)
                .enumerate()
                .for_each(|(i, dst)| {
                    let s_off = i * 4;
                    let mask_mul = mask_ref
                        .and_then(|m| m.get(i))
                        .map_or(1.0, |&v| f32::from(v) / 255.0);
                    let sa = (f32::from(layer.rgba[s_off + 3]) / 255.0) * op * mask_mul;
                    if sa <= 0.001 {
                        return;
                    }
                    let ba = f32::from(dst[3]) / 255.0;
                    let br = f32::from(dst[0]) / 255.0;
                    let bg = f32::from(dst[1]) / 255.0;
                    let bb = f32::from(dst[2]) / 255.0;
                    let sr = f32::from(layer.rgba[s_off]) / 255.0;
                    let sg = f32::from(layer.rgba[s_off + 1]) / 255.0;
                    let sb = f32::from(layer.rgba[s_off + 2]) / 255.0;
                    let (bl_r, bl_g, bl_b) = blend_rgb((br, bg, bb), (sr, sg, sb), mode, i);
                    let out_a = sa + ba * (1.0 - sa);
                    if out_a <= 0.0001 {
                        return;
                    }
                    let cr = (sa * (1.0 - ba) * sr + sa * ba * bl_r + ba * (1.0 - sa) * br) / out_a;
                    let cg = (sa * (1.0 - ba) * sg + sa * ba * bl_g + ba * (1.0 - sa) * bg) / out_a;
                    let cb = (sa * (1.0 - ba) * sb + sa * ba * bl_b + ba * (1.0 - sa) * bb) / out_a;
                    dst[0] = clamp_u8(cr * 255.0);
                    dst[1] = clamp_u8(cg * 255.0);
                    dst[2] = clamp_u8(cb * 255.0);
                    dst[3] = clamp_u8(out_a * 255.0);
                });
        }
        out
    }

    /// Renders composite image PLUS interactive editor overlays (marching ants, Quick Mask,
    /// crop rule-of-thirds frame, drag boxes, Pen anchors, Count pins, Clone source crosshair).
    pub fn composite_with_overlays(&self, ov: &CanvasOverlay<'_>) -> Vec<u8> {
        let out = self.composite_rgba_filtered(true);
        self.apply_overlays_to(out, ov)
    }

    /// Renders a display-optimized composite where any `is_vector` text layer is rasterized
    /// directly at `min_vector_edge` resolution (up to 4× on small images) so vector edges
    /// stay razor-sharp on screen regardless of background photo resolution.
    pub fn composite_display_with_overlays(
        &self,
        ov: &CanvasOverlay<'_>,
        min_vector_edge: u32,
    ) -> (u32, u32, Vec<u8>) {
        let max_dim = self.width.max(self.height);
        let has_vector = self.layers.iter().any(|l| {
            l.visible
                && l.opacity > 0.001
                && l.text_data
                    .as_ref()
                    .is_some_and(|td| td.is_vector && !td.text.is_empty())
        });
        if !has_vector || max_dim == 0 || max_dim >= min_vector_edge {
            return (self.width, self.height, self.composite_with_overlays(ov));
        }

        let disp_scale = (min_vector_edge as f32 / max_dim as f32).clamp(1.0, 4.0);
        let dw = ((self.width as f32) * disp_scale).round().max(1.0) as u32;
        let dh = ((self.height as f32) * disp_scale).round().max(1.0) as u32;

        let base_lo = self.apply_overlays_to(self.composite_rgba_filtered(false), ov);
        let (sw, sh) = (self.width as usize, self.height as usize);
        let (dw_u, dh_u) = (dw as usize, dh as usize);
        let mut out = vec![0_u8; dw_u * dh_u * 4];
        out.par_chunks_exact_mut(dw_u * 4)
            .enumerate()
            .for_each(|(dy, row)| {
                let fy = ((dy as f32 + 0.5) / disp_scale - 0.5)
                    .clamp(0.0, (sh.saturating_sub(1)) as f32);
                let y0 = fy.floor() as usize;
                let y1 = (y0 + 1).min(sh.saturating_sub(1));
                let wy = fy - y0 as f32;
                for dx in 0..dw_u {
                    let fx = ((dx as f32 + 0.5) / disp_scale - 0.5)
                        .clamp(0.0, (sw.saturating_sub(1)) as f32);
                    let x0 = fx.floor() as usize;
                    let x1 = (x0 + 1).min(sw.saturating_sub(1));
                    let wx = fx - x0 as f32;
                    let i00 = (y0 * sw + x0) * 4;
                    let i10 = (y0 * sw + x1) * 4;
                    let i01 = (y1 * sw + x0) * 4;
                    let i11 = (y1 * sw + x1) * 4;
                    let o = dx * 4;
                    for c in 0..4 {
                        let v0 = f32::from(base_lo[i00 + c]) * (1.0 - wx)
                            + f32::from(base_lo[i10 + c]) * wx;
                        let v1 = f32::from(base_lo[i01 + c]) * (1.0 - wx)
                            + f32::from(base_lo[i11 + c]) * wx;
                        row[o + c] = clamp_u8(v0 * (1.0 - wy) + v1 * wy);
                    }
                }
            });

        for layer in &self.layers {
            if !layer.visible || layer.opacity <= 0.001 {
                continue;
            }
            let Some(td) = &layer.text_data else { continue };
            if !td.is_vector || td.text.is_empty() {
                continue;
            }
            let mut scaled = td.clone();
            scaled.x *= disp_scale;
            scaled.y *= disp_scale;
            scaled.box_width *= disp_scale;
            scaled.box_height *= disp_scale;
            scaled.size_px *= disp_scale;
            scaled.outline_width *= disp_scale;
            scaled.shadow_blur *= disp_scale;
            scaled.shadow_offset_x *= disp_scale;
            scaled.shadow_offset_y *= disp_scale;
            scaled.indent_left *= disp_scale;
            scaled.para_spacing *= disp_scale;
            scaled.baseline_shift *= disp_scale;

            let text_rgba = crate::text_engine::render_text_layer_rgba(&scaled, dw, dh);
            let op = layer.opacity.clamp(0.0, 1.0);
            let mode = layer.blend_mode;
            out.par_chunks_exact_mut(4)
                .enumerate()
                .for_each(|(i, dst)| {
                    let s_off = i * 4;
                    let sa = (f32::from(text_rgba[s_off + 3]) / 255.0) * op;
                    if sa <= 0.001 {
                        return;
                    }
                    let ba = f32::from(dst[3]) / 255.0;
                    let br = f32::from(dst[0]) / 255.0;
                    let bg = f32::from(dst[1]) / 255.0;
                    let bb = f32::from(dst[2]) / 255.0;
                    let sr = f32::from(text_rgba[s_off]) / 255.0;
                    let sg = f32::from(text_rgba[s_off + 1]) / 255.0;
                    let sb = f32::from(text_rgba[s_off + 2]) / 255.0;
                    let (bl_r, bl_g, bl_b) = blend_rgb((br, bg, bb), (sr, sg, sb), mode, i);
                    let out_a = sa + ba * (1.0 - sa);
                    if out_a <= 0.0001 {
                        return;
                    }
                    let cr = (sa * (1.0 - ba) * sr + sa * ba * bl_r + ba * (1.0 - sa) * br) / out_a;
                    let cg = (sa * (1.0 - ba) * sg + sa * ba * bl_g + ba * (1.0 - sa) * bg) / out_a;
                    let cb = (sa * (1.0 - ba) * sb + sa * ba * bl_b + ba * (1.0 - sa) * bb) / out_a;
                    dst[0] = clamp_u8(cr * 255.0);
                    dst[1] = clamp_u8(cg * 255.0);
                    dst[2] = clamp_u8(cb * 255.0);
                    dst[3] = clamp_u8(out_a * 255.0);
                });
        }
        (dw, dh, out)
    }

    /// Exports the live Lasso polyline as alternating `(even_white, odd_black)` document-space
    /// SVG path strings so the UI draws a razor-sharp 1px dual-contrast contour at any zoom.
    pub fn lasso_dashed_svg(points: &[(f32, f32)], seg_len_doc: f32) -> (String, String) {
        use std::fmt::Write;
        if points.len() < 2 {
            return (String::new(), String::new());
        }
        let step = seg_len_doc.max(0.5);
        let mut even = String::with_capacity(points.len() * 16);
        let mut odd = String::with_capacity(points.len() * 16);
        let mut dist_acc = 0.0_f32;
        for pair in points.windows(2) {
            let (x0, y0) = pair[0];
            let (x1, y1) = pair[1];
            let len = (x1 - x0).hypot(y1 - y0);
            if len < 0.001 {
                continue;
            }
            let (dx, dy) = ((x1 - x0) / len, (y1 - y0) / len);
            let mut walked = 0.0_f32;
            while walked < len - 0.001 {
                let seg_idx = (dist_acc / step).floor() as usize;
                let rem_in_dash = ((seg_idx + 1) as f32) * step - dist_acc;
                let take = rem_in_dash.max(0.25).min(len - walked);
                let sx = x0 + dx * walked;
                let sy = y0 + dy * walked;
                let ex = x0 + dx * (walked + take);
                let ey = y0 + dy * (walked + take);
                let target = if seg_idx.is_multiple_of(2) {
                    &mut even
                } else {
                    &mut odd
                };
                let _ = write!(target, "M {sx:.1} {sy:.1} L {ex:.1} {ey:.1} ");
                walked += take;
                dist_acc += take;
            }
        }
        (even, odd)
    }

    /// Extracts crisp boundary edges of `self.selection` as alternating `(white_svg, black_svg)`
    /// SVG path strings in document space, animated cleanly by `phase`.
    /// Horizontal/vertical runs within the same dash parity are merged for speed even at 24 MP.
    pub fn selection_marching_ants_svg(
        &self,
        dash_len_doc: usize,
        phase: usize,
    ) -> (String, String) {
        use std::fmt::Write;
        let Some(sel) = &self.selection else {
            return (String::new(), String::new());
        };
        let (w, h) = (self.width as usize, self.height as usize);
        if w == 0 || h == 0 || sel.len() != w * h {
            return (String::new(), String::new());
        }
        let d = dash_len_doc.max(1);
        let mut even = String::new();
        let mut odd = String::new();
        // Horizontal boundary edges along y = 0..=h
        for y in 0..=h {
            let mut x = 0;
            while x < w {
                let above = y > 0 && sel[(y - 1) * w + x] >= 128;
                let below = y < h && sel[y * w + x] >= 128;
                if above == below {
                    x += 1;
                } else {
                    let parity = ((x + y + phase) / d) & 1;
                    let x0 = x;
                    x += 1;
                    while x < w {
                        let a2 = y > 0 && sel[(y - 1) * w + x] >= 128;
                        let b2 = y < h && sel[y * w + x] >= 128;
                        if a2 == b2 || (((x + y + phase) / d) & 1) != parity {
                            break;
                        }
                        x += 1;
                    }
                    let dst = if parity == 0 { &mut even } else { &mut odd };
                    let _ = write!(dst, "M {x0} {y} L {x} {y} ");
                }
            }
        }
        // Vertical boundary edges along x = 0..=w
        for x in 0..=w {
            let mut y = 0;
            while y < h {
                let left = x > 0 && sel[y * w + (x - 1)] >= 128;
                let right = x < w && sel[y * w + x] >= 128;
                if left == right {
                    y += 1;
                } else {
                    let parity = ((x + y + phase) / d) & 1;
                    let y0 = y;
                    y += 1;
                    while y < h {
                        let l2 = x > 0 && sel[y * w + (x - 1)] >= 128;
                        let r2 = x < w && sel[y * w + x] >= 128;
                        if l2 == r2 || (((x + y + phase) / d) & 1) != parity {
                            break;
                        }
                        y += 1;
                    }
                    let dst = if parity == 0 { &mut even } else { &mut odd };
                    let _ = write!(dst, "M {x} {y0} L {x} {y} ");
                }
            }
        }
        (even, odd)
    }

    /// True if an active selection mask is present on this stack.
    pub fn has_selection(&self) -> bool {
        self.selection
            .as_ref()
            .is_some_and(|s| s.iter().any(|&v| v >= 128))
    }

    fn apply_overlays_to(&self, mut out: Vec<u8>, ov: &CanvasOverlay<'_>) -> Vec<u8> {
        let (w, h) = (self.width as usize, self.height as usize);
        if w == 0 || h == 0 {
            return out;
        }
        // Selection Quick Mask red rubylith (marching ants are rendered as razor-sharp screen-space GPU vectors!)
        if ov.quick_mask
            && let Some(sel) = &self.selection
            && sel.len() == w * h
        {
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    if sel[i] < 128 {
                        let o = i * 4;
                        out[o] = clamp_u8(f32::from(out[o]) * 0.55 + 235.0 * 0.45);
                        out[o + 1] = clamp_u8(f32::from(out[o + 1]) * 0.55 + 30.0 * 0.45);
                        out[o + 2] = clamp_u8(f32::from(out[o + 2]) * 0.55 + 45.0 * 0.45);
                        out[o + 3] = 255;
                    }
                }
            }
        }
        // Live crop overlay with rule-of-thirds grid
        if let Some((cx0, cy0, cx1, cy1)) = ov.crop_frame {
            let (x0, x1) = (cx0.min(cx1).min(self.width), cx0.max(cx1).min(self.width));
            let (y0, y1) = (cy0.min(cy1).min(self.height), cy0.max(cy1).min(self.height));
            for y in 0..h {
                for x in 0..w {
                    let (xu, yu) = (x as u32, y as u32);
                    let o = (y * w + x) * 4;
                    if xu < x0 || xu > x1 || yu < y0 || yu > y1 {
                        out[o] /= 3;
                        out[o + 1] /= 3;
                        out[o + 2] /= 3;
                    } else {
                        let cw = x1.saturating_sub(x0).max(1);
                        let ch = y1.saturating_sub(y0).max(1);
                        let border = xu <= x0 + 1 || xu + 1 >= x1 || yu <= y0 + 1 || yu + 1 >= y1;
                        let third_x = (xu == x0 + cw / 3) || (xu == x0 + (cw * 2) / 3);
                        let third_y = (yu == y0 + ch / 3) || (yu == y0 + (ch * 2) / 3);
                        if border {
                            out[o] = 242;
                            out[o + 1] = 107;
                            out[o + 2] = 33;
                            out[o + 3] = 255;
                        } else if third_x || third_y {
                            out[o] = clamp_u8(f32::from(out[o]) * 0.5 + 127.0);
                            out[o + 1] = clamp_u8(f32::from(out[o + 1]) * 0.5 + 127.0);
                            out[o + 2] = clamp_u8(f32::from(out[o + 2]) * 0.5 + 127.0);
                        }
                    }
                }
            }
        }
        // Live drag box (Marquee / Shape)
        if let Some((dx0, dy0, dx1, dy1)) = ov.drag_rect {
            draw_rect_outline(
                &mut out,
                self.width,
                self.height,
                dx0,
                dy0,
                dx1,
                dy1,
                [242, 107, 33, 255],
            );
        }
        // Live drag line (Gradient / Ruler / Line)
        if let Some((lx0, ly0, lx1, ly1)) = ov.drag_line {
            draw_line(
                &mut out,
                self.width,
                self.height,
                lx0 as f32,
                ly0 as f32,
                lx1 as f32,
                ly1 as f32,
                [76, 194, 255, 255],
                2,
            );
        }
        // Live Lasso contour is rendered as razor-sharp screen-space GPU vectors in Slint (never jagged!).
        // Live Pen path anchors & segments
        if !ov.pen_points.is_empty() {
            for pair in ov.pen_points.windows(2) {
                draw_line(
                    &mut out,
                    self.width,
                    self.height,
                    pair[0].0,
                    pair[0].1,
                    pair[1].0,
                    pair[1].1,
                    [76, 194, 255, 255],
                    2,
                );
            }
            for &(px, py) in ov.pen_points {
                draw_filled_circle(
                    &mut out,
                    self.width,
                    self.height,
                    px,
                    py,
                    5.0,
                    [255, 255, 255, 255],
                );
                draw_filled_circle(
                    &mut out,
                    self.width,
                    self.height,
                    px,
                    py,
                    3.0,
                    [0, 120, 212, 255],
                );
            }
        }
        // Clone stamp source crosshair
        if let Some((sx, sy)) = ov.clone_source {
            draw_line(
                &mut out,
                self.width,
                self.height,
                sx.saturating_sub(10) as f32,
                sy as f32,
                sx.saturating_add(10) as f32,
                sy as f32,
                [52, 211, 153, 255],
                2,
            );
            draw_line(
                &mut out,
                self.width,
                self.height,
                sx as f32,
                sy.saturating_sub(10) as f32,
                sx as f32,
                sy.saturating_add(10) as f32,
                [52, 211, 153, 255],
                2,
            );
        }
        // Count pins
        for &(mx, my) in ov.count_marks {
            draw_filled_circle(
                &mut out,
                self.width,
                self.height,
                mx as f32,
                my as f32,
                7.0,
                [242, 107, 33, 255],
            );
            draw_filled_circle(
                &mut out,
                self.width,
                self.height,
                mx as f32,
                my as f32,
                3.0,
                [255, 255, 255, 255],
            );
        }
        // Live Photoshop dual-contrast Brush Size ring cursor
        if let Some((bx, by, br)) = ov.brush_cursor {
            draw_circle_outline(
                &mut out,
                self.width,
                self.height,
                bx,
                by,
                br.max(3.0),
                [255, 255, 255, 255],
            );
            draw_circle_outline(
                &mut out,
                self.width,
                self.height,
                bx,
                by,
                (br + 1.2).max(4.2),
                [15, 15, 18, 255],
            );
        }
        // Active editable Text Layer bounding box, 8 resize handles, rotation knob & caret
        if let Some([tl, tr, br, bl]) = ov.text_box_corners {
            let box_col = [56, 189, 248, 255];
            draw_line(
                &mut out,
                self.width,
                self.height,
                tl.0,
                tl.1,
                tr.0,
                tr.1,
                box_col,
                2,
            );
            draw_line(
                &mut out,
                self.width,
                self.height,
                tr.0,
                tr.1,
                br.0,
                br.1,
                box_col,
                2,
            );
            draw_line(
                &mut out,
                self.width,
                self.height,
                br.0,
                br.1,
                bl.0,
                bl.1,
                box_col,
                2,
            );
            draw_line(
                &mut out,
                self.width,
                self.height,
                bl.0,
                bl.1,
                tl.0,
                tl.1,
                box_col,
                2,
            );
            let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
            let handles = [
                tl,
                mid(tl, tr),
                tr,
                mid(tr, br),
                br,
                mid(br, bl),
                bl,
                mid(bl, tl),
            ];
            for (hx, hy) in handles {
                draw_filled_circle(
                    &mut out,
                    self.width,
                    self.height,
                    hx,
                    hy,
                    5.0,
                    [255, 255, 255, 255],
                );
                draw_filled_circle(
                    &mut out,
                    self.width,
                    self.height,
                    hx,
                    hy,
                    3.0,
                    [242, 107, 33, 255],
                );
            }
        }
        if let Some(((rx0, ry0), (rx1, ry1))) = ov.text_rot_handle {
            draw_line(
                &mut out,
                self.width,
                self.height,
                rx0,
                ry0,
                rx1,
                ry1,
                [56, 189, 248, 255],
                2,
            );
            draw_filled_circle(
                &mut out,
                self.width,
                self.height,
                rx1,
                ry1,
                6.0,
                [255, 255, 255, 255],
            );
            draw_filled_circle(
                &mut out,
                self.width,
                self.height,
                rx1,
                ry1,
                4.0,
                [56, 189, 248, 255],
            );
        }
        if let Some(((cx0, cy0), (cx1, cy1))) = ov.text_caret {
            draw_line(
                &mut out,
                self.width,
                self.height,
                cx0,
                cy0,
                cx1,
                cy1,
                [255, 255, 255, 255],
                3,
            );
            draw_line(
                &mut out,
                self.width,
                self.height,
                cx0,
                cy0,
                cx1,
                cy1,
                [15, 15, 20, 255],
                1,
            );
        }
        out
    }

    /// Samples composite RGB at `(x, y)` (Eyedropper tool `I`).
    pub fn sample_color(&self, x: u32, y: u32) -> [u8; 4] {
        let comp = self.composite_rgba();
        if x >= self.width || y >= self.height {
            return self.fg_color;
        }
        let i = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        if i + 3 < comp.len() {
            [comp[i], comp[i + 1], comp[i + 2], 255]
        } else {
            self.fg_color
        }
    }

    /// Selects the topmost non-transparent layer at `(x, y)` (Path / Move auto-select `A`).
    pub fn pick_layer_at(&mut self, x: u32, y: u32) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        for idx in (0..self.layers.len()).rev() {
            let l = &self.layers[idx];
            if l.visible && i + 3 < l.rgba.len() && l.rgba[i + 3] > 20 {
                self.active_index = idx;
                return Some(idx);
            }
        }
        None
    }

    /// Fills active selection (or entire active layer) with `color` (`Alt+Backspace` / `Ctrl+Backspace`).
    pub fn fill_with_color(&mut self, color: [u8; 4]) {
        let sel = self.selection.clone();
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked {
            return;
        }
        let npx = (self.width as usize).saturating_mul(self.height as usize);
        for i in 0..npx {
            let inside = sel.as_ref().and_then(|s| s.get(i)).copied().unwrap_or(255) >= 128;
            if inside {
                let o = i * 4;
                if o + 3 < layer.rgba.len() {
                    layer.rgba[o..o + 4].copy_from_slice(&color);
                }
            }
        }
    }

    /// Translates the active layer by `(dx, dy)` pixels (Move tool `V` / `A`).
    pub fn translate_active_layer(&mut self, dx: i32, dy: i32) {
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked || (dx == 0 && dy == 0) {
            return;
        }
        layer.offset_x = layer.offset_x.saturating_add(dx);
        layer.offset_y = layer.offset_y.saturating_add(dy);
        if let Some(td) = layer.text_data.as_mut() {
            td.x += dx as f32;
            td.y += dy as f32;
        }
        let (w, h) = (self.width as i32, self.height as i32);
        let src = layer.rgba.clone();
        layer.rgba.fill(0);
        for y in 0..h {
            let ny = y + dy;
            if ny < 0 || ny >= h {
                continue;
            }
            for x in 0..w {
                let nx = x + dx;
                if nx < 0 || nx >= w {
                    continue;
                }
                let so = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
                let doff = ((ny as usize) * (self.width as usize) + (nx as usize)) * 4;
                layer.rgba[doff..doff + 4].copy_from_slice(&src[so..so + 4]);
            }
        }
        // Keep layer mask moving together with layer pixels.
        if let Some(mask) = layer.mask.as_mut() {
            let src_m = mask.clone();
            mask.fill(0);
            for y in 0..h {
                let ny = y + dy;
                if ny < 0 || ny >= h {
                    continue;
                }
                for x in 0..w {
                    let nx = x + dx;
                    if nx < 0 || nx >= w {
                        continue;
                    }
                    let si = (y as usize) * (self.width as usize) + (x as usize);
                    let di = (ny as usize) * (self.width as usize) + (nx as usize);
                    if si < src_m.len() && di < mask.len() {
                        mask[di] = src_m[si];
                    }
                }
            }
        }
    }

    /// Crops ALL layers and original history buffer to `(x0, y0, x1, y1)` (Crop tool `C`).
    pub fn crop_all_layers(&mut self, x0: u32, y0: u32, x1: u32, y1: u32) -> bool {
        let (lx, rx) = (x0.min(x1).min(self.width), x0.max(x1).min(self.width));
        let (ty, by) = (y0.min(y1).min(self.height), y0.max(y1).min(self.height));
        let nw = rx.saturating_sub(lx);
        let nh = by.saturating_sub(ty);
        if nw < 8 || nh < 8 {
            return false;
        }
        self.push_full_undo("Crop");
        let old_w = self.width as usize;
        for layer in &mut self.layers {
            let mut next = vec![0_u8; (nw as usize) * (nh as usize) * 4];
            for y in 0..nh as usize {
                let src_row = ((ty as usize + y) * old_w + lx as usize) * 4;
                let dst_row = y * (nw as usize) * 4;
                let copy_len = (nw as usize) * 4;
                if src_row + copy_len <= layer.rgba.len() {
                    next[dst_row..dst_row + copy_len]
                        .copy_from_slice(&layer.rgba[src_row..src_row + copy_len]);
                }
            }
            layer.rgba = next;
            layer.tile_cache.clear();
            if let Some(td) = &mut layer.text_data {
                td.x -= lx as f32;
                td.y -= ty as f32;
            }
            if let Some(orig) = &layer.original_rgba {
                // Shift source window by (-offset_x, -offset_y) so History Brush stays aligned after crop!
                let mut next_lo = vec![0_u8; (nw as usize) * (nh as usize) * 4];
                for y in 0..nh as usize {
                    let sy = ty as i64 + y as i64 - i64::from(layer.offset_y);
                    if sy < 0 || sy >= self.height as i64 {
                        continue;
                    }
                    for x in 0..nw as usize {
                        let sx = lx as i64 + x as i64 - i64::from(layer.offset_x);
                        if sx < 0 || sx >= self.width as i64 {
                            continue;
                        }
                        let so = (sy as usize * old_w + sx as usize) * 4;
                        let d_off = (y * nw as usize + x) * 4;
                        if so + 4 <= orig.len() && d_off + 4 <= next_lo.len() {
                            next_lo[d_off..d_off + 4].copy_from_slice(&orig[so..so + 4]);
                        }
                    }
                }
                layer.original_rgba = Some(next_lo);
                layer.offset_x = 0;
                layer.offset_y = 0;
            }
            if let Some(mask) = &layer.mask {
                let mut next_m = vec![0_u8; (nw as usize) * (nh as usize)];
                for y in 0..nh as usize {
                    let src_row = (ty as usize + y) * old_w + lx as usize;
                    let dst_row = y * nw as usize;
                    if src_row + nw as usize <= mask.len() {
                        next_m[dst_row..dst_row + nw as usize]
                            .copy_from_slice(&mask[src_row..src_row + nw as usize]);
                    }
                }
                layer.mask = Some(next_m);
            }
        }
        // Keep original_rgba matching cropped dimensions for History Brush
        let mut next_orig = vec![0_u8; (nw as usize) * (nh as usize) * 4];
        for y in 0..nh as usize {
            let src_row = ((ty as usize + y) * old_w + lx as usize) * 4;
            let dst_row = y * (nw as usize) * 4;
            let copy_len = (nw as usize) * 4;
            if src_row + copy_len <= self.original_rgba.len() {
                next_orig[dst_row..dst_row + copy_len]
                    .copy_from_slice(&self.original_rgba[src_row..src_row + copy_len]);
            }
        }
        self.original_rgba = next_orig;
        self.width = nw;
        self.height = nh;
        self.selection = None;
        true
    }

    /// Begins a per-stroke coverage session so overlapping dabs cap cleanly at `opacity`
    /// while `flow` controls gradual buildup within the stroke.
    pub fn begin_stroke(&mut self) {
        self.stroke_cov = Some(StrokeCoverage {
            layer_idx: self.active_index,
            base_tiles: HashMap::new(),
            cov_tiles: HashMap::new(),
        });
    }

    /// Ends the active per-stroke coverage session.
    pub fn end_stroke(&mut self) {
        self.stroke_cov = None;
    }

    /// Interpolated stroke segment helper so fast drags leave ZERO gaps!
    #[allow(clippy::too_many_arguments)]
    pub fn stroke_segment(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        radius: f32,
        hardness: f32,
        opacity: f32,
        color: [u8; 4],
        erase: bool,
        color_replace: bool,
    ) {
        self.stroke_segment_ex(
            x0,
            y0,
            x1,
            y1,
            radius,
            hardness,
            opacity,
            1.0,
            color,
            erase,
            color_replace,
        );
    }

    /// Interpolated stroke segment with separate `opacity` (stroke ceiling) and `flow` (dab buildup).
    #[allow(clippy::too_many_arguments)]
    pub fn stroke_segment_ex(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        radius: f32,
        hardness: f32,
        opacity: f32,
        flow: f32,
        color: [u8; 4],
        erase: bool,
        color_replace: bool,
    ) {
        let dist = (x1 - x0).hypot(y1 - y0);
        let step = (radius * 0.28).max(1.5);
        let steps = (dist / step).ceil().max(1.0) as usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let px = x0 + (x1 - x0) * t;
            let py = y0 + (y1 - y0) * t;
            if color_replace {
                self.color_replace_dab(px, py, radius, hardness, opacity * flow, color);
            } else {
                self.stamp_dab_ex(px, py, radius, hardness, opacity, flow, color, erase);
            }
        }
    }

    /// Stamps a soft/hard brush or eraser dab onto the active layer (respects selection!).
    #[allow(clippy::too_many_arguments)]
    pub fn stamp_dab(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        hardness: f32,
        opacity: f32,
        color: [u8; 4],
        erase: bool,
    ) {
        self.stamp_dab_ex(cx, cy, radius, hardness, opacity, 1.0, color, erase);
    }

    /// Stamps a dab using per-stroke coverage (if `begin_stroke()` is active) with separate
    /// `opacity` and `flow`.
    #[allow(clippy::too_many_arguments)]
    pub fn stamp_dab_ex(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        hardness: f32,
        opacity: f32,
        flow: f32,
        color: [u8; 4],
        erase: bool,
    ) {
        let active_idx = self.active_index;
        let Some(layer) = self.layers.get_mut(active_idx) else {
            return;
        };
        if layer.locked || radius < 0.5 {
            return;
        }
        let (doc_w, doc_h) = (self.width, self.height);
        let (w, h) = (doc_w as i32, doc_h as i32);
        let r_ceil = radius.ceil() as i32;
        let x0 = (cx.floor() as i32 - r_ceil).max(0);
        let x1 = (cx.ceil() as i32 + r_ceil).min(w - 1);
        let y0 = (cy.floor() as i32 - r_ceil).max(0);
        let y1 = (cy.ceil() as i32 + r_ceil).min(h - 1);
        if x0 > x1 || y0 > y1 {
            return;
        }
        let sel = self.selection.as_deref();
        let hard = hardness.clamp(0.0, 0.99);
        let inv_soft = 1.0 / (1.0 - hard);
        let op = opacity.clamp(0.01, 1.0);
        let fl = flow.clamp(0.01, 1.0);
        let r2 = radius * radius;
        let inv_r = 1.0 / radius;
        let color_a = f32::from(color[3]) / 255.0;
        let (cr, cg, cb) = (
            f32::from(color[0]),
            f32::from(color[1]),
            f32::from(color[2]),
        );

        if let Some(cov_sess) = self
            .stroke_cov
            .as_mut()
            .filter(|s| s.layer_idx == active_idx)
        {
            let (nx, _) = tile_grid_dims(doc_w, doc_h);
            let tx0 = (x0 as u32) / UNDO_TILE_SIZE;
            let tx1 = (x1 as u32) / UNDO_TILE_SIZE;
            let ty0 = (y0 as u32) / UNDO_TILE_SIZE;
            let ty1 = (y1 as u32) / UNDO_TILE_SIZE;

            for ty in ty0..=ty1 {
                for tx in tx0..=tx1 {
                    let key = ty * nx + tx;
                    let (rx0, ry0, tw, th) = tile_rect(doc_w, doc_h, tx, ty);
                    let base_tile = cov_sess
                        .base_tiles
                        .entry(key)
                        .or_insert_with(|| extract_tile(&layer.rgba, doc_w, doc_h, tx, ty));
                    let cov_tile = cov_sess
                        .cov_tiles
                        .entry(key)
                        .or_insert_with(|| vec![0.0_f32; (tw * th) as usize]);

                    let lx0 = x0.max(rx0 as i32);
                    let lx1 = x1.min((rx0 + tw) as i32 - 1);
                    let ly0 = y0.max(ry0 as i32);
                    let ly1 = y1.min((ry0 + th) as i32 - 1);

                    for py in ly0..=ly1 {
                        let dy = py as f32 - cy;
                        let dy2 = dy * dy;
                        let row_doc = (py as usize) * (doc_w as usize);
                        let row_tile = (py as u32 - ry0) as usize * (tw as usize);
                        for px in lx0..=lx1 {
                            let dx = px as f32 - cx;
                            let d2 = dx * dx + dy2;
                            if d2 > r2 {
                                continue;
                            }
                            let dist = d2.sqrt() * inv_r;
                            let falloff = if dist <= hard {
                                1.0
                            } else {
                                let t = (dist - hard) * inv_soft;
                                (1.0 - t * t).clamp(0.0, 1.0)
                            };
                            let doc_idx = row_doc + (px as usize);
                            let sel_mul = sel
                                .and_then(|s| s.get(doc_idx))
                                .map_or(1.0, |&v| f32::from(v) / 255.0);
                            let dab_cov = falloff * fl * sel_mul;
                            if dab_cov <= 0.0005 {
                                continue;
                            }
                            let t_idx = row_tile + (px as u32 - rx0) as usize;
                            let old_c = cov_tile[t_idx];
                            let new_c = 1.0 - (1.0 - old_c) * (1.0 - dab_cov);
                            if new_c <= old_c + 1e-4 {
                                continue;
                            }
                            cov_tile[t_idx] = new_c;
                            let a = (new_c * op).clamp(0.0, 1.0);
                            let off = doc_idx * 4;
                            let boff = t_idx * 4;
                            if erase {
                                layer.rgba[off + 3] =
                                    clamp_u8(f32::from(base_tile[boff + 3]) * (1.0 - a));
                            } else {
                                let sa = a * color_a;
                                let da = f32::from(base_tile[boff + 3]) / 255.0;
                                let oa = sa + da * (1.0 - sa);
                                if oa > 0.0001 {
                                    let inv_oa = 1.0 / oa;
                                    let d_mul = da * (1.0 - sa);
                                    layer.rgba[off] = clamp_u8(
                                        (cr * sa + f32::from(base_tile[boff]) * d_mul) * inv_oa,
                                    );
                                    layer.rgba[off + 1] = clamp_u8(
                                        (cg * sa + f32::from(base_tile[boff + 1]) * d_mul) * inv_oa,
                                    );
                                    layer.rgba[off + 2] = clamp_u8(
                                        (cb * sa + f32::from(base_tile[boff + 2]) * d_mul) * inv_oa,
                                    );
                                    layer.rgba[off + 3] = clamp_u8(oa * 255.0);
                                }
                            }
                        }
                    }
                }
            }
            return;
        }

        let op_fl = (op * fl).clamp(0.001, 1.0);
        for py in y0..=y1 {
            let dy = py as f32 - cy;
            let dy2 = dy * dy;
            let row_doc = (py as usize) * (doc_w as usize);
            for px in x0..=x1 {
                let dx = px as f32 - cx;
                let d2 = dx * dx + dy2;
                if d2 > r2 {
                    continue;
                }
                let dist = d2.sqrt() * inv_r;
                let falloff = if dist <= hard {
                    1.0
                } else {
                    let t = (dist - hard) * inv_soft;
                    (1.0 - t * t).clamp(0.0, 1.0)
                };
                let idx = row_doc + (px as usize);
                let sel_mul = sel
                    .and_then(|s| s.get(idx))
                    .map_or(1.0, |&v| f32::from(v) / 255.0);
                let a = falloff * op_fl * sel_mul;
                if a <= 0.001 {
                    continue;
                }
                let off = idx * 4;
                if erase {
                    layer.rgba[off + 3] = clamp_u8(f32::from(layer.rgba[off + 3]) * (1.0 - a));
                } else {
                    let sa = a * color_a;
                    let da = f32::from(layer.rgba[off + 3]) / 255.0;
                    let oa = sa + da * (1.0 - sa);
                    if oa > 0.0001 {
                        let inv_oa = 1.0 / oa;
                        let d_mul = da * (1.0 - sa);
                        layer.rgba[off] =
                            clamp_u8((cr * sa + f32::from(layer.rgba[off]) * d_mul) * inv_oa);
                        layer.rgba[off + 1] =
                            clamp_u8((cg * sa + f32::from(layer.rgba[off + 1]) * d_mul) * inv_oa);
                        layer.rgba[off + 2] =
                            clamp_u8((cb * sa + f32::from(layer.rgba[off + 2]) * d_mul) * inv_oa);
                        layer.rgba[off + 3] = clamp_u8(oa * 255.0);
                    }
                }
            }
        }
    }

    /// Color Replacement brush: keeps underlying luminance while blending hue/chroma to `color`.
    pub fn color_replace_dab(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        hardness: f32,
        opacity: f32,
        color: [u8; 4],
    ) {
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked || radius < 0.5 {
            return;
        }
        let (w, h) = (self.width as i32, self.height as i32);
        let r = radius.ceil() as i32;
        let (sr, sg, sb) = (
            f32::from(color[0]) / 255.0,
            f32::from(color[1]) / 255.0,
            f32::from(color[2]) / 255.0,
        );
        for py in (cy.floor() as i32 - r).max(0)..=(cy.ceil() as i32 + r).min(h - 1) {
            for px in (cx.floor() as i32 - r).max(0)..=(cx.ceil() as i32 + r).min(w - 1) {
                let dist = (px as f32 - cx).hypot(py as f32 - cy) / radius;
                if dist > 1.0 {
                    continue;
                }
                let f = if dist <= hardness {
                    1.0
                } else {
                    (1.0 - (dist - hardness) / (1.0 - hardness).max(0.01)).clamp(0.0, 1.0)
                };
                let a = f * opacity.clamp(0.01, 1.0);
                let off = ((py as usize) * (self.width as usize) + (px as usize)) * 4;
                let (br, bg, bb) = (
                    f32::from(layer.rgba[off]) / 255.0,
                    f32::from(layer.rgba[off + 1]) / 255.0,
                    f32::from(layer.rgba[off + 2]) / 255.0,
                );
                let (tr, tg, tb) = set_lum(sr, sg, sb, lum(br, bg, bb));
                layer.rgba[off] = clamp_u8((br + (tr - br) * a) * 255.0);
                layer.rgba[off + 1] = clamp_u8((bg + (tg - bg) * a) * 255.0);
                layer.rgba[off + 2] = clamp_u8((bb + (tb - bb) * a) * 255.0);
            }
        }
    }

    /// Clone Stamp dab (`S`): copies feathered RGBA pixels from `(sx, sy)` onto `(dx, dy)`.
    pub fn clone_dab(&mut self, dx: f32, dy: f32, sx: f32, sy: f32, radius: f32, opacity: f32) {
        let sel = self.selection.as_deref();
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked || radius < 0.5 {
            return;
        }
        let src_buf = layer.rgba.clone();
        let (w, h) = (self.width as i32, self.height as i32);
        let r = radius.ceil() as i32;
        for py in (dy.floor() as i32 - r).max(0)..=(dy.ceil() as i32 + r).min(h - 1) {
            for px in (dx.floor() as i32 - r).max(0)..=(dx.ceil() as i32 + r).min(w - 1) {
                let ox = px as f32 - dx;
                let oy = py as f32 - dy;
                let dist = ox.hypot(oy) / radius;
                if dist > 1.0 {
                    continue;
                }
                let spx = (sx + ox).round() as i32;
                let spy = (sy + oy).round() as i32;
                if spx < 0 || spx >= w || spy < 0 || spy >= h {
                    continue;
                }
                let pidx = (py as usize) * (self.width as usize) + (px as usize);
                let sel_a = sel
                    .and_then(|s| s.get(pidx))
                    .map_or(1.0, |&v| f32::from(v) / 255.0);
                if sel_a <= 0.001 {
                    continue;
                }
                let a = (1.0 - dist * dist).clamp(0.0, 1.0) * opacity.clamp(0.05, 1.0) * sel_a;
                let so = ((spy as usize) * (self.width as usize) + (spx as usize)) * 4;
                let doff = pidx * 4;
                let sa = f32::from(src_buf[so + 3]) / 255.0 * a;
                let da = f32::from(layer.rgba[doff + 3]) / 255.0;
                let out_a = sa + da * (1.0 - sa);
                if out_a > 0.0001 {
                    for c in 0..3 {
                        let sc = f32::from(src_buf[so + c]) / 255.0;
                        let dc = f32::from(layer.rgba[doff + c]) / 255.0;
                        layer.rgba[doff + c] =
                            clamp_u8(((sc * sa + dc * da * (1.0 - sa)) / out_a) * 255.0);
                    }
                }
                layer.rgba[doff + 3] = clamp_u8(out_a * 255.0);
            }
        }
    }

    /// History Brush dab (`Y`): restores the **active layer's own** untouched pixels at the
    /// moved layer's exact image coordinates — never reveals another layer or vacated canvas space.
    pub fn history_brush_dab(&mut self, cx: f32, cy: f32, radius: f32, opacity: f32) {
        self.history_brush_dab_ex(cx, cy, radius, 0.35, opacity);
    }

    /// History Brush dab with explicit hardness (`0.05..=1.0`).
    pub fn history_brush_dab_ex(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        hardness: f32,
        opacity: f32,
    ) {
        let sel = self.selection.as_deref();
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        let Some(orig) = layer.original_rgba.as_ref() else {
            return;
        };
        if layer.locked || orig.len() != layer.rgba.len() || radius < 0.5 {
            return;
        }
        let (w, h) = (self.width as i32, self.height as i32);
        let (ox, oy) = (layer.offset_x, layer.offset_y);
        let hard = hardness.clamp(0.05, 1.0);
        let r = radius.ceil() as i32;
        for py in (cy.floor() as i32 - r).max(0)..=(cy.ceil() as i32 + r).min(h - 1) {
            let sy = py - oy;
            if sy < 0 || sy >= h {
                continue;
            }
            for px in (cx.floor() as i32 - r).max(0)..=(cx.ceil() as i32 + r).min(w - 1) {
                let sx = px - ox;
                if sx < 0 || sx >= w {
                    continue;
                }
                let dist = (px as f32 - cx).hypot(py as f32 - cy) / radius;
                if dist > 1.0 {
                    continue;
                }
                let pidx = (py as usize) * (self.width as usize) + (px as usize);
                let sel_a = sel
                    .and_then(|s| s.get(pidx))
                    .map_or(1.0, |&v| f32::from(v) / 255.0);
                if sel_a <= 0.001 {
                    continue;
                }
                let dst_o = pidx * 4;
                let src_o = ((sy as usize) * (self.width as usize) + (sx as usize)) * 4;
                // Skip pixels that were empty in the layer's own original snapshot too (no ghost reveal).
                if orig[src_o + 3] == 0 && layer.rgba[dst_o + 3] == 0 {
                    continue;
                }
                let falloff = if dist <= hard {
                    1.0
                } else {
                    1.0 - ((dist - hard) / (1.0 - hard).max(0.001)).powi(2)
                };
                let a = falloff.clamp(0.0, 1.0) * opacity.clamp(0.05, 1.0) * sel_a;
                for c in 0..4 {
                    layer.rgba[dst_o + c] = clamp_u8(
                        f32::from(layer.rgba[dst_o + c]) * (1.0 - a)
                            + f32::from(orig[src_o + c]) * a,
                    );
                }
            }
        }
    }

    /// Interpolated History Brush segment so fast drags never leave gaps.
    pub fn history_brush_segment(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        radius: f32,
        hardness: f32,
        opacity: f32,
    ) {
        let dist = (x1 - x0).hypot(y1 - y0);
        let step = (radius * 0.25).max(1.0);
        let steps = (dist / step).ceil().max(1.0) as usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            self.history_brush_dab_ex(
                x0 + (x1 - x0) * t,
                y0 + (y1 - y0) * t,
                radius,
                hardness,
                opacity,
            );
        }
    }

    /// Blur (`mode=0`), Sharpen (`mode=1`), or Smudge (`mode=2`) dab.
    pub fn focus_dab(
        &mut self,
        cx: f32,
        cy: f32,
        prev_x: f32,
        prev_y: f32,
        radius: f32,
        mode: i32,
    ) {
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked || radius < 1.0 {
            return;
        }
        let src = layer.rgba.clone();
        let (w, h) = (self.width as i32, self.height as i32);
        let r = radius.ceil() as i32;
        let sm_dx = (prev_x - cx).round() as i32;
        let sm_dy = (prev_y - cy).round() as i32;
        for py in (cy.floor() as i32 - r).max(1)..=(cy.ceil() as i32 + r).min(h - 2) {
            for px in (cx.floor() as i32 - r).max(1)..=(cx.ceil() as i32 + r).min(w - 2) {
                let dist = (px as f32 - cx).hypot(py as f32 - cy) / radius;
                if dist > 1.0 {
                    continue;
                }
                let o = ((py as usize) * (self.width as usize) + (px as usize)) * 4;
                if mode == 2 {
                    let sx = (px + sm_dx).clamp(0, w - 1) as usize;
                    let sy = (py + sm_dy).clamp(0, h - 1) as usize;
                    let so = (sy * self.width as usize + sx) * 4;
                    let a = (1.0 - dist) * 0.45;
                    for c in 0..3 {
                        layer.rgba[o + c] = clamp_u8(
                            f32::from(src[o + c]) * (1.0 - a) + f32::from(src[so + c]) * a,
                        );
                    }
                } else {
                    for c in 0..3 {
                        let avg = (f32::from(
                            src[((py - 1) as usize * self.width as usize + px as usize) * 4 + c],
                        ) + f32::from(
                            src[((py + 1) as usize * self.width as usize + px as usize) * 4 + c],
                        ) + f32::from(
                            src[(py as usize * self.width as usize + (px - 1) as usize) * 4 + c],
                        ) + f32::from(
                            src[(py as usize * self.width as usize + (px + 1) as usize) * 4 + c],
                        )) * 0.25;
                        let cur = f32::from(src[o + c]);
                        let a = (1.0 - dist) * 0.65;
                        let target = if mode == 1 {
                            cur + (cur - avg) * 1.1
                        } else {
                            avg
                        };
                        layer.rgba[o + c] = clamp_u8(cur * (1.0 - a) + target * a);
                    }
                }
            }
        }
    }

    /// Telea-inspired fast inward-neighbor Spot Heal patch (zero cloud / zero model needed!).
    pub fn spot_heal(&mut self, cx: u32, cy: u32, radius: u32) {
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked || radius == 0 {
            return;
        }
        let (w, h) = (self.width as i32, self.height as i32);
        let r = radius as i32;
        let (mut sr, mut sg, mut sb, mut cnt) = (0_f64, 0_f64, 0_f64, 0_f64);
        for angle_i in 0..36 {
            let ang = f64::from(angle_i) * std::f64::consts::TAU / 36.0;
            let sx = (cx as i32) + ((r as f64 + 3.0) * ang.cos()).round() as i32;
            let sy = (cy as i32) + ((r as f64 + 3.0) * ang.sin()).round() as i32;
            if sx >= 0 && sx < w && sy >= 0 && sy < h {
                let off = ((sy as usize) * (self.width as usize) + (sx as usize)) * 4;
                let aw = f64::from(layer.rgba[off + 3]) / 255.0;
                if aw > 0.01 {
                    sr += f64::from(layer.rgba[off]) * aw;
                    sg += f64::from(layer.rgba[off + 1]) * aw;
                    sb += f64::from(layer.rgba[off + 2]) * aw;
                    cnt += aw;
                }
            }
        }
        if cnt < 0.05 {
            return;
        }
        self.used_ai_or_inpaint = true;
        let (mr, mg, mb) = (sr / cnt, sg / cnt, sb / cnt);
        for py in (cy as i32 - r).max(0)..=(cy as i32 + r).min(h - 1) {
            for px in (cx as i32 - r).max(0)..=(cx as i32 + r).min(w - 1) {
                let dist = ((px - cx as i32) as f32).hypot((py - cy as i32) as f32) / r as f32;
                if dist > 1.0 {
                    continue;
                }
                let blend = (1.0 - dist * dist).clamp(0.0, 1.0);
                let off = ((py as usize) * (self.width as usize) + (px as usize)) * 4;
                layer.rgba[off] =
                    clamp_u8(f32::from(layer.rgba[off]) * (1.0 - blend) + mr as f32 * blend);
                layer.rgba[off + 1] =
                    clamp_u8(f32::from(layer.rgba[off + 1]) * (1.0 - blend) + mg as f32 * blend);
                layer.rgba[off + 2] =
                    clamp_u8(f32::from(layer.rgba[off + 2]) * (1.0 - blend) + mb as f32 * blend);
            }
        }
    }

    /// Suppresses red-eye reflection within a circular region.
    pub fn reduce_red_eye(&mut self, cx: u32, cy: u32, radius: u32) {
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked || radius == 0 {
            return;
        }
        let (w, h) = (self.width as i32, self.height as i32);
        let r = radius as i32;
        let r2 = i64::from(r) * i64::from(r);
        for py in (cy as i32 - r).max(0)..=(cy as i32 + r).min(h - 1) {
            for px in (cx as i32 - r).max(0)..=(cx as i32 + r).min(w - 1) {
                let dx = i64::from(px - cx as i32);
                let dy = i64::from(py - cy as i32);
                if dx * dx + dy * dy > r2 {
                    continue;
                }
                let off = ((py as usize) * (self.width as usize) + (px as usize)) * 4;
                let (rv, gv, bv) = (
                    f32::from(layer.rgba[off]),
                    f32::from(layer.rgba[off + 1]),
                    f32::from(layer.rgba[off + 2]),
                );
                let gb = (gv + bv) * 0.5;
                if rv > 80.0 && rv > gb * 1.45 {
                    layer.rgba[off] = clamp_u8(gb * 0.92);
                }
            }
        }
    }

    /// Applies Photoshop-grade Dodge (`lighten=true`), Burn (`lighten=false`), or Sponge (`desaturate=true`).
    pub fn tone_dab(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        strength: f32,
        lighten: bool,
        desaturate: bool,
    ) {
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked || radius < 1.0 {
            return;
        }
        let (w, h) = (self.width as i32, self.height as i32);
        let r = radius.ceil() as i32;
        for py in (cy as i32 - r).max(0)..=(cy as i32 + r).min(h - 1) {
            for px in (cx as i32 - r).max(0)..=(cx as i32 + r).min(w - 1) {
                let dist = (px as f32 - cx).hypot(py as f32 - cy) / radius;
                if dist > 1.0 {
                    continue;
                }
                let soft = (1.0 - dist * dist).clamp(0.0, 1.0);
                let amt = soft * strength.clamp(0.05, 0.85);
                let off = ((py as usize) * (self.width as usize) + (px as usize)) * 4;
                let (rv, gv, bv) = (
                    f32::from(layer.rgba[off]) / 255.0,
                    f32::from(layer.rgba[off + 1]) / 255.0,
                    f32::from(layer.rgba[off + 2]) / 255.0,
                );
                if desaturate {
                    let gray = 0.299 * rv + 0.587 * gv + 0.114 * bv;
                    let a = (amt * 0.85).clamp(0.0, 1.0);
                    layer.rgba[off] = clamp_u8((rv + (gray - rv) * a) * 255.0);
                    layer.rgba[off + 1] = clamp_u8((gv + (gray - gv) * a) * 255.0);
                    layer.rgba[off + 2] = clamp_u8((bv + (gray - bv) * a) * 255.0);
                } else if lighten {
                    // Dodge: screen-curve lift visibly brightens even deep shadows!
                    let a = (amt * 0.45).clamp(0.0, 0.85);
                    layer.rgba[off] = clamp_u8((rv + (1.0 - rv) * a) * 255.0);
                    layer.rgba[off + 1] = clamp_u8((gv + (1.0 - gv) * a) * 255.0);
                    layer.rgba[off + 2] = clamp_u8((bv + (1.0 - bv) * a) * 255.0);
                } else {
                    // Burn: multiplicative deepen visibly darkens even bright skies!
                    let mul = (1.0 - amt * 0.55).clamp(0.15, 1.0);
                    layer.rgba[off] = clamp_u8((rv * mul) * 255.0);
                    layer.rgba[off + 1] = clamp_u8((gv * mul) * 255.0);
                    layer.rgba[off + 2] = clamp_u8((bv * mul) * 255.0);
                }
            }
        }
    }

    /// Selects the entire canvas (`Ctrl+A`).
    pub fn select_all(&mut self) {
        let len = (self.width as usize).saturating_mul(self.height as usize);
        self.selection = Some(vec![255_u8; len]);
    }

    /// Copies masked pixels inside the active selection (or whole active layer if none) into a [`SelectionClipboard`].
    pub fn copy_selection(&self) -> Option<SelectionClipboard> {
        let layer = self.layers.get(self.active_index)?;
        let (w, h) = (self.width as usize, self.height as usize);
        if w == 0 || h == 0 {
            return None;
        }
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (w, h, 0_usize, 0_usize);
        if let Some(sel) = &self.selection
            && sel.len() == w * h
        {
            for y in 0..h {
                for x in 0..w {
                    if sel[y * w + x] >= 128 {
                        min_x = min_x.min(x);
                        min_y = min_y.min(y);
                        max_x = max_x.max(x);
                        max_y = max_y.max(y);
                    }
                }
            }
            if min_x > max_x || min_y > max_y {
                return None;
            }
        } else {
            min_x = 0;
            min_y = 0;
            max_x = w - 1;
            max_y = h - 1;
        }
        let pw = max_x - min_x + 1;
        let ph = max_y - min_y + 1;
        let mut patch = vec![0_u8; pw * ph * 4];
        for y in 0..ph {
            for x in 0..pw {
                let sy = min_y + y;
                let sx = min_x + x;
                let s_idx = sy * w + sx;
                let mask_v = self
                    .selection
                    .as_ref()
                    .and_then(|s| s.get(s_idx))
                    .copied()
                    .unwrap_or(255);
                let so = s_idx * 4;
                let d_off = (y * pw + x) * 4;
                if mask_v >= 128 && so + 3 < layer.rgba.len() {
                    patch[d_off..d_off + 3].copy_from_slice(&layer.rgba[so..so + 3]);
                    patch[d_off + 3] =
                        ((u16::from(layer.rgba[so + 3]) * u16::from(mask_v)) / 255) as u8;
                }
            }
        }
        Some(SelectionClipboard {
            width: pw as u32,
            height: ph as u32,
            origin_x: min_x as u32,
            origin_y: min_y as u32,
            rgba: patch,
        })
    }

    /// Deletes pixels inside the active selection on the active layer (transparent).
    pub fn delete_selection(&mut self) -> usize {
        let Some(sel) = self.selection.as_ref() else {
            return 0;
        };
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return 0;
        };
        if layer.locked {
            return 0;
        }
        let mut cleared = 0_usize;
        for (i, &m) in sel.iter().enumerate() {
            if m >= 128 {
                let o = i * 4;
                if o + 3 < layer.rgba.len() {
                    layer.rgba[o + 3] = 0;
                    cleared += 1;
                }
            }
        }
        cleared
    }

    /// Cuts pixels inside the active selection (`Ctrl+X`): copies patch and clears source (undoable).
    pub fn cut_selection(&mut self) -> Option<SelectionClipboard> {
        if self.layers.get(self.active_index).is_none_or(|l| l.locked) {
            return None;
        }
        let clip = self.copy_selection()?;
        self.push_undo("Cut Selection");
        self.delete_selection();
        Some(clip)
    }

    /// Pastes a [`SelectionClipboard`] onto a brand-new layer — either centered (`Ctrl+V`)
    /// or at its exact original `(origin_x, origin_y)` (`Ctrl+Shift+V` **Paste in Place**!).
    pub fn paste_clipboard(&mut self, clip: &SelectionClipboard, in_place: bool) -> usize {
        self.push_full_undo(if in_place { "Paste in Place" } else { "Paste" });
        let idx = self.add_layer_raw(if in_place {
            "Pasted in Place"
        } else {
            "Pasted Layer"
        });
        let (dx, dy) = if in_place {
            (clip.origin_x as i32, clip.origin_y as i32)
        } else {
            (
                (self.width as i32 - clip.width as i32) / 2,
                (self.height as i32 - clip.height as i32) / 2,
            )
        };
        if let Some(layer) = self.layers.get_mut(idx) {
            for y in 0..clip.height as i32 {
                let ty = dy + y;
                if ty < 0 || ty >= self.height as i32 {
                    continue;
                }
                for x in 0..clip.width as i32 {
                    let tx = dx + x;
                    if tx < 0 || tx >= self.width as i32 {
                        continue;
                    }
                    let so = ((y as usize) * (clip.width as usize) + (x as usize)) * 4;
                    let d_off = ((ty as usize) * (self.width as usize) + (tx as usize)) * 4;
                    if so + 3 < clip.rgba.len()
                        && d_off + 3 < layer.rgba.len()
                        && clip.rgba[so + 3] > 0
                    {
                        layer.rgba[d_off..d_off + 4].copy_from_slice(&clip.rgba[so..so + 4]);
                    }
                }
            }
            // Capture the pasted cutout's OWN original pixels so History Brush restores ONLY
            // this cutout at its moved position — never the Background photo!
            layer.original_rgba = Some(layer.rgba.clone());
        }
        idx
    }

    /// Rectangular (`mode=0`), Elliptical (`mode=1`), Row (`mode=2`), or Column (`mode=3`) Marquee selection.
    pub fn select_marquee(&mut self, x0: u32, y0: u32, x1: u32, y1: u32, mode: i32) {
        self.select_marquee_op(x0, y0, x1, y1, mode, SelectionOp::Replace);
    }

    /// Marquee selection combined with existing selection via `op` (Replace / Add / Subtract / Intersect).
    pub fn select_marquee_op(
        &mut self,
        x0: u32,
        y0: u32,
        x1: u32,
        y1: u32,
        mode: i32,
        op: SelectionOp,
    ) -> usize {
        let (lx, rx) = (x0.min(x1).min(self.width), x0.max(x1).min(self.width));
        let (ty, by) = (y0.min(y1).min(self.height), y0.max(y1).min(self.height));
        let (w, h) = (self.width as usize, self.height as usize);
        let mut mask = vec![0_u8; w * h];
        let cx = (lx as f32 + rx as f32) * 0.5;
        let cy = (ty as f32 + by as f32) * 0.5;
        let rx_f = ((rx - lx) as f32 * 0.5).max(1.0);
        let ry_f = ((by - ty) as f32 * 0.5).max(1.0);
        for y in 0..h {
            for x in 0..w {
                let inside = match mode {
                    1 => ((x as f32 - cx) / rx_f).powi(2) + ((y as f32 - cy) / ry_f).powi(2) <= 1.0,
                    2 => (y as u32) >= ty && (y as u32) <= ty + 1,
                    3 => (x as u32) >= lx && (x as u32) <= lx + 1,
                    _ => {
                        (x as u32) >= lx && (x as u32) <= rx && (y as u32) >= ty && (y as u32) <= by
                    }
                };
                if inside {
                    mask[y * w + x] = 255;
                }
            }
        }
        self.combine_selection_mask(mask, op)
    }

    /// Rasterizes a freehand/polygonal Lasso selection mask using even-odd scanline test.
    pub fn select_polygon(&mut self, pts: &[(f32, f32)]) -> usize {
        self.select_polygon_op(pts, SelectionOp::Replace)
    }

    /// Lasso selection combined with existing selection via `op` (Replace / Add / Subtract / Intersect).
    pub fn select_polygon_op(&mut self, pts: &[(f32, f32)], op: SelectionOp) -> usize {
        if pts.len() < 3 {
            return 0;
        }
        let (w, h) = (self.width as usize, self.height as usize);
        let mut mask = vec![0_u8; w * h];
        for y in 0..h {
            let fy = y as f32 + 0.5;
            let mut xs = Vec::new();
            for i in 0..pts.len() {
                let (x1, y1) = pts[i];
                let (x2, y2) = pts[(i + 1) % pts.len()];
                if (y1 <= fy && y2 > fy) || (y2 <= fy && y1 > fy) {
                    xs.push(x1 + (fy - y1) * (x2 - x1) / (y2 - y1));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in xs.chunks_exact(2) {
                let start = (pair[0].floor() as usize).min(w);
                let end = (pair[1].ceil() as usize).min(w);
                for x in start..end {
                    mask[y * w + x] = 255;
                }
            }
        }
        self.combine_selection_mask(mask, op)
    }

    fn combine_selection_mask(&mut self, mut mask: Vec<u8>, op: SelectionOp) -> usize {
        if let Some(prev) = &self.selection
            && prev.len() == mask.len()
        {
            match op {
                SelectionOp::Replace => {}
                SelectionOp::Add => {
                    for (m, &p) in mask.iter_mut().zip(prev.iter()) {
                        *m = (*m).max(p);
                    }
                }
                SelectionOp::Subtract => {
                    for (m, &p) in mask.iter_mut().zip(prev.iter()) {
                        *m = if *m >= 128 { 0 } else { p };
                    }
                }
                SelectionOp::Intersect => {
                    for (m, &p) in mask.iter_mut().zip(prev.iter()) {
                        *m = (*m).min(p);
                    }
                }
            }
        } else if op == SelectionOp::Subtract || op == SelectionOp::Intersect {
            mask.fill(0);
        }
        let count = mask.iter().filter(|&&v| v >= 128).count();
        self.selection = if count > 0 { Some(mask) } else { None };
        count
    }

    /// Returns `true` if `(x, y)` lies inside the active selection mask.
    pub fn point_in_selection(&self, x: u32, y: u32) -> bool {
        let Some(sel) = &self.selection else {
            return false;
        };
        if x >= self.width || y >= self.height {
            return false;
        }
        sel.get((y as usize) * (self.width as usize) + (x as usize))
            .copied()
            .unwrap_or(0)
            >= 128
    }

    /// Cuts the selected pixels from the active layer into a new floating `"Selection"` layer
    /// so grabbing and dragging inside a Lasso/Marquee selection immediately moves the cut piece.
    pub fn cut_selection_to_new_layer(&mut self) -> bool {
        let Some(sel) = self.selection.clone() else {
            return false;
        };
        if self.layers.get(self.active_index).is_none_or(|l| l.locked) {
            return false;
        }
        self.push_undo("Cut & Drag Selection");
        let len = (self.width as usize) * (self.height as usize) * 4;
        let mut cut_rgba = vec![0_u8; len];
        if let Some(layer) = self.layers.get_mut(self.active_index) {
            for (i, &m) in sel.iter().enumerate() {
                if m >= 128 {
                    let o = i * 4;
                    if o + 3 < layer.rgba.len() {
                        cut_rgba[o..o + 4].copy_from_slice(&layer.rgba[o..o + 4]);
                        layer.rgba[o..o + 4].fill(0);
                    }
                }
            }
        }
        let idx = self.add_layer("Selection");
        if let Some(nl) = self.layers.get_mut(idx) {
            nl.rgba = cut_rgba;
        }
        true
    }

    /// Translates the active selection mask by `(dx, dy)` pixels (used when dragging a cut selection).
    pub fn translate_selection(&mut self, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        let Some(old) = self.selection.take() else {
            return;
        };
        let (w, h) = (self.width as i32, self.height as i32);
        let mut next = vec![0_u8; old.len()];
        for y in 0..h {
            let sy = y - dy;
            if sy < 0 || sy >= h {
                continue;
            }
            for x in 0..w {
                let sx = x - dx;
                if sx < 0 || sx >= w {
                    continue;
                }
                next[(y as usize) * (w as usize) + (x as usize)] =
                    old[(sy as usize) * (w as usize) + (sx as usize)];
            }
        }
        self.selection = Some(next);
    }

    /// Inverts active selection mask (`Ctrl+Shift+I`).
    pub fn invert_selection(&mut self) {
        if let Some(sel) = &mut self.selection {
            for v in sel.iter_mut() {
                *v = 255 - *v;
            }
        }
    }

    fn compute_wand_mask_ex(
        &self,
        sx: u32,
        sy: u32,
        tolerance: u8,
        contiguous: bool,
        sample_all: bool,
    ) -> Option<(Vec<u8>, usize)> {
        if sx >= self.width || sy >= self.height {
            return None;
        }
        let comp_buf;
        let src_rgba: &[u8] = if sample_all {
            comp_buf = self.composite_rgba();
            &comp_buf
        } else {
            &self.layers.get(self.active_index)?.rgba
        };
        let (w, h) = (self.width as usize, self.height as usize);
        let mut mask = vec![0_u8; w * h];
        let seed_idx = (sy as usize) * w + (sx as usize);
        let sr = i32::from(src_rgba[seed_idx * 4]);
        let sg = i32::from(src_rgba[seed_idx * 4 + 1]);
        let sb = i32::from(src_rgba[seed_idx * 4 + 2]);
        let sa = i32::from(src_rgba[seed_idx * 4 + 3]);
        let tol = i32::from(tolerance);
        let mut count = 0_usize;
        if contiguous {
            let mut visited = vec![false; w * h];
            let mut stack = vec![(sx as usize, sy as usize)];
            while let Some((x, y)) = stack.pop() {
                let idx = y * w + x;
                if visited[idx] {
                    continue;
                }
                visited[idx] = true;
                let o = idx * 4;
                let dr = (i32::from(src_rgba[o]) - sr).abs();
                let dg = (i32::from(src_rgba[o + 1]) - sg).abs();
                let db = (i32::from(src_rgba[o + 2]) - sb).abs();
                let da = (i32::from(src_rgba[o + 3]) - sa).abs();
                if dr.max(dg.max(db.max(da))) <= tol {
                    mask[idx] = 255;
                    count += 1;
                    if x > 0 {
                        stack.push((x - 1, y));
                    }
                    if x + 1 < w {
                        stack.push((x + 1, y));
                    }
                    if y > 0 {
                        stack.push((x, y - 1));
                    }
                    if y + 1 < h {
                        stack.push((x, y + 1));
                    }
                }
            }
        } else {
            for (idx, chunk) in src_rgba.chunks_exact(4).enumerate() {
                let dr = (i32::from(chunk[0]) - sr).abs();
                let dg = (i32::from(chunk[1]) - sg).abs();
                let db = (i32::from(chunk[2]) - sb).abs();
                let da = (i32::from(chunk[3]) - sa).abs();
                if dr.max(dg.max(db.max(da))) <= tol {
                    mask[idx] = 255;
                    count += 1;
                }
            }
        }
        Some((mask, count))
    }

    /// Magic Wand contiguous flood-fill selection mask based on RGBA tolerance (`0..=255`).
    pub fn select_magic_wand(&mut self, sx: u32, sy: u32, tolerance: u8) -> usize {
        self.select_magic_wand_op(sx, sy, tolerance, SelectionOp::Replace)
    }

    /// Magic Wand selection combined with existing selection via `op` (Replace / Add / Subtract / Intersect).
    pub fn select_magic_wand_op(
        &mut self,
        sx: u32,
        sy: u32,
        tolerance: u8,
        op: SelectionOp,
    ) -> usize {
        self.select_magic_wand_full(sx, sy, tolerance, true, true, false, op)
    }

    /// Magic Wand selection supporting `contiguous`, `anti_alias`, `sample_all`, and `SelectionOp`.
    #[allow(clippy::too_many_arguments)]
    pub fn select_magic_wand_full(
        &mut self,
        sx: u32,
        sy: u32,
        tolerance: u8,
        contiguous: bool,
        anti_alias: bool,
        sample_all: bool,
        op: SelectionOp,
    ) -> usize {
        let Some((mut mask, _)) =
            self.compute_wand_mask_ex(sx, sy, tolerance, contiguous, sample_all)
        else {
            return 0;
        };
        if anti_alias && self.width > 2 && self.height > 2 {
            let (w, h) = (self.width as usize, self.height as usize);
            let orig = mask.clone();
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let i = y * w + x;
                    if orig[i] == 0
                        && (orig[i - 1] == 255
                            || orig[i + 1] == 255
                            || orig[i - w] == 255
                            || orig[i + w] == 255)
                    {
                        mask[i] = 128;
                    }
                }
            }
        }
        self.combine_selection_mask(mask, op)
    }

    /// Paint Bucket (`erase=false`) or Magic Eraser (`erase=true`) flood fill with soft AA edge.
    /// Preserves any active selection and respects `layer.locked`.
    pub fn flood_fill_or_erase(
        &mut self,
        sx: u32,
        sy: u32,
        tolerance: u8,
        color: [u8; 4],
        erase: bool,
    ) -> usize {
        self.flood_fill_or_erase_ex(sx, sy, tolerance, color, erase, true, true, false)
    }

    /// Paint Bucket / Magic Eraser with explicit `contiguous`, `anti_alias`, and `sample_all` flags.
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    pub fn flood_fill_or_erase_ex(
        &mut self,
        sx: u32,
        sy: u32,
        tolerance: u8,
        color: [u8; 4],
        erase: bool,
        contiguous: bool,
        anti_alias: bool,
        sample_all: bool,
    ) -> usize {
        if self.layers.get(self.active_index).is_none_or(|l| l.locked) {
            return 0;
        }
        let Some((mut fill_mask, _)) =
            self.compute_wand_mask_ex(sx, sy, tolerance, contiguous, sample_all)
        else {
            return 0;
        };
        let (w, h) = (self.width as usize, self.height as usize);
        if anti_alias
            && w > 2
            && h > 2
            && let Some(layer) = self.layers.get(self.active_index)
            && sx < self.width
            && sy < self.height
        {
            let seed_idx = (sy as usize) * w + (sx as usize);
            let sr = i32::from(layer.rgba[seed_idx * 4]);
            let sg = i32::from(layer.rgba[seed_idx * 4 + 1]);
            let sb = i32::from(layer.rgba[seed_idx * 4 + 2]);
            let sa = i32::from(layer.rgba[seed_idx * 4 + 3]);
            let tol = i32::from(tolerance);
            let soft_band = 12_i32;
            let orig = fill_mask.clone();
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let i = y * w + x;
                    if orig[i] == 0 {
                        let touches = orig[i - 1] >= 128
                            || orig[i + 1] >= 128
                            || orig[i - w] >= 128
                            || orig[i + w] >= 128;
                        if touches {
                            let o = i * 4;
                            let diff = (i32::from(layer.rgba[o]) - sr)
                                .abs()
                                .max((i32::from(layer.rgba[o + 1]) - sg).abs())
                                .max((i32::from(layer.rgba[o + 2]) - sb).abs())
                                .max((i32::from(layer.rgba[o + 3]) - sa).abs());
                            if diff <= tol + soft_band {
                                let frac = 1.0 - (diff - tol).max(0) as f32 / soft_band as f32;
                                fill_mask[i] = (frac * 200.0).round() as u8;
                            }
                        }
                    }
                }
            }
        }
        let active_sel = self.selection.as_deref();
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return 0;
        };
        let mut modified = 0_usize;
        for (i, &m) in fill_mask.iter().enumerate() {
            let sel_a = active_sel.and_then(|s| s.get(i)).copied().unwrap_or(255);
            if m > 0 && sel_a >= 16 {
                let eff = (f32::from(m) / 255.0) * (f32::from(sel_a) / 255.0);
                let o = i * 4;
                if erase {
                    let old_a = f32::from(layer.rgba[o + 3]);
                    layer.rgba[o + 3] = (old_a * (1.0 - eff)).round().clamp(0.0, 255.0) as u8;
                } else {
                    for c in 0..4 {
                        let dst = f32::from(layer.rgba[o + c]);
                        let src = f32::from(color[c]);
                        layer.rgba[o + c] =
                            (dst * (1.0 - eff) + src * eff).round().clamp(0.0, 255.0) as u8;
                    }
                }
                modified += 1;
            }
        }
        modified
    }

    /// Combines two binary masks with Pathfinder boolean operations (`Union`, `Subtract`, `Intersect`, `Exclude`).
    pub fn pathfinder_combine(a: &[u8], b: &[u8], op: PathfinderOp) -> Vec<u8> {
        a.iter()
            .zip(b.iter())
            .map(|(&va, &vb)| {
                let ia = va >= 128;
                let ib = vb >= 128;
                let out = match op {
                    PathfinderOp::Union => ia || ib,
                    PathfinderOp::Subtract => ia && !ib,
                    PathfinderOp::Intersect => ia && ib,
                    PathfinderOp::Exclude => ia ^ ib,
                };
                if out { 255 } else { 0 }
            })
            .collect()
    }

    /// Applies real Pathfinder boolean op across the top two layers in the stack!
    pub fn apply_pathfinder_top_two(&mut self, op: PathfinderOp) -> bool {
        if self.layers.len() < 2 {
            return false;
        }
        let len = self.layers.len();
        if self.layers[len - 1].locked || self.layers[len - 2].locked {
            return false;
        }
        if self.layers[len - 1].rgba.len() != self.layers[len - 2].rgba.len() {
            return false;
        }
        self.push_full_undo("Pathfinder");
        let b_layer = self.layers.pop().unwrap_or_else(|| unreachable!());
        let a_layer = self.layers.pop().unwrap_or_else(|| unreachable!());
        let mask_a: Vec<u8> = a_layer.rgba.chunks_exact(4).map(|p| p[3]).collect();
        let mask_b: Vec<u8> = b_layer.rgba.chunks_exact(4).map(|p| p[3]).collect();
        let combined = Self::pathfinder_combine(&mask_a, &mask_b, op);
        let mut out = vec![0_u8; a_layer.rgba.len()];
        for (i, &m) in combined.iter().enumerate() {
            if m >= 128 {
                let o = i * 4;
                if a_layer.rgba[o + 3] >= 128 {
                    out[o..o + 4].copy_from_slice(&a_layer.rgba[o..o + 4]);
                } else {
                    out[o..o + 4].copy_from_slice(&b_layer.rgba[o..o + 4]);
                }
            }
        }
        self.layers.push(Layer {
            id: self.next_id,
            name: format!("Pathfinder ({op:?})"),
            visible: true,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            locked: false,
            rgba: out,
            mask: None,
            shape_meta: None,
            svg_path: None,
            offset_x: 0,
            offset_y: 0,
            original_rgba: None,
            text_data: None,
            tile_cache: Vec::new(),
        });
        self.next_id += 1;
        self.active_index = self.layers.len() - 1;
        true
    }

    /// Renders a directional linear gradient from `(x0, y0)` to `(x1, y1)` onto the active layer.
    pub fn fill_gradient_line(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        c0: [u8; 4],
        c1: [u8; 4],
    ) {
        self.fill_gradient_ex(x0, y0, x1, y1, c0, c1, 0);
    }

    /// Renders any of the 5 Photoshop gradient types (`0=Linear, 1=Radial, 2=Angle, 3=Reflected, 4=Diamond`)
    /// from `(x0, y0)` to `(x1, y1)` onto the active layer, respecting any active selection.
    pub fn fill_gradient_ex(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        c0: [u8; 4],
        c1: [u8; 4],
        mode: i32,
    ) {
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked {
            return;
        }
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let len_sq = len * len;
        let base_ang = dy.atan2(dx);
        let sel = self.selection.as_deref();
        for y in 0..self.height {
            for x in 0..self.width {
                let idx = (y as usize) * (self.width as usize) + (x as usize);
                if sel.and_then(|s| s.get(idx)).is_some_and(|&v| v < 128) {
                    continue;
                }
                let px = x as f32 - x0;
                let py = y as f32 - y0;
                let t = match mode {
                    1 => ((px * px + py * py).sqrt() / len).clamp(0.0, 1.0),
                    2 => {
                        let a = (py.atan2(px) - base_ang).rem_euclid(std::f32::consts::TAU);
                        (a / std::f32::consts::TAU).clamp(0.0, 1.0)
                    }
                    3 => ((px * dx + py * dy) / len_sq).abs().clamp(0.0, 1.0),
                    4 => ((px.abs() + py.abs()) / len).clamp(0.0, 1.0),
                    _ => ((px * dx + py * dy) / len_sq).clamp(0.0, 1.0),
                };
                let off = idx * 4;
                for c in 0..4 {
                    layer.rgba[off + c] =
                        clamp_u8(f32::from(c0[c]) * (1.0 - t) + f32::from(c1[c]) * t);
                }
            }
        }
    }

    /// Snaps `(px, py)` to the strongest luminance edge within `radius` pixels (for Magnetic Lasso).
    pub fn snap_magnetic_edge(&self, px: f32, py: f32, radius: i32) -> (f32, f32) {
        let Some(layer) = self.layers.get(self.active_index) else {
            return (px, py);
        };
        let (w, h) = (self.width as i32, self.height as i32);
        if w < 3 || h < 3 {
            return (px, py);
        }
        let cx = (px.round() as i32).clamp(1, w - 2);
        let cy = (py.round() as i32).clamp(1, h - 2);
        let r = radius.clamp(2, 16);
        let luma = |x: i32, y: i32| -> f32 {
            let o = ((y as usize) * (w as usize) + (x as usize)) * 4;
            0.299 * f32::from(layer.rgba[o])
                + 0.587 * f32::from(layer.rgba[o + 1])
                + 0.114 * f32::from(layer.rgba[o + 2])
        };
        let mut best_g = 18.0_f32;
        let mut best = (px, py);
        for y in (cy - r).max(1)..=(cy + r).min(h - 2) {
            for x in (cx - r).max(1)..=(cx + r).min(w - 2) {
                let gx = luma(x + 1, y) - luma(x - 1, y);
                let gy = luma(x, y + 1) - luma(x, y - 1);
                let g = gx.abs() + gy.abs();
                if g > best_g {
                    best_g = g;
                    best = (x as f32, y as f32);
                }
            }
        }
        best
    }

    /// Quick Selection brush: selects pixels inside `radius` around `(cx, cy)` whose color is within `tol` of center.
    pub fn quick_select_brush(
        &mut self,
        cx: u32,
        cy: u32,
        radius: u32,
        tol: u8,
        op: SelectionOp,
    ) -> usize {
        if cx >= self.width || cy >= self.height || radius == 0 {
            return 0;
        }
        let Some(layer) = self.layers.get(self.active_index) else {
            return 0;
        };
        let (w, h) = (self.width as usize, self.height as usize);
        let seed_o = ((cy as usize) * w + (cx as usize)) * 4;
        let sr = i32::from(layer.rgba[seed_o]);
        let sg = i32::from(layer.rgba[seed_o + 1]);
        let sb = i32::from(layer.rgba[seed_o + 2]);
        let tol_i = i32::from(tol).max(16);
        let r_i = radius as i32;
        let r_sq = (r_i * r_i) as f32;
        let mut mask = vec![0_u8; w * h];
        let y0 = (cy as i32 - r_i).max(0) as usize;
        let y1 = (cy as i32 + r_i).min(h as i32 - 1) as usize;
        let x0 = (cx as i32 - r_i).max(0) as usize;
        let x1 = (cx as i32 + r_i).min(w as i32 - 1) as usize;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d2 = ((x as i32 - cx as i32).pow(2) + (y as i32 - cy as i32).pow(2)) as f32;
                if d2 > r_sq {
                    continue;
                }
                let o = (y * w + x) * 4;
                let diff = (i32::from(layer.rgba[o]) - sr)
                    .abs()
                    .max((i32::from(layer.rgba[o + 1]) - sg).abs())
                    .max((i32::from(layer.rgba[o + 2]) - sb).abs());
                if diff <= tol_i {
                    mask[y * w + x] = 255;
                }
            }
        }
        self.combine_selection_mask(mask, op)
    }

    /// Background Eraser dab: erases pixels within `radius` matching `bg_sample` within `tol`.
    pub fn background_erase_dab(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        bg_sample: [u8; 4],
        tol: u8,
    ) {
        if self.layers.get(self.active_index).is_none_or(|l| l.locked) || radius <= 0.5 {
            return;
        }
        let active_sel = self.selection.as_deref();
        let (w, h) = (self.width as i32, self.height as i32);
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        let r = radius.ceil() as i32;
        let tol_i = i32::from(tol).max(12);
        let cx_i = cx.round() as i32;
        let cy_i = cy.round() as i32;
        for y in (cy_i - r).max(0)..=(cy_i + r).min(h - 1) {
            for x in (cx_i - r).max(0)..=(cx_i + r).min(w - 1) {
                let d = ((x as f32 - cx).hypot(y as f32 - cy)) / radius;
                if d > 1.0 {
                    continue;
                }
                let idx = (y as usize) * (w as usize) + (x as usize);
                if active_sel
                    .and_then(|s| s.get(idx))
                    .is_some_and(|&v| v < 128)
                {
                    continue;
                }
                let o = idx * 4;
                let diff = (i32::from(layer.rgba[o]) - i32::from(bg_sample[0]))
                    .abs()
                    .max((i32::from(layer.rgba[o + 1]) - i32::from(bg_sample[1])).abs())
                    .max((i32::from(layer.rgba[o + 2]) - i32::from(bg_sample[2])).abs());
                if diff <= tol_i + 10 {
                    let edge = if diff <= tol_i {
                        1.0
                    } else {
                        1.0 - (diff - tol_i) as f32 / 10.0
                    };
                    let falloff = (1.0 - d * d) * edge;
                    let old_a = f32::from(layer.rgba[o + 3]);
                    layer.rgba[o + 3] = (old_a * (1.0 - falloff)).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    /// Healing Brush dab: blends high-frequency texture from `(sx, sy)` onto `(dx, dy)` while preserving destination tone.
    pub fn healing_brush_dab(&mut self, dx: f32, dy: f32, sx: f32, sy: f32, radius: f32) {
        if self.layers.get(self.active_index).is_none_or(|l| l.locked) || radius <= 1.0 {
            return;
        }
        let (w, h) = (self.width as i32, self.height as i32);
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        let src = layer.rgba.clone();
        let r = radius.ceil() as i32;
        let dxi = dx.round() as i32;
        let dyi = dy.round() as i32;
        let off_x = sx.round() as i32 - dxi;
        let off_y = sy.round() as i32 - dyi;
        for y in (dyi - r).max(0)..=(dyi + r).min(h - 1) {
            for x in (dxi - r).max(0)..=(dxi + r).min(w - 1) {
                let dist = ((x as f32 - dx).hypot(y as f32 - dy)) / radius;
                if dist > 1.0 {
                    continue;
                }
                let sxx = (x + off_x).clamp(0, w - 1) as usize;
                let syy = (y + off_y).clamp(0, h - 1) as usize;
                let di = ((y as usize) * (w as usize) + (x as usize)) * 4;
                let si = (syy * (w as usize) + sxx) * 4;
                let wgt = (1.0 - dist * dist) * 0.75;
                for c in 0..3 {
                    let target = 0.7 * f32::from(src[si + c]) + 0.3 * f32::from(src[di + c]);
                    layer.rgba[di + c] =
                        clamp_u8(f32::from(src[di + c]) * (1.0 - wgt) + target * wgt);
                }
            }
        }
    }

    /// Bilinear inverse-mapped Free Transform (`Ctrl+T`) centered on `(width/2, height/2)`.
    #[must_use]
    pub fn transform_layer_rgba(
        width: u32,
        height: u32,
        src: &[u8],
        scale_x_pct: f32,
        scale_y_pct: f32,
        rot_deg: f32,
        flip_h: bool,
        flip_v: bool,
    ) -> Vec<u8> {
        let (w, h) = (width as usize, height as usize);
        let mut out = vec![0_u8; w * h * 4];
        if w == 0 || h == 0 || src.len() < w * h * 4 {
            return out;
        }
        let cx = (width as f32 - 1.0) * 0.5;
        let cy = (height as f32 - 1.0) * 0.5;
        let sx = (scale_x_pct / 100.0).max(0.05) * if flip_h { -1.0 } else { 1.0 };
        let sy = (scale_y_pct / 100.0).max(0.05) * if flip_v { -1.0 } else { 1.0 };
        let rad = (-rot_deg).to_radians();
        let (sin_a, cos_a) = rad.sin_cos();

        for y in 0..h {
            let dy = y as f32 - cy;
            for x in 0..w {
                let dx = x as f32 - cx;
                let rx = dx * cos_a - dy * sin_a;
                let ry = dx * sin_a + dy * cos_a;
                let u = rx / sx + cx;
                let v = ry / sy + cy;
                if u < 0.0 || v < 0.0 || u > (width - 1) as f32 || v > (height - 1) as f32 {
                    continue;
                }
                let x0 = (u.floor() as usize).min(w - 1);
                let y0 = (v.floor() as usize).min(h - 1);
                let x1 = (x0 + 1).min(w - 1);
                let y1 = (y0 + 1).min(h - 1);
                let fx = u - x0 as f32;
                let fy = v - y0 as f32;
                let i00 = (y0 * w + x0) * 4;
                let i10 = (y0 * w + x1) * 4;
                let i01 = (y1 * w + x0) * 4;
                let i11 = (y1 * w + x1) * 4;
                let di = (y * w + x) * 4;
                for c in 0..4 {
                    let top = f32::from(src[i00 + c]) * (1.0 - fx) + f32::from(src[i10 + c]) * fx;
                    let bot = f32::from(src[i01 + c]) * (1.0 - fx) + f32::from(src[i11 + c]) * fx;
                    out[di + c] = clamp_u8(top * (1.0 - fy) + bot * fy);
                }
            }
        }
        out
    }

    /// Pattern Stamp dab (`pattern_id`: 0=Checker, 1=Diagonal Stripes, 2=Polka Dots, 3=Fine Grain).
    #[allow(clippy::too_many_arguments)]
    pub fn pattern_stamp_dab(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        hardness: f32,
        opacity: f32,
        pattern_id: i32,
        fg: [u8; 4],
        bg: [u8; 4],
    ) {
        if self.layers.get(self.active_index).is_none_or(|l| l.locked) || radius <= 0.5 {
            return;
        }
        let active_sel = self.selection.as_deref();
        let (w, h) = (self.width as i32, self.height as i32);
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        let r = radius.ceil() as i32;
        let cx_i = cx.round() as i32;
        let cy_i = cy.round() as i32;
        let hard = hardness.clamp(0.05, 1.0);
        for y in (cy_i - r).max(0)..=(cy_i + r).min(h - 1) {
            for x in (cx_i - r).max(0)..=(cx_i + r).min(w - 1) {
                let d = ((x as f32 - cx).hypot(y as f32 - cy)) / radius;
                if d > 1.0 {
                    continue;
                }
                let idx = (y as usize) * (w as usize) + (x as usize);
                if active_sel
                    .and_then(|s| s.get(idx))
                    .is_some_and(|&v| v < 128)
                {
                    continue;
                }
                let edge = if d <= hard {
                    1.0
                } else {
                    1.0 - (d - hard) / (1.0 - hard).max(0.01)
                };
                let wgt = (edge * opacity).clamp(0.0, 1.0);
                let pat = match pattern_id {
                    1 => (x + y).rem_euclid(16) < 7,
                    2 => ((x.rem_euclid(16) - 8).pow(2) + (y.rem_euclid(16) - 8).pow(2)) <= 20,
                    3 => (x.wrapping_mul(374_761) ^ y.wrapping_mul(668_265)).trailing_zeros() >= 2,
                    _ => (((x / 12) + (y / 12)) & 1) == 0,
                };
                let col = if pat { fg } else { bg };
                let o = idx * 4;
                for c in 0..3 {
                    layer.rgba[o + c] = clamp_u8(
                        f32::from(layer.rgba[o + c]) * (1.0 - wgt) + f32::from(col[c]) * wgt,
                    );
                }
                layer.rgba[o + 3] = layer.rgba[o + 3].max(clamp_u8(255.0 * wgt));
            }
        }
    }

    /// Art History Brush dab (`History` sub 1): paints expressive directional swirls sampled from `original_rgba`.
    pub fn art_history_dab(
        &mut self,
        cx: f32,
        cy: f32,
        dx: f32,
        dy: f32,
        radius: f32,
        opacity: f32,
    ) {
        if self.layers.get(self.active_index).is_none_or(|l| l.locked) || radius <= 1.0 {
            return;
        }
        let active_sel = self.selection.as_deref();
        let (w, h) = (self.width as i32, self.height as i32);
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        let orig = layer
            .original_rgba
            .clone()
            .unwrap_or_else(|| layer.rgba.clone());
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let tx = dx / len;
        let ty = dy / len;
        let r = radius.ceil() as i32;
        let cx_i = cx.round() as i32;
        let cy_i = cy.round() as i32;
        let sample_x = (cx - tx * radius * 0.35).round().clamp(0.0, (w - 1) as f32) as usize;
        let sample_y = (cy - ty * radius * 0.35).round().clamp(0.0, (h - 1) as f32) as usize;
        let so = (sample_y * (w as usize) + sample_x) * 4;
        let sc = [orig[so], orig[so + 1], orig[so + 2], orig[so + 3]];
        for y in (cy_i - r).max(0)..=(cy_i + r).min(h - 1) {
            for x in (cx_i - r).max(0)..=(cx_i + r).min(w - 1) {
                let vx = x as f32 - cx;
                let vy = y as f32 - cy;
                let along = vx * tx + vy * ty;
                let perp = -vx * ty + vy * tx;
                let ell =
                    ((along / (radius * 1.15)).powi(2) + (perp / (radius * 0.45)).powi(2)).sqrt();
                if ell > 1.0 {
                    continue;
                }
                let idx = (y as usize) * (w as usize) + (x as usize);
                if active_sel
                    .and_then(|s| s.get(idx))
                    .is_some_and(|&v| v < 128)
                {
                    continue;
                }
                let wgt = (1.0 - ell) * opacity.clamp(0.05, 1.0);
                let o = idx * 4;
                for c in 0..4 {
                    layer.rgba[o + c] = clamp_u8(
                        f32::from(layer.rgba[o + c]) * (1.0 - wgt) + f32::from(sc[c]) * wgt,
                    );
                }
            }
        }
    }

    /// Mixer Brush dab (`Brush` sub 3): picks up canvas color into `reservoir` and smears wet pigment forward.
    pub fn mixer_brush_dab(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        hardness: f32,
        wet_mix: f32,
        reservoir: &mut [u8; 4],
    ) {
        if self.layers.get(self.active_index).is_none_or(|l| l.locked) || radius <= 0.5 {
            return;
        }
        let active_sel = self.selection.as_deref();
        let (w, h) = (self.width as i32, self.height as i32);
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        let cx_i = (cx.round() as i32).clamp(0, w - 1);
        let cy_i = (cy.round() as i32).clamp(0, h - 1);
        let center_o = ((cy_i as usize) * (w as usize) + (cx_i as usize)) * 4;
        let mix = wet_mix.clamp(0.05, 0.9);
        for c in 0..3 {
            reservoir[c] = clamp_u8(
                f32::from(reservoir[c]) * (1.0 - mix) + f32::from(layer.rgba[center_o + c]) * mix,
            );
        }
        let r = radius.ceil() as i32;
        let hard = hardness.clamp(0.05, 1.0);
        for y in (cy_i - r).max(0)..=(cy_i + r).min(h - 1) {
            for x in (cx_i - r).max(0)..=(cx_i + r).min(w - 1) {
                let d = ((x as f32 - cx).hypot(y as f32 - cy)) / radius;
                if d > 1.0 {
                    continue;
                }
                let idx = (y as usize) * (w as usize) + (x as usize);
                if active_sel
                    .and_then(|s| s.get(idx))
                    .is_some_and(|&v| v < 128)
                {
                    continue;
                }
                let edge = if d <= hard {
                    1.0
                } else {
                    1.0 - (d - hard) / (1.0 - hard).max(0.01)
                };
                let wgt = (edge * 0.65).clamp(0.0, 1.0);
                let o = idx * 4;
                for c in 0..3 {
                    layer.rgba[o + c] = clamp_u8(
                        f32::from(layer.rgba[o + c]) * (1.0 - wgt) + f32::from(reservoir[c]) * wgt,
                    );
                }
            }
        }
    }

    /// Multi-ring Patch / Remove Brush (`Healing` sub 3): smooth harmonic inward inpaint from surrounding border.
    pub fn multi_pass_inpaint_dab(&mut self, cx: u32, cy: u32, radius: u32) {
        if self.layers.get(self.active_index).is_none_or(|l| l.locked) || radius < 2 {
            return;
        }
        for _ in 0..3 {
            self.spot_heal(cx, cy, radius);
        }
    }

    /// Loads an alpha mask (0..=255 per pixel) directly into the active selection (used by Type Mask tools).
    pub fn set_selection_from_alpha(&mut self, alpha: &[u8]) -> usize {
        let len = (self.width as usize) * (self.height as usize);
        if alpha.len() < len {
            return 0;
        }
        let mask = alpha[..len].to_vec();
        let count = mask.iter().filter(|&&v| v >= 16).count();
        self.selection = if count > 0 { Some(mask) } else { None };
        count
    }

    /// Inverts RGB channels of the active layer (`Ctrl+I`), preserving alpha and selection.
    pub fn invert_active_layer(&mut self) -> bool {
        let Some(layer) = self.layers.get(self.active_index) else {
            return false;
        };
        if layer.locked {
            return false;
        }
        self.push_undo("Invert");
        let active_sel = self.selection.as_deref();
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return false;
        };
        for (i, px) in layer.rgba.chunks_exact_mut(4).enumerate() {
            if active_sel.and_then(|s| s.get(i)).is_some_and(|&v| v < 128) {
                continue;
            }
            px[0] = 255 - px[0];
            px[1] = 255 - px[1];
            px[2] = 255 - px[2];
        }
        true
    }

    /// Desaturates the active layer (`Ctrl+Shift+U`) using Rec. 709 luminance.
    pub fn desaturate_active_layer(&mut self) -> bool {
        let Some(layer) = self.layers.get(self.active_index) else {
            return false;
        };
        if layer.locked {
            return false;
        }
        self.push_undo("Desaturate");
        let active_sel = self.selection.as_deref();
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return false;
        };
        for (i, px) in layer.rgba.chunks_exact_mut(4).enumerate() {
            if active_sel.and_then(|s| s.get(i)).is_some_and(|&v| v < 128) {
                continue;
            }
            let luma = clamp_u8(
                0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2]),
            );
            px[0] = luma;
            px[1] = luma;
            px[2] = luma;
        }
        true
    }

    /// Renders a crisp linear gradient vertically or horizontally.
    pub fn fill_linear_gradient(&mut self, c0: [u8; 4], c1: [u8; 4], vertical: bool) {
        if vertical {
            self.fill_gradient_line(0.0, 0.0, 0.0, self.height as f32, c0, c1);
        } else {
            self.fill_gradient_line(0.0, 0.0, self.width as f32, 0.0, c0, c1);
        }
    }

    /// Draws a vector shape fitted inside drag bounding box `(x0, y0) → (x1, y1)`.
    pub fn draw_shape_bbox(
        &mut self,
        kind: ShapeKind,
        x0: u32,
        y0: u32,
        x1: u32,
        y1: u32,
        color: [u8; 4],
    ) {
        if self.width == 0 || self.height == 0 {
            return;
        }
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked {
            return;
        }
        let (lx, rx) = (x0.min(x1), x0.max(x1));
        let (ty, by) = (y0.min(y1), y0.max(y1));
        let (cx, cy) = ((lx + rx) as f32 * 0.5, (ty + by) as f32 * 0.5);
        let hw = ((rx - lx) as f32 * 0.5).max(4.0);
        let hh = ((by - ty) as f32 * 0.5).max(4.0);
        if matches!(kind, ShapeKind::Line) {
            draw_line(
                &mut layer.rgba,
                self.width,
                self.height,
                x0 as f32,
                y0 as f32,
                x1 as f32,
                y1 as f32,
                color,
                4,
            );
            layer.shape_meta = Some((kind, [color[0], color[1], color[2]]));
            return;
        }
        for y in ty.min(self.height)..=by.min(self.height.saturating_sub(1)) {
            for x in lx.min(self.width)..=rx.min(self.width.saturating_sub(1)) {
                let (px, py) = (x as f32, y as f32);
                let inside = match kind {
                    ShapeKind::Rect => true,
                    ShapeKind::RoundedRect { radius } => {
                        let r = radius.min(hw).min(hh);
                        let dx = (px - cx).abs() - (hw - r).max(0.0);
                        let dy = (py - cy).abs() - (hh - r).max(0.0);
                        dx.max(0.0).hypot(dy.max(0.0)) <= r
                    }
                    ShapeKind::Ellipse => {
                        ((px - cx) / hw).powi(2) + ((py - cy) / hh).powi(2) <= 1.0
                    }
                    ShapeKind::Triangle => {
                        let ny = (py - ty as f32) / (hh * 2.0);
                        ny >= 0.0 && ny <= 1.0 && (px - cx).abs() <= ny * hw
                    }
                    ShapeKind::Polygon { sides } => {
                        let nx = (px - cx) / hw;
                        let ny = (py - cy) / hh;
                        let ang = ny.atan2(nx);
                        let sector = std::f32::consts::TAU / sides.max(3) as f32;
                        let local = ((ang % sector) + sector) % sector - sector * 0.5;
                        nx.hypot(ny) * local.cos() <= 0.85
                    }
                    ShapeKind::Star { points } => {
                        let nx = (px - cx) / hw;
                        let ny = (py - cy) / hh;
                        let ang = ny.atan2(nx);
                        let r_wave = 0.45 + 0.55 * (ang * points.max(3) as f32).cos().abs();
                        nx.hypot(ny) <= r_wave
                    }
                    ShapeKind::Line => false,
                };
                if inside {
                    let off = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
                    layer.rgba[off..off + 4].copy_from_slice(&color);
                }
            }
        }
        layer.shape_meta = Some((kind, [color[0], color[1], color[2]]));
    }

    /// Convenience centered shape draw.
    pub fn draw_shape(&mut self, kind: ShapeKind, color: [u8; 4]) {
        let (w, h) = (self.width, self.height);
        self.draw_shape_bbox(kind, w / 4, h / 4, (w * 3) / 4, (h * 3) / 4, color);
    }

    /// Strokes a Pen path across anchor points onto the active layer and records SVG path data.
    pub fn stroke_pen_path(&mut self, pts: &[(f32, f32)], color: [u8; 4], width_px: i32) {
        if pts.len() < 2 {
            return;
        }
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked {
            return;
        }
        let mut d = format!("M {:.1} {:.1}", pts[0].0, pts[0].1);
        for pair in pts.windows(2) {
            draw_line(
                &mut layer.rgba,
                self.width,
                self.height,
                pair[0].0,
                pair[0].1,
                pair[1].0,
                pair[1].1,
                color,
                width_px.max(1),
            );
            let _ = write!(d, " L {:.1} {:.1}", pair[1].0, pair[1].1);
        }
        layer.svg_path = Some(d);
    }

    /// Fills a closed Pen path polygon onto the active layer and records SVG path data.
    pub fn fill_pen_path(&mut self, pts: &[(f32, f32)], color: [u8; 4]) {
        if pts.len() < 3 || self.layers.get(self.active_index).is_none_or(|l| l.locked) {
            return;
        }
        let old_sel = self.selection.take();
        self.select_polygon(pts);
        let mask = self.selection.take();
        self.selection = old_sel;
        let Some(m) = mask else { return };
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        for (i, &v) in m.iter().enumerate() {
            if v >= 128 {
                let o = i * 4;
                layer.rgba[o..o + 4].copy_from_slice(&color);
            }
        }
        let mut d = format!("M {:.1} {:.1}", pts[0].0, pts[0].1);
        for p in &pts[1..] {
            let _ = write!(d, " L {:.1} {:.1}", p.0, p.1);
        }
        d.push_str(" Z");
        layer.svg_path = Some(d);
    }

    /// Creates an editable Type Layer (Parley + Skrifa + tiny-skia) and selects it (undoable).
    pub fn add_text_layer(&mut self, data: crate::text_engine::TextLayerData) -> usize {
        let preview = data
            .text
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(18)
            .collect::<String>();
        let label = if preview.trim().is_empty() {
            "Type Layer".to_owned()
        } else {
            format!("T: {preview}")
        };
        let idx = self.add_layer(&label);
        let rgba = crate::text_engine::render_text_layer_rgba(&data, self.width, self.height);
        if let Some(l) = self.layers.get_mut(idx) {
            l.rgba.clone_from(&rgba);
            l.original_rgba = Some(rgba);
            l.text_data = Some(data);
        }
        idx
    }

    /// Re-renders the active Type Layer in place from `data`.
    pub fn update_active_text_layer(&mut self, data: crate::text_engine::TextLayerData) -> bool {
        if self.layers.get(self.active_index).is_none_or(|l| l.locked) {
            return false;
        }
        let rgba = crate::text_engine::render_text_layer_rgba(&data, self.width, self.height);
        let preview = data
            .text
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(18)
            .collect::<String>();
        if let Some(l) = self.layers.get_mut(self.active_index) {
            l.name = if preview.trim().is_empty() {
                "Type Layer".to_owned()
            } else {
                format!("T: {preview}")
            };
            l.rgba.clone_from(&rgba);
            l.original_rgba = Some(rgba);
            l.text_data = Some(data);
            true
        } else {
            false
        }
    }

    /// Finds the topmost visible editable Type Layer containing `(doc_x, doc_y)`.
    pub fn find_text_layer_at(&self, doc_x: f32, doc_y: f32) -> Option<usize> {
        for (idx, l) in self.layers.iter().enumerate().rev() {
            if !l.visible {
                continue;
            }
            if let Some(td) = &l.text_data {
                let bbox = crate::text_engine::measure_text_bbox(td);
                if crate::text_engine::point_in_text_box(td, bbox, doc_x, doc_y) {
                    return Some(idx);
                }
            }
        }
        None
    }

    /// Renders crisp anti-aliased text onto the active layer using Windows system TrueType font (`ab_glyph`).
    pub fn render_text_on_active(
        &mut self,
        text: &str,
        start_x: f32,
        start_y: f32,
        size_px: f32,
        color: [u8; 4],
    ) -> bool {
        if self.layers.get(self.active_index).is_none_or(|l| l.locked) {
            return false;
        }
        let font_paths = [
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
            r"C:\Windows\Fonts\consola.ttf",
        ];
        let Some(bytes) = font_paths.iter().find_map(|p| fs::read(p).ok()) else {
            return false;
        };
        let Ok(font) = FontRef::try_from_slice(&bytes) else {
            return false;
        };
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return false;
        };
        let scale = PxScale::from(size_px.max(12.0));
        let scaled = font.as_scaled(scale);
        let mut pen_x = start_x;
        let baseline = start_y + scaled.ascent();
        for ch in text.chars() {
            let gid = font.glyph_id(ch);
            let adv = scaled.h_advance(gid);
            let glyph = gid.with_scale_and_position(scale, point(pen_x, baseline));
            if let Some(outlined) = font.outline_glyph(glyph) {
                let bb = outlined.px_bounds();
                outlined.draw(|gx, gy, cov| {
                    let px = bb.min.x as i32 + gx as i32;
                    let py = bb.min.y as i32 + gy as i32;
                    if px >= 0 && px < self.width as i32 && py >= 0 && py < self.height as i32 {
                        let o = ((py as usize) * (self.width as usize) + (px as usize)) * 4;
                        let sa = cov * (f32::from(color[3]) / 255.0);
                        let da = f32::from(layer.rgba[o + 3]) / 255.0;
                        let oa = sa + da * (1.0 - sa);
                        if oa > 0.001 {
                            for c in 0..3 {
                                layer.rgba[o + c] = clamp_u8(
                                    (f32::from(color[c]) * sa
                                        + f32::from(layer.rgba[o + c]) * da * (1.0 - sa))
                                        / oa,
                                );
                            }
                            layer.rgba[o + 3] = clamp_u8(oa * 255.0);
                        }
                    }
                });
            }
            pen_x += adv;
        }
        true
    }

    /// Exports an SVG representation of vector shape & Pen path layers.
    pub fn export_svg(&self, path: &Path) -> Result<()> {
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n",
            self.width, self.height, self.width, self.height
        );
        let (cx, cy) = (self.width as f32 * 0.5, self.height as f32 * 0.5);
        let rad = self.width.min(self.height) as f32 * 0.28;
        for layer in &self.layers {
            if !layer.visible {
                continue;
            }
            if let Some(d) = &layer.svg_path {
                let _ = writeln!(
                    svg,
                    "  <path d=\"{d}\" fill=\"#f26b21\" stroke=\"#f26b21\" stroke-width=\"2\" opacity=\"{:.2}\"/>",
                    layer.opacity
                );
            } else if let Some((kind, rgb)) = &layer.shape_meta {
                let hex = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
                let elem = match kind {
                    ShapeKind::Rect => format!(
                        "  <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{hex}\" opacity=\"{:.2}\"/>\n",
                        cx - rad,
                        cy - rad * 0.72,
                        rad * 2.0,
                        rad * 1.44,
                        layer.opacity
                    ),
                    ShapeKind::RoundedRect { radius } => format!(
                        "  <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{radius:.1}\" fill=\"{hex}\" opacity=\"{:.2}\"/>\n",
                        cx - rad,
                        cy - rad * 0.72,
                        rad * 2.0,
                        rad * 1.44,
                        layer.opacity
                    ),
                    ShapeKind::Ellipse => format!(
                        "  <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{rad:.1}\" fill=\"{hex}\" opacity=\"{:.2}\"/>\n",
                        layer.opacity
                    ),
                    _ => format!(
                        "  <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{:.1}\" fill=\"{hex}\" opacity=\"{:.2}\"/>\n",
                        rad * 0.85,
                        layer.opacity
                    ),
                };
                svg.push_str(&elem);
            }
        }
        svg.push_str("</svg>\n");
        fs::write(path, svg).map_err(|e| CodecError::Decode {
            path: path.to_path_buf(),
            message: e.to_string(),
        })
    }

    /// Saves this document losslessly as an `.rpx` directory bundle (`manifest.json` + layer PNGs).
    pub fn save_rpx(&self, rpx_dir: &Path) -> Result<()> {
        fs::create_dir_all(rpx_dir).map_err(|e| CodecError::Decode {
            path: rpx_dir.to_path_buf(),
            message: e.to_string(),
        })?;
        let mut manifest_layers = Vec::with_capacity(self.layers.len());
        for (i, l) in self.layers.iter().enumerate() {
            let fname = format!("layer_{i:03}.png");
            let lpath = rpx_dir.join(&fname);
            let Some(img) =
                ImageBuffer::<Rgba<u8>, _>::from_raw(self.width, self.height, l.rgba.clone())
            else {
                return Err(CodecError::Decode {
                    path: lpath,
                    message: "invalid layer buffer".to_owned(),
                });
            };
            img.save_with_format(&lpath, ImgFmt::Png)
                .map_err(|e| CodecError::Decode {
                    path: lpath,
                    message: e.to_string(),
                })?;
            let mask_file = if let Some(m) = &l.mask {
                let mname = format!("mask_{i:03}.png");
                let mpath = rpx_dir.join(&mname);
                if let Some(mimg) =
                    ImageBuffer::<image::Luma<u8>, _>::from_raw(self.width, self.height, m.clone())
                {
                    let _ = mimg.save_with_format(&mpath, ImgFmt::Png);
                    Some(mname)
                } else {
                    None
                }
            } else {
                None
            };
            manifest_layers.push(RpxLayerMeta {
                id: l.id,
                name: l.name.clone(),
                file: fname,
                visible: l.visible,
                opacity: l.opacity,
                blend_mode_idx: blend_mode_to_index(l.blend_mode),
                locked: l.locked,
                offset_x: l.offset_x,
                offset_y: l.offset_y,
                mask_file,
                svg_path: l.svg_path.clone(),
                text_data: l.text_data.clone(),
            });
        }
        // Clean up stale higher-numbered layer PNGs when layer count shrinks.
        if let Ok(rd) = fs::read_dir(rpx_dir) {
            for ent in rd.filter_map(core::result::Result::ok) {
                let name = ent.file_name().to_string_lossy().into_owned();
                if (name.starts_with("layer_") || name.starts_with("mask_"))
                    && Path::new(&name)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
                    && !manifest_layers
                        .iter()
                        .any(|m| m.file == name || m.mask_file.as_deref() == Some(name.as_str()))
                {
                    let _ = fs::remove_file(ent.path());
                }
            }
        }
        let manifest = RpxManifest {
            format: "rustyphotos-rpx".to_owned(),
            version: 1,
            width: self.width,
            height: self.height,
            used_ai_or_inpaint: self.used_ai_or_inpaint,
            active_index: self.active_index,
            fg_color: self.fg_color,
            bg_color: self.bg_color,
            layers: manifest_layers,
        };
        let json = serde_json::to_string_pretty(&manifest).map_err(|e| CodecError::Decode {
            path: rpx_dir.to_path_buf(),
            message: e.to_string(),
        })?;
        let mpath = rpx_dir.join("manifest.json");
        fs::write(&mpath, json).map_err(|e| CodecError::Decode {
            path: mpath,
            message: e.to_string(),
        })
    }

    /// Validates that a manifest filename is strictly a single normal filename (no path traversal).
    fn validate_rpx_entry_path(rpx_dir: &Path, entry: &str) -> Result<std::path::PathBuf> {
        let rel = Path::new(entry);
        let mut comps = rel.components();
        let valid = matches!(comps.next(), Some(std::path::Component::Normal(_)))
            && comps.next().is_none()
            && !entry.contains(':')
            && !entry.contains('/')
            && !entry.contains('\\');
        if !valid {
            return Err(CodecError::Decode {
                path: rpx_dir.join(entry),
                message: format!("Rejected unsafe .rpx filename: {entry}"),
            });
        }
        Ok(rpx_dir.join(rel))
    }

    /// Loads a `.rpx` project bundle back into a [`LayerStack`] with strict path & dimension guards.
    pub fn load_rpx(rpx_dir: &Path) -> Result<Self> {
        let mpath = rpx_dir.join("manifest.json");
        let raw = fs::read_to_string(&mpath).map_err(|e| CodecError::Decode {
            path: mpath.clone(),
            message: e.to_string(),
        })?;
        let manifest: RpxManifest = serde_json::from_str(&raw).map_err(|e| CodecError::Decode {
            path: mpath.clone(),
            message: e.to_string(),
        })?;
        if manifest.version > 1 {
            return Err(CodecError::Decode {
                path: mpath.clone(),
                message: format!("Unsupported .rpx version: {}", manifest.version),
            });
        }
        let dims = rustyphotos_contracts::Dimensions::try_new(
            manifest.width,
            manifest.height,
            rustyphotos_contracts::DEFAULT_MAX_DECODE_PIXELS,
        )
        .map_err(|e| CodecError::Decode {
            path: mpath,
            message: e.to_string(),
        })?;
        let mut layers = Vec::with_capacity(manifest.layers.len());
        let mut max_id = 1_u64;
        for lm in manifest.layers {
            let lpath = Self::validate_rpx_entry_path(rpx_dir, &lm.file)?;
            let probe = image::ImageReader::open(&lpath)
                .map_err(|e| CodecError::Decode {
                    path: lpath.clone(),
                    message: e.to_string(),
                })?
                .into_dimensions()
                .map_err(|e| CodecError::Decode {
                    path: lpath.clone(),
                    message: e.to_string(),
                })?;
            if probe != (dims.width(), dims.height()) {
                return Err(CodecError::Decode {
                    path: lpath,
                    message: format!(
                        "Layer dimensions {:?} do not match manifest {:?}",
                        probe,
                        (dims.width(), dims.height())
                    ),
                });
            }
            let dyn_img = image::open(&lpath).map_err(|e| CodecError::Decode {
                path: lpath,
                message: e.to_string(),
            })?;
            let rgba = dyn_img.to_rgba8().into_raw();
            let mask = if let Some(ref mf) = lm.mask_file {
                let mpath = Self::validate_rpx_entry_path(rpx_dir, mf)?;
                image::open(&mpath)
                    .ok()
                    .filter(|im| (im.width(), im.height()) == (dims.width(), dims.height()))
                    .map(|im| im.to_luma8().into_raw())
            } else {
                None
            };
            max_id = max_id.max(lm.id.saturating_add(1));
            let orig_opt = Some(rgba.clone());
            layers.push(Layer {
                id: lm.id,
                name: lm.name,
                visible: lm.visible,
                opacity: lm.opacity.clamp(0.0, 1.0),
                blend_mode: blend_mode_from_index(lm.blend_mode_idx),
                locked: lm.locked,
                rgba,
                mask,
                shape_meta: None,
                svg_path: lm.svg_path,
                offset_x: lm.offset_x,
                offset_y: lm.offset_y,
                original_rgba: orig_opt,
                text_data: lm.text_data,
                tile_cache: Vec::new(),
            });
        }
        let orig = layers.first().map_or_else(Vec::new, |l| l.rgba.clone());
        let active_idx = manifest.active_index.min(layers.len().saturating_sub(1));
        Ok(Self {
            width: dims.width(),
            height: dims.height(),
            layers,
            active_index: active_idx,
            selection: None,
            original_rgba: orig,
            fg_color: manifest.fg_color,
            bg_color: manifest.bg_color,
            used_ai_or_inpaint: manifest.used_ai_or_inpaint,
            next_id: max_id,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            stroke_cov: None,
        })
    }
}

fn draw_line(
    buf: &mut [u8],
    w: u32,
    h: u32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    color: [u8; 4],
    thickness: i32,
) {
    let dist = (x1 - x0).hypot(y1 - y0);
    if !dist.is_finite() {
        return;
    }
    let steps = dist.ceil().max(1.0) as usize;
    let r = (thickness / 2).max(0);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let px = (x0 + (x1 - x0) * t).round() as i32;
        let py = (y0 + (y1 - y0) * t).round() as i32;
        for dy in -r..=r {
            for dx in -r..=r {
                let (xx, yy) = (px + dx, py + dy);
                if xx >= 0 && xx < w as i32 && yy >= 0 && yy < h as i32 {
                    let o = ((yy as usize) * (w as usize) + (xx as usize)) * 4;
                    buf[o..o + 4].copy_from_slice(&color);
                }
            }
        }
    }
}

fn draw_rect_outline(
    buf: &mut [u8],
    w: u32,
    h: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    color: [u8; 4],
) {
    let (lx, rx) = (x0.min(x1), x0.max(x1));
    let (ty, by) = (y0.min(y1), y0.max(y1));
    draw_line(
        buf, w, h, lx as f32, ty as f32, rx as f32, ty as f32, color, 2,
    );
    draw_line(
        buf, w, h, lx as f32, by as f32, rx as f32, by as f32, color, 2,
    );
    draw_line(
        buf, w, h, lx as f32, ty as f32, lx as f32, by as f32, color, 2,
    );
    draw_line(
        buf, w, h, rx as f32, ty as f32, rx as f32, by as f32, color, 2,
    );
}

fn draw_filled_circle(
    buf: &mut [u8],
    w: u32,
    h: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    color: [u8; 4],
) {
    let r = radius.ceil() as i32;
    for py in (cy as i32 - r).max(0)..=(cy as i32 + r).min(h as i32 - 1) {
        for px in (cx as i32 - r).max(0)..=(cx as i32 + r).min(w as i32 - 1) {
            if (px as f32 - cx).hypot(py as f32 - cy) <= radius {
                let o = ((py as usize) * (w as usize) + (px as usize)) * 4;
                buf[o..o + 4].copy_from_slice(&color);
            }
        }
    }
}

fn draw_circle_outline(
    buf: &mut [u8],
    w: u32,
    h: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    color: [u8; 4],
) {
    let steps = (radius * std::f32::consts::TAU).ceil().max(24.0) as usize;
    for i in 0..steps {
        let ang = (i as f32 / steps as f32) * std::f32::consts::TAU;
        let px = (cx + radius * ang.cos()).round() as i32;
        let py = (cy + radius * ang.sin()).round() as i32;
        if px >= 0 && px < w as i32 && py >= 0 && py < h as i32 {
            let o = ((py as usize) * (w as usize) + (px as usize)) * 4;
            buf[o..o + 4].copy_from_slice(&color);
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct RpxManifest {
    format: String,
    version: u32,
    width: u32,
    height: u32,
    used_ai_or_inpaint: bool,
    #[serde(default)]
    active_index: usize,
    #[serde(default = "default_fg_color")]
    fg_color: [u8; 4],
    #[serde(default = "default_bg_color")]
    bg_color: [u8; 4],
    layers: Vec<RpxLayerMeta>,
}

fn default_fg_color() -> [u8; 4] {
    [242, 107, 33, 255]
}

fn default_bg_color() -> [u8; 4] {
    [255, 255, 255, 255]
}

#[derive(Debug, Serialize, Deserialize)]
struct RpxLayerMeta {
    id: u64,
    name: String,
    file: String,
    visible: bool,
    opacity: f32,
    blend_mode_idx: i32,
    locked: bool,
    #[serde(default)]
    offset_x: i32,
    #[serde(default)]
    offset_y: i32,
    #[serde(default)]
    mask_file: Option<String>,
    #[serde(default)]
    svg_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text_data: Option<crate::text_engine::TextLayerData>,
}

/// Summary parsed read-only from a Photoshop `.psd` file.
#[derive(Debug, Clone)]
pub struct PsdInspection {
    /// Document width in pixels.
    pub width: u32,
    /// Document height in pixels.
    pub height: u32,
    /// Channel count (3=RGB, 4=CMYK/RGBA).
    pub channels: u16,
    /// Bit depth per channel (8, 16, 32).
    pub depth: u16,
    /// Color mode label.
    pub color_mode: &'static str,
    /// Layer count reported in header.
    pub layer_count: usize,
    /// Layer names extracted (when available).
    pub layer_names: Vec<String>,
    /// Honest list of unsupported PSD features.
    pub unsupported_notes: Vec<String>,
}

/// Inspects a `.psd` file safely (read-only, never panics on malformed bytes).
pub fn inspect_psd_bytes(bytes: &[u8]) -> Result<PsdInspection> {
    let dummy = Path::new("document.psd");
    if bytes.len() < 26 || &bytes[0..4] != b"8BPS" {
        return Err(CodecError::Decode {
            path: dummy.to_path_buf(),
            message: "Invalid PSD signature (expected 8BPS)".to_owned(),
        });
    }
    let version = u16::from_be_bytes([bytes[4], bytes[5]]);
    let channels = u16::from_be_bytes([bytes[12], bytes[13]]);
    let height = u32::from_be_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]);
    let width = u32::from_be_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]);
    let depth = u16::from_be_bytes([bytes[22], bytes[23]]);
    let mode_num = u16::from_be_bytes([bytes[24], bytes[25]]);
    let color_mode = match mode_num {
        0 => "Bitmap",
        1 => "Grayscale",
        2 => "Indexed",
        3 => "RGB",
        4 => "CMYK",
        7 => "Multichannel",
        8 => "Duotone",
        9 => "Lab",
        _ => "Unknown",
    };
    let mut unsupported = Vec::new();
    if version != 1 {
        unsupported.push("PSB (Large Document Format v2) preview-only".to_owned());
    }
    if depth != 8 {
        unsupported.push(format!("{depth}-bit depth flattened to 8-bit on preview"));
    }
    if mode_num != 3 {
        unsupported.push(format!("Color mode '{color_mode}' has partial fidelity"));
    }
    let mut layer_count = 0_usize;
    if bytes.len() > 34 {
        let cm_len = u32::from_be_bytes([bytes[26], bytes[27], bytes[28], bytes[29]]) as usize;
        let ir_off = 30_usize.saturating_add(cm_len);
        if ir_off + 4 <= bytes.len() {
            let ir_len = u32::from_be_bytes([
                bytes[ir_off],
                bytes[ir_off + 1],
                bytes[ir_off + 2],
                bytes[ir_off + 3],
            ]) as usize;
            let lm_off = ir_off.saturating_add(4).saturating_add(ir_len);
            if lm_off + 10 <= bytes.len() {
                layer_count = usize::from(
                    i16::from_be_bytes([bytes[lm_off + 8], bytes[lm_off + 9]]).unsigned_abs(),
                );
                if layer_count > 0 {
                    unsupported.push("PSD layer styles, smart objects & adjustment layers are read-only metadata".to_owned());
                }
            }
        }
    }
    Ok(PsdInspection {
        width,
        height,
        channels,
        depth,
        color_mode,
        layer_count,
        layer_names: Vec::new(),
        unsupported_notes: unsupported,
    })
}

/// Writes a valid pure-Rust single-image PDF 1.4 file (JPEG DCTDecode XObject).
pub fn export_image_pdf(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    let Some(buf) = ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, rgba.to_vec()) else {
        return Err(CodecError::Decode {
            path: path.to_path_buf(),
            message: "invalid RGBA buffer".to_owned(),
        });
    };
    let mut jpeg = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut jpeg);
    DynamicImage::ImageRgba8(buf)
        .to_rgb8()
        .write_to(&mut cursor, ImgFmt::Jpeg)
        .map_err(|e| CodecError::Decode {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
    let mut pdf = Vec::new();
    let mut offsets = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let push_obj = |pdf: &mut Vec<u8>, offsets: &mut Vec<usize>, num: u32, body: &[u8]| {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    };
    push_obj(
        &mut pdf,
        &mut offsets,
        1,
        b"<< /Type /Catalog /Pages 2 0 R >>",
    );
    push_obj(
        &mut pdf,
        &mut offsets,
        2,
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    );
    let page_dict = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>"
    );
    push_obj(&mut pdf, &mut offsets, 3, page_dict.as_bytes());
    offsets.push(pdf.len());
    pdf.extend_from_slice(format!("4 0 obj\n<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n", jpeg.len()).as_bytes());
    pdf.extend_from_slice(&jpeg);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");
    let content = format!("q {width} 0 0 {height} 0 0 cm /Im0 Do Q");
    let c_obj = format!(
        "<< /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    );
    push_obj(&mut pdf, &mut offsets, 5, c_obj.as_bytes());
    let xref_pos = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    fs::write(path, pdf).map_err(|e| CodecError::Decode {
        path: path.to_path_buf(),
        message: e.to_string(),
    })
}

/// Writes a valid pure-Rust multi-line plain-text Forensic Report PDF 1.4 file.
pub fn export_text_report_pdf(path: &Path, title: &str, report_text: &str) -> Result<()> {
    let mut stream = String::from("BT\n/F1 12 Tf\n40 760 Td\n");
    let _ = writeln!(
        stream,
        "({}) Tj\n/F1 8 Tf\n0 -20 Td\n11 TL",
        pdf_escape(title)
    );
    for line in report_text.lines().take(62) {
        let truncated: String = line.chars().take(102).collect();
        let _ = writeln!(stream, "({}) Tj T*", pdf_escape(&truncated));
    }
    stream.push_str("ET\n");
    let mut pdf = Vec::new();
    let mut offsets = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let push_obj = |pdf: &mut Vec<u8>, offsets: &mut Vec<usize>, num: u32, body: &[u8]| {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    };
    push_obj(
        &mut pdf,
        &mut offsets,
        1,
        b"<< /Type /Catalog /Pages 2 0 R >>",
    );
    push_obj(
        &mut pdf,
        &mut offsets,
        2,
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    );
    push_obj(&mut pdf, &mut offsets, 3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>");
    push_obj(
        &mut pdf,
        &mut offsets,
        4,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>",
    );
    let c_body = format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len());
    push_obj(&mut pdf, &mut offsets, 5, c_body.as_bytes());
    let xref_pos = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    fs::write(path, pdf).map_err(|e| CodecError::Decode {
        path: path.to_path_buf(),
        message: e.to_string(),
    })
}

fn pdf_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => out.push(' '),
        }
    }
    out
}

#[inline]
fn clamp_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_27_blend_modes_roundtrip_and_multiply() {
        assert_eq!(BLEND_MODE_NAMES.len(), 27);
        for i in 0..27 {
            assert_eq!(blend_mode_to_index(blend_mode_from_index(i)), i);
        }
        let m = blend_rgb((0.5, 0.5, 0.5), (0.5, 0.5, 0.5), BlendMode::Multiply, 0);
        assert!((m.0 - 0.25).abs() < 0.001);
        let d = blend_rgb((0.8, 0.2, 0.4), (0.3, 0.7, 0.4), BlendMode::Difference, 0);
        assert!((d.0 - 0.5).abs() < 0.001);
    }

    #[test]
    fn interactive_tools_work_for_real() {
        let mut stack =
            LayerStack::from_background(32, 32, vec![120, 120, 120, 255].repeat(32 * 32));
        // Stroke segment leaves no gap
        stack.push_undo("Brush");
        stack.stroke_segment(
            2.0,
            10.0,
            20.0,
            10.0,
            2.0,
            0.9,
            1.0,
            [255, 0, 0, 255],
            false,
            false,
        );
        assert_eq!(stack.layers[0].rgba[(10 * 32 + 12) * 4], 255);
        // History brush restores original pixel
        stack.history_brush_dab(12.0, 10.0, 3.0, 1.0);
        assert!(stack.layers[0].rgba[(10 * 32 + 12) * 4] < 160);
        // Clone stamp copies pixel
        stack.clone_dab(25.0, 25.0, 5.0, 10.0, 2.0, 1.0);
        assert!(stack.layers[0].rgba[(25 * 32 + 25) * 4] > 200);
        // Marquee + Lasso + Invert
        stack.select_marquee(2, 2, 10, 10, 0);
        assert!(
            stack
                .selection
                .as_ref()
                .is_some_and(|s| s[5 * 32 + 5] == 255)
        );
        stack.invert_selection();
        assert!(stack.selection.as_ref().is_some_and(|s| s[5 * 32 + 5] == 0));
        stack.select_polygon(&[(2.0, 2.0), (14.0, 2.0), (8.0, 14.0)]);
        assert!(
            stack
                .selection
                .as_ref()
                .is_some_and(|s| s[5 * 32 + 8] == 255)
        );
        // Move layer
        stack.translate_active_layer(2, 0);
        // Crop all layers + Undo restores exact dimensions
        assert!(stack.crop_all_layers(0, 0, 16, 16));
        assert_eq!((stack.width, stack.height), (16, 16));
        assert!(stack.undo().is_some());
        assert_eq!((stack.width, stack.height), (32, 32));
        // Pathfinder top 2 layers
        stack.add_layer("Shape A");
        stack.draw_shape_bbox(ShapeKind::Rect, 2, 2, 14, 14, [255, 0, 0, 255]);
        stack.add_layer("Shape B");
        stack.draw_shape_bbox(ShapeKind::Rect, 8, 8, 20, 20, [0, 0, 255, 255]);
        assert!(stack.apply_pathfinder_top_two(PathfinderOp::Subtract));
        // Pen path stroke
        stack.stroke_pen_path(&[(2.0, 2.0), (20.0, 20.0)], [0, 255, 0, 255], 2);
        assert!(
            stack
                .layers
                .last()
                .and_then(|l| l.svg_path.as_ref())
                .is_some()
        );
        // Flood fill / Magic erase
        let n = stack.flood_fill_or_erase(0, 0, 5, [0, 0, 0, 0], true);
        assert!(n > 0);
    }

    #[test]
    fn selection_copy_cut_paste_in_place_and_dodge_burn() {
        let mut stack = LayerStack::from_background(20, 20, vec![100, 100, 100, 255].repeat(400));
        // Dodge visibly lifts even pure black pixels!
        stack.layers[0].rgba[0] = 0;
        stack.layers[0].rgba[1] = 0;
        stack.layers[0].rgba[2] = 0;
        stack.tone_dab(0.0, 0.0, 3.0, 0.5, true, false);
        assert!(stack.layers[0].rgba[0] > 20, "Dodge must lift pure black!");
        // Burn visibly darkens white pixels!
        stack.layers[0].rgba[10 * 4] = 255;
        stack.tone_dab(10.0, 0.0, 3.0, 0.5, false, false);
        assert!(
            stack.layers[0].rgba[10 * 4] < 220,
            "Burn must darken white!"
        );
        // Select -> Cut -> Paste in Place restores exact origin coordinate!
        stack.select_marquee(4, 4, 8, 8, 0);
        let clip = stack.cut_selection().expect("cut");
        assert_eq!((clip.origin_x, clip.origin_y), (4, 4));
        assert_eq!(stack.layers[0].rgba[(5 * 20 + 5) * 4 + 3], 0);
        let pasted_idx = stack.paste_clipboard(&clip, true);
        assert_eq!(stack.layers[pasted_idx].rgba[(5 * 20 + 5) * 4 + 3], 255);
        assert!(stack.undo().is_some());
        stack.select_all();
        assert!(
            stack
                .selection
                .as_ref()
                .is_some_and(|s| s.len() == 400 && s.iter().all(|&v| v == 255))
        );
    }

    #[test]
    fn pathfinder_boolean_ops_work() {
        let a = vec![255, 255, 0, 0];
        let b = vec![255, 0, 255, 0];
        assert_eq!(
            LayerStack::pathfinder_combine(&a, &b, PathfinderOp::Union),
            vec![255, 255, 255, 0]
        );
        assert_eq!(
            LayerStack::pathfinder_combine(&a, &b, PathfinderOp::Subtract),
            vec![0, 255, 0, 0]
        );
        assert_eq!(
            LayerStack::pathfinder_combine(&a, &b, PathfinderOp::Intersect),
            vec![255, 0, 0, 0]
        );
        assert_eq!(
            LayerStack::pathfinder_combine(&a, &b, PathfinderOp::Exclude),
            vec![0, 255, 255, 0]
        );
    }

    #[test]
    fn rpx_save_load_and_pdf_export_work() {
        let dir = std::env::temp_dir().join("rustyphotos_rpx_unit_test_v2");
        let _ = fs::remove_dir_all(&dir);
        let stack = LayerStack::from_background(4, 4, vec![200, 100, 50, 255].repeat(16));
        stack.save_rpx(&dir).expect("save_rpx");
        let loaded = LayerStack::load_rpx(&dir).expect("load_rpx");
        assert_eq!(loaded.width, 4);
        assert_eq!(loaded.layers.len(), 1);
        let pdf = dir.join("out.pdf");
        export_image_pdf(&pdf, 4, 4, &loaded.composite_rgba()).expect("export_pdf");
        assert!(fs::read(&pdf).expect("read").starts_with(b"%PDF-1.4"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn psd_parser_handles_header_and_rejects_bad_magic() {
        assert!(inspect_psd_bytes(b"NOPE").is_err());
        let mut fake = vec![0_u8; 40];
        fake[0..4].copy_from_slice(b"8BPS");
        fake[4..6].copy_from_slice(&1_u16.to_be_bytes());
        fake[12..14].copy_from_slice(&3_u16.to_be_bytes());
        fake[14..18].copy_from_slice(&1080_u32.to_be_bytes());
        fake[18..22].copy_from_slice(&1920_u32.to_be_bytes());
        fake[22..24].copy_from_slice(&8_u16.to_be_bytes());
        fake[24..26].copy_from_slice(&3_u16.to_be_bytes());
        let info = inspect_psd_bytes(&fake).expect("psd");
        assert_eq!(
            (info.width, info.height, info.color_mode),
            (1920, 1080, "RGB")
        );
    }

    #[test]
    fn history_brush_tracks_moved_layer_offset() {
        // 16x1 canvas where each pixel x has red = x * 10, green = 0, blue = 0, alpha = 255
        let mut orig = Vec::with_capacity(16 * 4);
        for x in 0..16_u8 {
            orig.extend_from_slice(&[x * 10, 0, 0, 255]);
        }
        let mut stack = LayerStack::from_background(16, 1, orig);
        // Move layer right by +5 pixels
        stack.push_undo("Move");
        stack.translate_active_layer(5, 0);
        // Paint green over the moved pixel at x=7 (which originally lived at x=2 -> R=20)
        stack.layers[0].rgba[7 * 4..7 * 4 + 4].copy_from_slice(&[0, 255, 0, 255]);

        // 1. History brush at moved location x=7 MUST restore original pixel x=2 (R=20, NOT x=7 R=70!)
        stack.history_brush_dab(7.0, 0.0, 1.0, 1.0);
        let r_at_7 = stack.layers[0].rgba[7 * 4];
        assert_eq!(
            r_at_7, 20,
            "expected shifted original pixel R=20, got {r_at_7}"
        );

        // 2. History brush in empty vacated canvas area x=2 MUST stay transparent (no ghost reveal!)
        stack.history_brush_dab(2.0, 0.0, 1.0, 1.0);
        assert_eq!(
            stack.layers[0].rgba[2 * 4 + 3],
            0,
            "vacated area must remain transparent"
        );

        // 3. Undo Move restores offset back to (0, 0)
        let _ = stack.undo();
        assert_eq!((stack.layers[0].offset_x, stack.layers[0].offset_y), (0, 0));

        // 4. Blank New Layer MUST NOT reveal Background pixels when brushed with History Brush!
        let blank_idx = stack.add_layer("Blank");
        stack.history_brush_dab(4.0, 0.0, 3.0, 1.0);
        assert_eq!(
            stack.layers[blank_idx].rgba[4 * 4 + 3],
            0,
            "blank layer must never reveal Background pixels under History Brush"
        );

        // 5. Pasted cutout moved +6px restores ONLY cutout's own moved pixels, NEVER Background!
        let clip = SelectionClipboard {
            width: 3,
            height: 1,
            origin_x: 0,
            origin_y: 0,
            rgba: vec![
                100, 10, 10, 255, // cutout x=0
                150, 10, 10, 255, // cutout x=1
                200, 10, 10, 255, // cutout x=2
            ],
        };
        let p_idx = stack.paste_clipboard(&clip, true);
        stack.translate_active_layer(6, 0); // cutout now occupies x=6,7,8
        stack.layers[p_idx].rgba[7 * 4..7 * 4 + 4].copy_from_slice(&[0, 255, 0, 255]);
        stack.history_brush_dab(7.0, 0.0, 1.0, 1.0);
        assert_eq!(
            stack.layers[p_idx].rgba[7 * 4],
            150,
            "moved pasted cutout must restore its own shifted pixel (R=150)"
        );
        stack.history_brush_dab(1.0, 0.0, 1.0, 1.0);
        assert_eq!(
            stack.layers[p_idx].rgba[7], 0,
            "empty area on pasted layer must NEVER reveal Background pixels"
        );
    }

    #[test]
    fn rpx_rejects_path_traversal_and_locked_layer_blocks_edits() {
        let dir = std::env::temp_dir().join("rustyphotos_rpx_bounty_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let bad_manifest = serde_json::json!({
            "version": 1,
            "width": 4,
            "height": 4,
            "layers": [{
                "id": 1,
                "name": "evil",
                "visible": true,
                "opacity": 1.0,
                "blend_mode": "Normal",
                "locked": false,
                "file": "../outside.png"
            }]
        });
        fs::write(
            dir.join("manifest.json"),
            serde_json::to_string(&bad_manifest).expect("j"),
        )
        .expect("w");
        assert!(LayerStack::load_rpx(&dir).is_err());
        let _ = fs::remove_dir_all(&dir);

        // Locked layer blocks cut_selection and flood_fill_or_erase without pushing undo.
        let mut s = LayerStack::from_background(4, 4, vec![255; 4 * 4 * 4]);
        s.select_all();
        s.layers[0].locked = true;
        let undo_before = s.history_labels().len();
        assert!(s.cut_selection().is_none());
        assert_eq!(s.flood_fill_or_erase(0, 0, 10, [0, 0, 0, 255], false), 0);
        assert_eq!(s.history_labels().len(), undo_before);
    }

    #[test]
    fn rpx_preserves_editable_text_layer_roundtrip() {
        let dir = std::env::temp_dir().join("rustyphotos_rpx_text_test");
        let _ = fs::remove_dir_all(&dir);
        let mut s = LayerStack::from_background(240, 120, vec![20; 240 * 120 * 4]);
        let td = crate::text_engine::TextLayerData {
            text: "বাংলা Test".to_owned(),
            x: 20.0,
            y: 20.0,
            size_px: 32.0,
            outline_width: 2.0,
            warp_style: crate::text_engine::TextWarpStyle::Arc,
            ..Default::default()
        };
        s.add_text_layer(td.clone());
        s.save_rpx(&dir).expect("save rpx");
        let loaded = LayerStack::load_rpx(&dir).expect("load rpx");
        let saved_td = loaded.layers[1]
            .text_data
            .as_ref()
            .expect("text_data preserved");
        assert_eq!(saved_td.text, "বাংলা Test");
        assert_eq!(saved_td.warp_style, crate::text_engine::TextWarpStyle::Arc);
        assert!((saved_td.outline_width - 2.0).abs() < 0.01);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn per_stroke_coverage_caps_at_opacity_and_builds_with_flow() {
        let mut s = LayerStack::from_background(64, 64, vec![0; 64 * 64 * 4]);
        s.begin_stroke();
        for _ in 0..12 {
            s.stamp_dab_ex(32.0, 32.0, 10.0, 0.9, 0.40, 1.0, [255, 0, 0, 255], false);
        }
        s.end_stroke();
        let center_a = s.layers[0].rgba[(32 * 64 + 32) * 4 + 3];
        assert!(
            (95..=108).contains(&center_a),
            "12 overlapping dabs at 40% opacity must cap near 102 alpha, got {center_a}"
        );

        let mut s2 = LayerStack::from_background(64, 64, vec![0; 64 * 64 * 4]);
        s2.begin_stroke();
        s2.stamp_dab_ex(32.0, 32.0, 10.0, 0.9, 0.80, 0.25, [0, 255, 0, 255], false);
        let after_one = s2.layers[0].rgba[(32 * 64 + 32) * 4 + 3];
        for _ in 0..12 {
            s2.stamp_dab_ex(32.0, 32.0, 10.0, 0.9, 0.80, 0.25, [0, 255, 0, 255], false);
        }
        s2.end_stroke();
        let after_many = s2.layers[0].rgba[(32 * 64 + 32) * 4 + 3];
        assert!(
            after_one < 65 && after_many > 185 && after_many <= 206,
            "flow=0.25 opacity=0.80 should start ~51 and build up <=204, got {after_one} -> {after_many}"
        );
    }

    #[test]
    fn tile_cow_undo_restores_exact_pixels() {
        let orig = vec![42_u8; 160 * 160 * 4];
        let mut s = LayerStack::from_background(160, 160, orig.clone());
        s.push_undo("Brush 1");
        s.begin_stroke();
        s.stroke_segment_ex(
            20.0,
            20.0,
            120.0,
            120.0,
            8.0,
            0.5,
            1.0,
            1.0,
            [255, 0, 0, 255],
            false,
            false,
        );
        s.end_stroke();
        assert_ne!(s.layers[0].rgba, orig);
        let painted = s.layers[0].rgba.clone();
        assert_eq!(s.undo().as_deref(), Some("Brush 1"));
        assert_eq!(s.layers[0].rgba, orig);
        assert_eq!(s.redo().as_deref(), Some("Brush 1"));
        assert_eq!(s.layers[0].rgba, painted);
    }

    #[test]
    #[ignore = "24MP benchmark"]
    fn bench_p0_after() {
        use std::time::Instant;
        let (w, h) = (6000u32, 4000u32);
        let mut s = LayerStack::from_background(w, h, vec![128; (w * h * 4) as usize]);
        for i in 0..24 {
            s.push_undo(&format!("Stroke {i}"));
            let y = 200.0 + (i as f32) * 120.0;
            s.begin_stroke();
            s.stroke_segment_ex(
                200.0,
                y,
                800.0,
                y,
                10.0,
                0.5,
                0.95,
                1.0,
                [242, 107, 33, 255],
                false,
                false,
            );
            s.end_stroke();
        }
        let undo_bytes = s.undo_memory_bytes();
        println!(
            "[AFTER 24MP 24 strokes] undo_steps={} | undo_bytes={:.2} MB",
            s.undo_stack.len(),
            undo_bytes as f64 / (1024.0 * 1024.0)
        );

        for size in [20.0f32, 80.0, 300.0] {
            let t0 = Instant::now();
            s.begin_stroke();
            for m in 0..10 {
                let x0 = 500.0 + m as f32 * 50.0;
                let y0 = 500.0 + m as f32 * 30.0;
                s.stroke_segment_ex(
                    x0,
                    y0,
                    x0 + 50.0,
                    y0 + 30.0,
                    size * 0.5,
                    0.5,
                    0.95,
                    1.0,
                    [34, 197, 94, 255],
                    false,
                    false,
                );
            }
            s.end_stroke();
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            println!("[AFTER 24MP brush size={size:.0} with coverage] 10-seg stroke={ms:.2} ms");
        }
    }

    #[test]
    fn step5_selection_ops_gradient_bg_eraser_healing_and_layer_ops() {
        let mut rgba = vec![0u8; 64 * 64 * 4];
        for y in 0..64 {
            for x in 0..64 {
                let i = (y * 64 + x) * 4;
                rgba[i] = if x < 32 { 200 } else { 40 };
                rgba[i + 1] = 100;
                rgba[i + 2] = 60;
                rgba[i + 3] = 255;
            }
        }
        let mut s = LayerStack::from_background(64, 64, rgba);
        // Selection Add & Subtract
        s.select_marquee_op(4, 4, 20, 20, 0, SelectionOp::Replace);
        let added = s.select_marquee_op(24, 4, 40, 20, 0, SelectionOp::Add);
        assert!(added > 280);
        let sub = s.select_marquee_op(24, 4, 40, 20, 0, SelectionOp::Subtract);
        assert!(sub < added);
        assert!(s.point_in_selection(10, 10));
        assert!(!s.point_in_selection(30, 10));

        // Magnetic Lasso edge snap near x=32 boundary
        let (sx, _) = s.snap_magnetic_edge(30.0, 32.0, 6);
        assert!((sx - 31.0).abs() <= 2.5);

        // Quick Selection brush
        s.selection = None;
        let qn = s.quick_select_brush(10, 10, 6, 20, SelectionOp::Replace);
        assert!(qn > 50);

        // Grab-drag-cut selection to new layer
        assert!(s.cut_selection_to_new_layer());
        assert_eq!(s.layers.len(), 2);

        // Background Eraser on layer 0 (clear selection first so (50,50) is editable)
        s.active_index = 0;
        s.selection = None;
        s.background_erase_dab(50.0, 50.0, 6.0, [40, 100, 60, 255], 15);
        let o = (50 * 64 + 50) * 4;
        assert!(s.layers[0].rgba[o + 3] < 20);

        // Gradient modes (Radial & Diamond) + Invert + Desaturate
        s.selection = None;
        s.fill_gradient_ex(0.0, 0.0, 63.0, 63.0, [255, 0, 0, 255], [0, 0, 255, 255], 1);
        assert!(s.invert_active_layer());
        assert!(s.desaturate_active_layer());
        let p = &s.layers[0].rgba[0..4];
        assert_eq!(p[0], p[1]);
        assert_eq!(p[1], p[2]);
    }

    #[test]
    fn batch2_wand_options_free_transform_and_subtools() {
        let mut rgba = vec![0u8; 64 * 64 * 4];
        for y in 0..64 {
            for x in 0..64 {
                let i = (y * 64 + x) * 4;
                let left_or_far_right = x < 16 || x >= 48;
                rgba[i] = if left_or_far_right { 220 } else { 30 };
                rgba[i + 1] = if left_or_far_right { 80 } else { 180 };
                rgba[i + 2] = 60;
                rgba[i + 3] = 255;
            }
        }
        let mut s = LayerStack::from_background(64, 64, rgba);
        // Contiguous = true only picks left island (16 * 64 = 1024 px)
        let n_contig =
            s.select_magic_wand_full(4, 32, 10, true, false, false, SelectionOp::Replace);
        assert_eq!(n_contig, 16 * 64);
        // Contiguous = false picks BOTH disconnected matching islands (32 * 64 = 2048 px)
        let n_global =
            s.select_magic_wand_full(4, 32, 10, false, false, false, SelectionOp::Replace);
        assert_eq!(n_global, 32 * 64);
        s.selection = None;

        // Pattern Stamp + Art History + Mixer Brush + Multi-pass Remove
        s.pattern_stamp_dab(
            32.0,
            32.0,
            8.0,
            0.8,
            0.9,
            0,
            [255, 255, 255, 255],
            [0, 0, 0, 255],
        );
        s.art_history_dab(32.0, 32.0, 4.0, 2.0, 8.0, 0.8);
        let mut res = [250, 120, 40, 255];
        s.mixer_brush_dab(24.0, 32.0, 6.0, 0.5, 0.4, &mut res);
        s.multi_pass_inpaint_dab(32, 32, 6);

        // Free Transform Flip-H swaps x=4 (left) with x=59 (right)
        let flipped = LayerStack::transform_layer_rgba(
            64,
            64,
            &s.layers[0].rgba,
            100.0,
            100.0,
            0.0,
            true,
            false,
        );
        assert_eq!(flipped.len(), 64 * 64 * 4);

        // Type Mask selection load
        let mut alpha = vec![0u8; 64 * 64];
        alpha[10 * 64 + 10] = 255;
        assert_eq!(s.set_selection_from_alpha(&alpha), 1);
    }

    #[test]
    fn layer_reorder_and_lock_and_marching_ants_svg() {
        let mut s = LayerStack::from_background(64, 64, vec![255u8; 64 * 64 * 4]);
        s.add_layer("A");
        s.add_layer("B");
        assert_eq!(s.layers.len(), 3);
        assert!(s.reorder_layer(2, 0));
        assert_eq!(s.layers[0].name, "B");
        assert_eq!(s.active_index, 0);
        assert_eq!(s.toggle_layer_lock(0), Some(true));
        assert!(s.layers[0].locked);
        assert!(!s.delete_active_layer(), "locked layer must not delete");
        assert_eq!(s.toggle_layer_lock(0), Some(false));

        let (le, lo) = LayerStack::lasso_dashed_svg(&[(0.0, 0.0), (12.0, 0.0), (24.0, 0.0)], 6.0);
        assert!(!le.is_empty() && !lo.is_empty());

        s.select_marquee_op(10, 10, 30, 30, 0, SelectionOp::Replace);
        let (se0, so0) = s.selection_marching_ants_svg(4, 0);
        let (se1, so1) = s.selection_marching_ants_svg(4, 4);
        assert!(!se0.is_empty() && !so0.is_empty());
        assert_ne!(se0, se1);
        assert_ne!(so0, so1);
    }
}

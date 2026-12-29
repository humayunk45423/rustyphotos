//! Non-destructive layer compositor, 27 blend modes, interactive raster/vector tools,
//! command-based undo/redo history, `.rpx` project format, minimal PDF 1.4 writer,
//! SVG exporter, and read-only PSD header/layer inspector.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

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

/// Applies a single channel blend formula in normalized `0.0..=1.0` space.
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
                let d = (2.0 * s).max(0.0001);
                (1.0 - (1.0 - b) / d).clamp(0.0, 1.0)
            } else {
                let d = (2.0 * (1.0 - s)).max(0.0001);
                (b / d).clamp(0.0, 1.0)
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
            let h = seed.wrapping_mul(2_654_435_761) & 0xFF;
            if h < 192 { src } else { base }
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
    /// Straight horizontal line segment.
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
    /// Vector shape metadata (if this layer was created with Shape/Pen tool).
    pub shape_meta: Option<(ShapeKind, [u8; 3])>,
}

/// Undo/Redo history snapshot entry.
#[derive(Debug, Clone)]
pub struct HistoryEntry {
    /// Short operation label shown in History panel.
    pub label: String,
    /// Active layer index at snapshot time.
    pub layer_idx: usize,
    /// Captured RGBA buffer of the edited layer.
    pub rgba: Vec<u8>,
}

/// Lightweight document state holding layers, selection mask, FG/BG colors, and undo/redo stacks.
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
    /// Foreground RGBA color.
    pub fg_color: [u8; 4],
    /// Background RGBA color.
    pub bg_color: [u8; 4],
    /// True if generative/inpaint tool was used on this document (`AI disclosure`).
    pub used_ai_or_inpaint: bool,
    /// Next unique layer id.
    next_id: u64,
    /// Command undo stack (bounded to keep RAM predictable).
    undo_stack: VecDeque<HistoryEntry>,
    /// Command redo stack.
    redo_stack: VecDeque<HistoryEntry>,
}

const MAX_UNDO_STEPS: usize = 24;

impl LayerStack {
    /// Creates a new stack initialized from a single `Background` image layer.
    pub fn from_background(width: u32, height: u32, rgba: Vec<u8>) -> Self {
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
        };
        Self {
            width,
            height,
            layers: vec![base],
            active_index: 0,
            selection: None,
            fg_color: [242, 107, 33, 255], // Rust accent default
            bg_color: [255, 255, 255, 255],
            used_ai_or_inpaint: false,
            next_id: 2,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
        }
    }

    /// Adds a transparent raster layer above the active layer and selects it.
    pub fn add_layer(&mut self, name: &str) -> usize {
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
        };
        self.next_id += 1;
        let insert_at = (self.active_index + 1).min(self.layers.len());
        self.layers.insert(insert_at, layer);
        self.active_index = insert_at;
        insert_at
    }

    /// Removes the active layer (never removes the last remaining layer).
    pub fn delete_active_layer(&mut self) -> bool {
        if self.layers.len() <= 1 || self.active_index >= self.layers.len() {
            return false;
        }
        self.layers.remove(self.active_index);
        if self.active_index >= self.layers.len() {
            self.active_index = self.layers.len() - 1;
        }
        true
    }

    /// Moves active layer up (`+1`) or down (`-1`).
    pub fn move_active_layer(&mut self, delta: i32) -> bool {
        let target = i32::try_from(self.active_index).unwrap_or(0) + delta;
        if target < 0 || target >= i32::try_from(self.layers.len()).unwrap_or(0) {
            return false;
        }
        let Ok(t) = usize::try_from(target) else {
            return false;
        };
        self.layers.swap(self.active_index, t);
        self.active_index = t;
        true
    }

    /// Records a snapshot of the active layer before mutating it (enables Undo/Redo).
    pub fn push_undo(&mut self, label: &str) {
        if let Some(layer) = self.layers.get(self.active_index) {
            if self.undo_stack.len() >= MAX_UNDO_STEPS {
                self.undo_stack.pop_front();
            }
            self.undo_stack.push_back(HistoryEntry {
                label: label.to_owned(),
                layer_idx: self.active_index,
                rgba: layer.rgba.clone(),
            });
            self.redo_stack.clear();
        }
    }

    /// Reverts the last recorded layer edit.
    pub fn undo(&mut self) -> Option<String> {
        let entry = self.undo_stack.pop_back()?;
        let layer = self.layers.get_mut(entry.layer_idx)?;
        let prev_rgba = std::mem::replace(&mut layer.rgba, entry.rgba);
        let label = entry.label.clone();
        self.redo_stack.push_back(HistoryEntry {
            label: entry.label,
            layer_idx: entry.layer_idx,
            rgba: prev_rgba,
        });
        self.active_index = entry.layer_idx;
        Some(label)
    }

    /// Re-applies the last undone edit.
    pub fn redo(&mut self) -> Option<String> {
        let entry = self.redo_stack.pop_back()?;
        let layer = self.layers.get_mut(entry.layer_idx)?;
        let prev_rgba = std::mem::replace(&mut layer.rgba, entry.rgba);
        let label = entry.label.clone();
        self.undo_stack.push_back(HistoryEntry {
            label: entry.label,
            layer_idx: entry.layer_idx,
            rgba: prev_rgba,
        });
        self.active_index = entry.layer_idx;
        Some(label)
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

    /// Flattens all visible layers using exact blend modes, opacities, and masks in parallel.
    pub fn composite_rgba(&self) -> Vec<u8> {
        let npx = (self.width as usize).saturating_mul(self.height as usize);
        let mut out = vec![0_u8; npx.saturating_mul(4)];
        for layer in &self.layers {
            if !layer.visible || layer.opacity <= 0.001 || layer.rgba.len() != out.len() {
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

    /// Stamps a soft/hard brush or eraser dab onto the active layer (respects selection!).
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
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked || radius < 0.5 {
            return;
        }
        let (w, h) = (self.width as i32, self.height as i32);
        let r_ceil = radius.ceil() as i32;
        let x0 = (cx.floor() as i32 - r_ceil).max(0);
        let x1 = (cx.ceil() as i32 + r_ceil).min(w - 1);
        let y0 = (cy.floor() as i32 - r_ceil).max(0);
        let y1 = (cy.ceil() as i32 + r_ceil).min(h - 1);
        let sel = self.selection.as_deref();
        let hard = hardness.clamp(0.0, 0.99);
        let op = opacity.clamp(0.01, 1.0);

        for py in y0..=y1 {
            for px in x0..=x1 {
                let dx = px as f32 - cx;
                let dy = py as f32 - cy;
                let dist = (dx * dx + dy * dy).sqrt() / radius;
                if dist > 1.0 {
                    continue;
                }
                let falloff = if dist <= hard {
                    1.0
                } else {
                    let t = (dist - hard) / (1.0 - hard);
                    (1.0 - t * t).clamp(0.0, 1.0)
                };
                let idx = (py as usize) * (self.width as usize) + (px as usize);
                let sel_mul = sel
                    .and_then(|s| s.get(idx))
                    .map_or(1.0, |&v| f32::from(v) / 255.0);
                let a = falloff * op * sel_mul;
                if a <= 0.001 {
                    continue;
                }
                let off = idx * 4;
                if erase {
                    let old_a = f32::from(layer.rgba[off + 3]);
                    layer.rgba[off + 3] = clamp_u8(old_a * (1.0 - a));
                } else {
                    let sa = a * (f32::from(color[3]) / 255.0);
                    let da = f32::from(layer.rgba[off + 3]) / 255.0;
                    let oa = sa + da * (1.0 - sa);
                    if oa > 0.0001 {
                        for c in 0..3 {
                            let s = f32::from(color[c]);
                            let d = f32::from(layer.rgba[off + c]);
                            layer.rgba[off + c] =
                                clamp_u8((s * sa + d * da * (1.0 - sa)) / oa);
                        }
                        layer.rgba[off + 3] = clamp_u8(oa * 255.0);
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
        self.used_ai_or_inpaint = true;
        let (w, h) = (self.width as i32, self.height as i32);
        let r = radius as i32;
        let (mut sr, mut sg, mut sb, mut cnt) = (0_f64, 0_f64, 0_f64, 0_f64);
        // Sample clean ring just outside the defect radius.
        for angle_i in 0..36 {
            let ang = f64::from(angle_i) * std::f64::consts::TAU / 36.0;
            let sx = (cx as i32) + ((r as f64 + 3.0) * ang.cos()).round() as i32;
            let sy = (cy as i32) + ((r as f64 + 3.0) * ang.sin()).round() as i32;
            if sx >= 0 && sx < w && sy >= 0 && sy < h {
                let off = ((sy as usize) * (self.width as usize) + (sx as usize)) * 4;
                sr += f64::from(layer.rgba[off]);
                sg += f64::from(layer.rgba[off + 1]);
                sb += f64::from(layer.rgba[off + 2]);
                cnt += 1.0;
            }
        }
        if cnt < 1.0 {
            return;
        }
        let (mr, mg, mb) = (sr / cnt, sg / cnt, sb / cnt);
        let x0 = (cx as i32 - r).max(0);
        let x1 = (cx as i32 + r).min(w - 1);
        let y0 = (cy as i32 - r).max(0);
        let y1 = (cy as i32 + r).min(h - 1);
        for py in y0..=y1 {
            for px in x0..=x1 {
                let dx = (px - cx as i32) as f32;
                let dy = (py - cy as i32) as f32;
                let dist = (dx * dx + dy * dy).sqrt() / r as f32;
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
        for py in (cy as i32 - r).max(0)..=(cy as i32 + r).min(h - 1) {
            for px in (cx as i32 - r).max(0)..=(cx as i32 + r).min(w - 1) {
                let dx = px - cx as i32;
                let dy = py - cy as i32;
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                let off = ((py as usize) * (self.width as usize) + (px as usize)) * 4;
                let (rv, gv, bv) = (
                    f32::from(layer.rgba[off]),
                    f32::from(layer.rgba[off + 1]),
                    f32::from(layer.rgba[off + 2]),
                );
                let gb_avg = (gv + bv) * 0.5;
                if rv > 80.0 && rv > gb_avg * 1.45 {
                    layer.rgba[off] = clamp_u8(gb_avg * 0.92);
                }
            }
        }
    }

    /// Applies Dodge (`lighten=true`), Burn (`lighten=false`), or Sponge (`desaturate=true`).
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
                let dist = ((px as f32 - cx).hypot(py as f32 - cy)) / radius;
                if dist > 1.0 {
                    continue;
                }
                let amt = (1.0 - dist) * strength.clamp(0.01, 0.5);
                let off = ((py as usize) * (self.width as usize) + (px as usize)) * 4;
                let (rv, gv, bv) = (
                    f32::from(layer.rgba[off]),
                    f32::from(layer.rgba[off + 1]),
                    f32::from(layer.rgba[off + 2]),
                );
                if desaturate {
                    let gray = 0.299 * rv + 0.587 * gv + 0.114 * bv;
                    layer.rgba[off] = clamp_u8(rv + (gray - rv) * amt);
                    layer.rgba[off + 1] = clamp_u8(gv + (gray - gv) * amt);
                    layer.rgba[off + 2] = clamp_u8(bv + (gray - bv) * amt);
                } else {
                    let mul = if lighten { 1.0 + amt } else { 1.0 - amt };
                    layer.rgba[off] = clamp_u8(rv * mul);
                    layer.rgba[off + 1] = clamp_u8(gv * mul);
                    layer.rgba[off + 2] = clamp_u8(bv * mul);
                }
            }
        }
    }

    /// Magic Wand contiguous flood-fill selection mask based on RGB tolerance (`0..=255`).
    pub fn select_magic_wand(&mut self, sx: u32, sy: u32, tolerance: u8) -> usize {
        if sx >= self.width || sy >= self.height {
            return 0;
        }
        let Some(layer) = self.layers.get(self.active_index) else {
            return 0;
        };
        let (w, h) = (self.width as usize, self.height as usize);
        let mut mask = vec![0_u8; w * h];
        let mut visited = vec![false; w * h];
        let seed_idx = (sy as usize) * w + (sx as usize);
        let sr = i32::from(layer.rgba[seed_idx * 4]);
        let sg = i32::from(layer.rgba[seed_idx * 4 + 1]);
        let sb = i32::from(layer.rgba[seed_idx * 4 + 2]);
        let tol = i32::from(tolerance);

        let mut stack = vec![(sx as usize, sy as usize)];
        let mut count = 0_usize;
        while let Some((x, y)) = stack.pop() {
            let idx = y * w + x;
            if visited[idx] {
                continue;
            }
            visited[idx] = true;
            let o = idx * 4;
            let dr = (i32::from(layer.rgba[o]) - sr).abs();
            let dg = (i32::from(layer.rgba[o + 1]) - sg).abs();
            let db = (i32::from(layer.rgba[o + 2]) - sb).abs();
            if dr.max(dg.max(db)) <= tol {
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
        self.selection = Some(mask);
        count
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

    /// Renders a crisp linear gradient onto the active layer (Gradient tool `G`).
    pub fn fill_linear_gradient(&mut self, c0: [u8; 4], c1: [u8; 4], vertical: bool) {
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        if layer.locked {
            return;
        }
        let (w, h) = (self.width as usize, self.height as usize);
        let denom = if vertical { h.max(2) - 1 } else { w.max(2) - 1 } as f32;
        for y in 0..h {
            for x in 0..w {
                let t = if vertical { y as f32 } else { x as f32 } / denom;
                let off = (y * w + x) * 4;
                for c in 0..4 {
                    layer.rgba[off + c] =
                        clamp_u8(f32::from(c0[c]) * (1.0 - t) + f32::from(c1[c]) * t);
                }
            }
        }
    }

    /// Draws a clean filled vector shape layer onto the active layer (Shape tool `U`).
    pub fn draw_shape(&mut self, kind: ShapeKind, color: [u8; 4]) {
        let Some(layer) = self.layers.get_mut(self.active_index) else {
            return;
        };
        let (w, h) = (self.width as f32, self.height as f32);
        let (cx, cy) = (w * 0.5, h * 0.5);
        let rad = w.min(h) * 0.28;
        for y in 0..self.height {
            for x in 0..self.width {
                let (px, py) = (x as f32, y as f32);
                let inside = match kind {
                    ShapeKind::Rect => (px - cx).abs() <= rad && (py - cy).abs() <= rad * 0.72,
                    ShapeKind::RoundedRect { radius } => {
                        let hw = rad;
                        let hh = rad * 0.72;
                        let dx = (px - cx).abs() - (hw - radius).max(0.0);
                        let dy = (py - cy).abs() - (hh - radius).max(0.0);
                        dx.max(0.0).hypot(dy.max(0.0)) <= radius
                    }
                    ShapeKind::Ellipse => (px - cx).hypot(py - cy) <= rad,
                    ShapeKind::Triangle => {
                        let ny = (py - (cy - rad)) / (rad * 2.0);
                        ny >= 0.0 && ny <= 1.0 && (px - cx).abs() <= ny * rad
                    }
                    ShapeKind::Polygon { sides } => {
                        let ang = (py - cy).atan2(px - cx);
                        let sector = std::f32::consts::TAU / sides.max(3) as f32;
                        let local = ((ang % sector) + sector) % sector - sector * 0.5;
                        (px - cx).hypot(py - cy) * local.cos() <= rad * 0.85
                    }
                    ShapeKind::Star { points } => {
                        let ang = (py - cy).atan2(px - cx);
                        let r_wave = 0.45 + 0.55 * (ang * points.max(3) as f32).cos().abs();
                        (px - cx).hypot(py - cy) <= rad * r_wave
                    }
                    ShapeKind::Line => (py - cy).abs() <= 4.0 && (px - cx).abs() <= rad,
                };
                if inside {
                    let off = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
                    layer.rgba[off..off + 4].copy_from_slice(&color);
                }
            }
        }
        layer.shape_meta = Some((kind, [color[0], color[1], color[2]]));
    }

    /// Exports an SVG representation of vector shape layers.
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
            if let Some((kind, rgb)) = &layer.shape_meta {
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
                        "  <!-- Vector layer '{}' -->\n  <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{:.1}\" fill=\"{hex}\" opacity=\"{:.2}\"/>\n",
                        layer.name,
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
            let Some(img) = ImageBuffer::<Rgba<u8>, _>::from_raw(self.width, self.height, l.rgba.clone())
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
            manifest_layers.push(RpxLayerMeta {
                id: l.id,
                name: l.name.clone(),
                file: fname,
                visible: l.visible,
                opacity: l.opacity,
                blend_mode_idx: blend_mode_to_index(l.blend_mode),
                locked: l.locked,
            });
        }
        let manifest = RpxManifest {
            format: "rustyphotos-rpx".to_owned(),
            version: 1,
            width: self.width,
            height: self.height,
            used_ai_or_inpaint: self.used_ai_or_inpaint,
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

    /// Loads a `.rpx` project bundle back into a [`LayerStack`].
    pub fn load_rpx(rpx_dir: &Path) -> Result<Self> {
        let mpath = rpx_dir.join("manifest.json");
        let raw = fs::read_to_string(&mpath).map_err(|e| CodecError::Decode {
            path: mpath.clone(),
            message: e.to_string(),
        })?;
        let manifest: RpxManifest =
            serde_json::from_str(&raw).map_err(|e| CodecError::Decode {
                path: mpath,
                message: e.to_string(),
            })?;
        let mut layers = Vec::with_capacity(manifest.layers.len());
        let mut max_id = 1_u64;
        for lm in manifest.layers {
            let lpath = rpx_dir.join(&lm.file);
            let dyn_img = image::open(&lpath).map_err(|e| CodecError::Decode {
                path: lpath,
                message: e.to_string(),
            })?;
            let rgba = dyn_img.to_rgba8().into_raw();
            max_id = max_id.max(lm.id + 1);
            layers.push(Layer {
                id: lm.id,
                name: lm.name,
                visible: lm.visible,
                opacity: lm.opacity,
                blend_mode: blend_mode_from_index(lm.blend_mode_idx),
                locked: lm.locked,
                rgba,
                mask: None,
                shape_meta: None,
            });
        }
        Ok(Self {
            width: manifest.width,
            height: manifest.height,
            layers,
            active_index: 0,
            selection: None,
            fg_color: [242, 107, 33, 255],
            bg_color: [255, 255, 255, 255],
            used_ai_or_inpaint: manifest.used_ai_or_inpaint,
            next_id: max_id,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct RpxManifest {
    format: String,
    version: u32,
    width: u32,
    height: u32,
    used_ai_or_inpaint: bool,
    layers: Vec<RpxLayerMeta>,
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
    let layer_names = Vec::new();
    // Skip Color Mode Data + Image Resources safely to read Layer Count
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
                let raw_cnt = i16::from_be_bytes([bytes[lm_off + 8], bytes[lm_off + 9]]);
                layer_count = usize::from(raw_cnt.unsigned_abs());
                if layer_count > 0 {
                    unsupported.push(
                        "PSD layer styles, smart objects & adjustment layers are read-only metadata"
                            .to_owned(),
                    );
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
        layer_names,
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
        let _ = pdf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    };

    push_obj(&mut pdf, &mut offsets, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    push_obj(&mut pdf, &mut offsets, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    let page_dict = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>"
    );
    push_obj(&mut pdf, &mut offsets, 3, page_dict.as_bytes());

    offsets.push(pdf.len());
    let img_hdr = format!(
        "4 0 obj\n<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
        jpeg.len()
    );
    pdf.extend_from_slice(img_hdr.as_bytes());
    pdf.extend_from_slice(&jpeg);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");

    let content = format!("q {width} 0 0 {height} 0 0 cm /Im0 Do Q");
    let c_obj = format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len());
    push_obj(&mut pdf, &mut offsets, 5, c_obj.as_bytes());

    let xref_pos = pdf.len();
    let _ = pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for off in &offsets {
        let _ = pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    let mut trailer = String::new();
    let _ = write!(
        trailer,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
        offsets.len() + 1
    );
    pdf.extend_from_slice(trailer.as_bytes());
    fs::write(path, pdf).map_err(|e| CodecError::Decode {
        path: path.to_path_buf(),
        message: e.to_string(),
    })
}

/// Writes a valid pure-Rust multi-line plain-text Forensic Report PDF 1.4 file.
pub fn export_text_report_pdf(path: &Path, title: &str, report_text: &str) -> Result<()> {
    let mut stream = String::from("BT\n/F1 12 Tf\n40 760 Td\n");
    let safe_title = pdf_escape(title);
    let _ = writeln!(stream, "({safe_title}) Tj\n/F1 8 Tf\n0 -20 Td\n11 TL");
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
    push_obj(&mut pdf, &mut offsets, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    push_obj(&mut pdf, &mut offsets, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    push_obj(
        &mut pdf,
        &mut offsets,
        3,
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
    );
    push_obj(
        &mut pdf,
        &mut offsets,
        4,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>",
    );
    let c_body = format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len());
    push_obj(&mut pdf, &mut offsets, 5, c_body.as_bytes());

    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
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
    fn layers_undo_redo_and_magic_wand() {
        let mut stack = LayerStack::from_background(8, 8, vec![120, 120, 120, 255].repeat(64));
        stack.push_undo("Brush");
        stack.stamp_dab(4.0, 4.0, 2.0, 0.8, 1.0, [255, 0, 0, 255], false);
        assert_eq!(stack.layers[0].rgba[(4 * 8 + 4) * 4], 255);
        assert!(stack.undo().is_some());
        assert_eq!(stack.layers[0].rgba[(4 * 8 + 4) * 4], 120);
        assert!(stack.redo().is_some());
        assert_eq!(stack.layers[0].rgba[(4 * 8 + 4) * 4], 255);
        let count = stack.select_magic_wand(0, 0, 5);
        assert!(count > 30);
    }

    #[test]
    fn pathfinder_boolean_ops_work() {
        let a = vec![255, 255, 0, 0];
        let b = vec![255, 0, 255, 0];
        assert_eq!(LayerStack::pathfinder_combine(&a, &b, PathfinderOp::Union), vec![255, 255, 255, 0]);
        assert_eq!(LayerStack::pathfinder_combine(&a, &b, PathfinderOp::Subtract), vec![0, 255, 0, 0]);
        assert_eq!(LayerStack::pathfinder_combine(&a, &b, PathfinderOp::Intersect), vec![255, 0, 0, 0]);
        assert_eq!(LayerStack::pathfinder_combine(&a, &b, PathfinderOp::Exclude), vec![0, 255, 255, 0]);
    }

    #[test]
    fn rpx_save_load_and_pdf_export_work() {
        let dir = std::env::temp_dir().join("rustyphotos_rpx_unit_test");
        let _ = fs::remove_dir_all(&dir);
        let stack = LayerStack::from_background(4, 4, vec![200, 100, 50, 255].repeat(16));
        stack.save_rpx(&dir).expect("save_rpx");
        let loaded = LayerStack::load_rpx(&dir).expect("load_rpx");
        assert_eq!(loaded.width, 4);
        assert_eq!(loaded.layers.len(), 1);
        let pdf = dir.join("out.pdf");
        export_image_pdf(&pdf, 4, 4, &loaded.composite_rgba()).expect("export_pdf");
        let raw = fs::read(&pdf).expect("read pdf");
        assert!(raw.starts_with(b"%PDF-1.4"));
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
        assert_eq!(info.width, 1920);
        assert_eq!(info.height, 1080);
        assert_eq!(info.color_mode, "RGB");
    }
}

//! Create Studio — offline JSON templates for Collage (2–9), Meme, and Social posts.
//!
//! All 10 social sizes from `RustyPhotos 1.8.0.md` §4 are built in. Users import their
//! own images and can export/import custom JSON templates strictly locally.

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
    clippy::map_unwrap_or,
    clippy::manual_is_variant_and,
    clippy::manual_checked_ops,
    clippy::needless_pass_by_value,
    clippy::option_if_let_else,
    clippy::use_self,
    clippy::redundant_closure_for_method_calls
)]
#![cfg_attr(
    test,
    allow(clippy::expect_used, clippy::unwrap_used, clippy::useless_vec)
)]

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Exact social canvas size presets (`1.8.0.md` §4).
#[allow(dead_code)]
pub const SOCIAL_SIZES: &[(&str, u32, u32)] = &[
    ("Instagram Square (1080×1080)", 1080, 1080),
    ("Instagram Portrait (1080×1350)", 1080, 1350),
    ("Story / Reel (1080×1920)", 1080, 1920),
    ("YouTube Thumbnail (1280×720)", 1280, 720),
    ("YouTube Banner (2560×1440)", 2560, 1440),
    ("Facebook Cover (851×315)", 851, 315),
    ("X / Banner (1500×500)", 1500, 500),
    ("LinkedIn Banner (1584×396)", 1584, 396),
    ("Pinterest Pin (1000×1500)", 1000, 1500),
    ("Link Preview OG (1200×630)", 1200, 630),
];

/// A single photo or text slot inside a Create template (normalized `0.0..=1.0` coordinates).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateSlot {
    /// Slot identifier (`photo_1`, `top_text`, etc.).
    pub id: String,
    /// `"photo"` or `"text"`.
    pub kind: String,
    /// Normalized left (`0.0..=1.0`).
    pub x: f32,
    /// Normalized top (`0.0..=1.0`).
    pub y: f32,
    /// Normalized width (`0.0..=1.0`).
    pub w: f32,
    /// Normalized height (`0.0..=1.0`).
    pub h: f32,
    /// Placeholder caption for text slots.
    pub text: String,
}

/// Editable Create Studio template persisted as plain JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTemplate {
    /// Template display name.
    pub name: String,
    /// Category: `"Collage"`, `"Meme"`, or `"Social"`.
    pub category: String,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Background color (`#RRGGBB`).
    pub bg_hex: String,
    /// Gap padding between slots in pixels.
    pub gap_px: u32,
    /// Slot definitions.
    pub slots: Vec<TemplateSlot>,
}

/// Returns built-in original Create templates (Collage 2–9, Meme, Social).
pub fn builtin_templates() -> Vec<CreateTemplate> {
    vec![
        grid_collage("2-Photo Side by Side", 1080, 1080, 2, 1),
        grid_collage("3-Photo Triptych", 1200, 630, 3, 1),
        grid_collage("4-Photo Grid", 1080, 1080, 2, 2),
        grid_collage("6-Photo Story Grid", 1080, 1350, 2, 3),
        grid_collage("9-Photo Mood Board", 1080, 1080, 3, 3),
        CreateTemplate {
            name: "Polaroid Duo".to_owned(),
            category: "Collage".to_owned(),
            width: 1080,
            height: 1080,
            bg_hex: "#f4ede1".to_owned(),
            gap_px: 24,
            slots: vec![
                TemplateSlot {
                    id: "photo_1".to_owned(),
                    kind: "photo".to_owned(),
                    x: 0.08,
                    y: 0.10,
                    w: 0.39,
                    h: 0.66,
                    text: String::new(),
                },
                TemplateSlot {
                    id: "photo_2".to_owned(),
                    kind: "photo".to_owned(),
                    x: 0.53,
                    y: 0.14,
                    w: 0.39,
                    h: 0.66,
                    text: String::new(),
                },
                TemplateSlot {
                    id: "caption".to_owned(),
                    kind: "text".to_owned(),
                    x: 0.10,
                    y: 0.84,
                    w: 0.80,
                    h: 0.10,
                    text: "Memories".to_owned(),
                },
            ],
        },
        CreateTemplate {
            name: "Classic Meme (Top / Bottom)".to_owned(),
            category: "Meme".to_owned(),
            width: 1080,
            height: 1080,
            bg_hex: "#18181b".to_owned(),
            gap_px: 0,
            slots: vec![
                TemplateSlot {
                    id: "photo_1".to_owned(),
                    kind: "photo".to_owned(),
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0,
                    text: String::new(),
                },
                TemplateSlot {
                    id: "top_text".to_owned(),
                    kind: "text".to_owned(),
                    x: 0.05,
                    y: 0.04,
                    w: 0.90,
                    h: 0.14,
                    text: "TOP TEXT".to_owned(),
                },
                TemplateSlot {
                    id: "bottom_text".to_owned(),
                    kind: "text".to_owned(),
                    x: 0.05,
                    y: 0.82,
                    w: 0.90,
                    h: 0.14,
                    text: "BOTTOM TEXT".to_owned(),
                },
            ],
        },
        CreateTemplate {
            name: "2-Panel Comparison".to_owned(),
            category: "Meme".to_owned(),
            width: 1280,
            height: 720,
            bg_hex: "#121214".to_owned(),
            gap_px: 12,
            slots: vec![
                TemplateSlot {
                    id: "left".to_owned(),
                    kind: "photo".to_owned(),
                    x: 0.02,
                    y: 0.14,
                    w: 0.47,
                    h: 0.80,
                    text: String::new(),
                },
                TemplateSlot {
                    id: "right".to_owned(),
                    kind: "photo".to_owned(),
                    x: 0.51,
                    y: 0.14,
                    w: 0.47,
                    h: 0.80,
                    text: String::new(),
                },
                TemplateSlot {
                    id: "header".to_owned(),
                    kind: "text".to_owned(),
                    x: 0.04,
                    y: 0.02,
                    w: 0.92,
                    h: 0.10,
                    text: "BEFORE / AFTER".to_owned(),
                },
            ],
        },
        CreateTemplate {
            name: "Social Post (1080×1350)".to_owned(),
            category: "Social".to_owned(),
            width: 1080,
            height: 1350,
            bg_hex: "#18181b".to_owned(),
            gap_px: 20,
            slots: vec![
                TemplateSlot {
                    id: "hero".to_owned(),
                    kind: "photo".to_owned(),
                    x: 0.05,
                    y: 0.05,
                    w: 0.90,
                    h: 0.72,
                    text: String::new(),
                },
                TemplateSlot {
                    id: "title".to_owned(),
                    kind: "text".to_owned(),
                    x: 0.05,
                    y: 0.80,
                    w: 0.90,
                    h: 0.15,
                    text: "Your Headline".to_owned(),
                },
            ],
        },
    ]
}

fn grid_collage(name: &str, width: u32, height: u32, cols: u32, rows: u32) -> CreateTemplate {
    let mut slots = Vec::new();
    let pad = 0.03_f32;
    let cw = (1.0 - pad * (cols + 1) as f32) / cols as f32;
    let ch = (1.0 - pad * (rows + 1) as f32) / rows as f32;
    let mut n = 1_usize;
    for r in 0..rows {
        for c in 0..cols {
            slots.push(TemplateSlot {
                id: format!("photo_{n}"),
                kind: "photo".to_owned(),
                x: pad + c as f32 * (cw + pad),
                y: pad + r as f32 * (ch + pad),
                w: cw,
                h: ch,
                text: String::new(),
            });
            n += 1;
        }
    }
    CreateTemplate {
        name: name.to_owned(),
        category: "Collage".to_owned(),
        width,
        height,
        bg_hex: "#18181b".to_owned(),
        gap_px: 16,
        slots,
    }
}

/// Renders a [`CreateTemplate`] with provided local RGBA photo buffers into a composite RGBA8 image.
pub fn render_template(
    tpl: &CreateTemplate,
    photos: &[(u32, u32, Vec<u8>)],
    scale: f32,
) -> (u32, u32, Vec<u8>) {
    let w = ((tpl.width as f32 * scale).round() as u32).max(64);
    let h = ((tpl.height as f32 * scale).round() as u32).max(64);
    let bg_rgb = crate::theme_engine::parse_hex_rgb(&tpl.bg_hex).unwrap_or(0x0018_181B);
    let bg = [
        ((bg_rgb >> 16) & 0xFF) as u8,
        ((bg_rgb >> 8) & 0xFF) as u8,
        (bg_rgb & 0xFF) as u8,
        255,
    ];
    let mut canvas = vec![0_u8; (w as usize) * (h as usize) * 4];
    for px in canvas.chunks_exact_mut(4) {
        px.copy_from_slice(&bg);
    }

    let mut photo_idx = 0_usize;
    for slot in &tpl.slots {
        let sx = (slot.x * w as f32).round().clamp(0.0, w as f32) as u32;
        let sy = (slot.y * h as f32).round().clamp(0.0, h as f32) as u32;
        let sw = (slot.w * w as f32).round().max(1.0) as u32;
        let sh = (slot.h * h as f32).round().max(1.0) as u32;
        let x1 = (sx + sw).min(w);
        let y1 = (sy + sh).min(h);

        if slot.kind == "photo" {
            if let Some((pw, ph, prgba)) = photos.get(photo_idx) {
                if *pw > 0 && *ph > 0 {
                    // Cover-fit sampling inside slot rectangle.
                    let s_aspect = sw as f32 / sh.max(1) as f32;
                    let p_aspect = *pw as f32 / (*ph).max(1) as f32;
                    let (crop_w, crop_h, off_x, off_y) = if p_aspect > s_aspect {
                        let cw = (*ph as f32 * s_aspect).round().min(*pw as f32) as u32;
                        (cw, *ph, (*pw - cw) / 2, 0)
                    } else {
                        let ch = (*pw as f32 / s_aspect).round().min(*ph as f32) as u32;
                        (*pw, ch, 0, (*ph - ch) / 2)
                    };
                    for y in sy..y1 {
                        let fy = (y - sy) as f32 / (sh.max(1) as f32);
                        let src_y = (off_y + (fy * crop_h as f32) as u32).min(ph - 1);
                        for x in sx..x1 {
                            let fx = (x - sx) as f32 / (sw.max(1) as f32);
                            let src_x = (off_x + (fx * crop_w as f32) as u32).min(pw - 1);
                            let so = ((src_y as usize) * (*pw as usize) + (src_x as usize)) * 4;
                            let doff = ((y as usize) * (w as usize) + (x as usize)) * 4;
                            if so + 3 < prgba.len() {
                                canvas[doff..doff + 4].copy_from_slice(&prgba[so..so + 4]);
                            }
                        }
                    }
                }
            } else {
                // Clean subtle placeholder frame for empty slot
                for y in sy..y1 {
                    for x in sx..x1 {
                        let doff = ((y as usize) * (w as usize) + (x as usize)) * 4;
                        let border = x == sx || x + 1 == x1 || y == sy || y + 1 == y1;
                        if border {
                            canvas[doff..doff + 4].copy_from_slice(&[242, 107, 33, 255]);
                        } else {
                            canvas[doff..doff + 4].copy_from_slice(&[38, 38, 44, 255]);
                        }
                    }
                }
            }
            photo_idx += 1;
        }
    }
    (w, h, canvas)
}

/// Saves a template JSON locally.
pub fn export_template_json(tpl: &CreateTemplate, path: &Path) -> Result<(), String> {
    let json = serde_json::to_string_pretty(tpl).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

/// Loads a user-created template JSON locally.
pub fn import_template_json(path: &Path) -> Result<CreateTemplate, String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn social_sizes_match_spec_count() {
        assert_eq!(SOCIAL_SIZES.len(), 10);
        assert!(builtin_templates().len() >= 9);
    }

    #[test]
    fn template_render_and_json_roundtrip() {
        let tpl = builtin_templates().into_iter().next().expect("tpl");
        let photo = (16, 16, [255_u8, 120, 40, 255].repeat(256));
        let (w, h, out) = render_template(&tpl, &[photo], 0.1);
        assert_eq!(out.len(), (w as usize) * (h as usize) * 4);
        let p = std::env::temp_dir().join("rustyphotos_tpl_test.json");
        export_template_json(&tpl, &p).expect("export");
        let loaded = import_template_json(&p).expect("import");
        assert_eq!(loaded.name, tpl.name);
        let _ = fs::remove_file(&p);
    }
}

//! `RustyPhotos 1.8.0` real interactive Photoshop/Illustrator & v1.8.0 UI wiring.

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

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;

use std::time::{SystemTime, UNIX_EPOCH};

use rustyphotos_codec::layers::SelectionOp;
use rustyphotos_codec::{
    BLEND_MODE_NAMES, CanvasOverlay, LayerStack, PathfinderOp, SelectionClipboard, ShapeKind,
    TextAlign, TextAntiAliasMode, TextLayerData, TextWarpStyle, append_case_log,
    blend_mode_from_index, blend_mode_to_index, caret_next, caret_prev, caret_segment,
    compute_clone_heatmap_rgba, compute_ela_rgba, compute_noise_map_rgba, decode_thumbnail,
    export_image_pdf, export_text_report_pdf, extract_channel_bitplane, hit_test_caret,
    list_font_styles, list_system_font_families, measure_text_bbox, rotate_pt, rotated_box_corners,
    save_rgba_copy, verify_case_log,
};
use rustyphotos_contracts::CancelToken;
use sha2::{Digest, Sha256};
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::ai_packs::PeopleDb;
use crate::ai_runtime::{inspect_runtime_status, install_verified_pack, remove_all_packs};
use crate::create_studio::{
    builtin_templates, export_template_json, import_template_json, render_template,
};
use crate::generated_ui::{FlyoutVariant, LayerRow, MemoryCardItem};
use crate::memories::{build_memory_cards, score_folder_entries};
use crate::privacy::{check_network_allowed, updater_endpoints_preview};
use crate::recap::{blend_frames, detect_beats_wav, export_recap, render_ken_burns_frame};
use crate::state::app_data_dir;
use crate::updater::GITHUB_REPO;
use crate::{
    AppState, MainWindow, copy_rgba_to_clipboard, refresh_gallery, set_status, to_slint_img,
};

/// Runtime state for the fullscreen Ken Burns Recap Player (`Part B`).
#[derive(Default)]
pub struct RecapRuntime {
    pub title: String,
    pub photo_paths: Vec<PathBuf>,
    pub slides: Vec<(u32, u32, Vec<u8>)>,
    pub slide_idx: usize,
    pub slide_progress: f32,
    pub playing: bool,
    pub audio_path: Option<PathBuf>,
    pub beat_cuts: Vec<f32>,
    pub slide_duration_sec: f32,
    pub export_cancel: Option<CancelToken>,
}

/// Active on-canvas Type tool drag interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextDragMode {
    #[default]
    None,
    CreateBox,
    Move,
    Resize(usize),
    Rotate,
}

/// Live interactive tool session state (strokes, drags, Clone source, Pen anchors, Crop frame, Count pins).
#[derive(Default)]
pub struct EditorRuntime {
    pub dragging: bool,
    pub move_pushed: bool,
    pub selection_dragging: bool,
    pub selection_cut_started: bool,
    pub bg_eraser_sample: Option<[u8; 4]>,
    pub start_px: (f32, f32),
    pub last_px: (f32, f32),
    pub last_stroke_px: Option<(f32, f32)>,
    pub clone_source: Option<(u32, u32)>,
    pub clone_pick_next: bool,
    pub clone_offset: Option<(i32, i32)>,
    pub lasso_pts: Vec<(f32, f32)>,
    pub pen_pts: Vec<(f32, f32)>,
    pub crop_frame: Option<(u32, u32, u32, u32)>,
    pub drag_rect: Option<(u32, u32, u32, u32)>,
    pub drag_line: Option<(u32, u32, u32, u32)>,
    pub count_marks: Vec<(u32, u32)>,
    pub cp_editing_bg: bool,
    pub cp_hue: f32,
    pub cp_sat: f32,
    pub cp_bri: f32,
    pub cp_swatches: Vec<[u8; 3]>,
    pub clipboard: Option<SelectionClipboard>,
    pub brush_cursor: Option<(f32, f32, f32)>,
    pub text_editing: bool,
    pub text_is_new: bool,
    pub text_pre_edit: Option<TextLayerData>,
    pub text_caret: usize,
    pub text_sel_anchor: Option<usize>,
    pub text_caret_visible: bool,
    pub text_all_selected: bool,
    pub text_drag_mode: TextDragMode,
    pub text_drag_orig: Option<TextLayerData>,
    pub text_color_target: u8,
    pub cached_font_families: Vec<String>,
    pub ft_orig_rgba: Option<Vec<u8>>,
    pub mixer_reservoir: Option<[u8; 4]>,
}

fn is_brush_tool(tool: i32) -> bool {
    matches!(tool, 6 | 7 | 8 | 9 | 10 | 12 | 13)
}

/// Exact Photoshop-matching flyout variant lists for every tool group (`0..=21`).
pub fn flyout_variants_for(tool_id: i32) -> Vec<FlyoutVariant> {
    let entries: &[(i32, &str, &str, &str)] = match tool_id {
        0 => &[(0, "Move Tool", "V", "move")],
        1 => &[
            (0, "Rectangular Marquee Tool", "M", "marquee"),
            (1, "Elliptical Marquee Tool", "M", "circle"),
            (2, "Single Row Marquee Tool", "M", "marquee"),
            (3, "Single Column Marquee Tool", "M", "marquee"),
        ],
        2 => &[
            (0, "Lasso Tool", "L", "lasso"),
            (1, "Polygonal Lasso Tool", "L", "poly-lasso"),
            (2, "Magnetic Lasso Tool", "L", "mag-lasso"),
        ],
        3 => &[
            (0, "Magic Wand Tool", "W", "wand"),
            (1, "Quick Selection Tool", "W", "quick-select"),
        ],
        4 => &[(0, "Crop Tool", "C", "crop")],
        5 => &[
            (0, "Eyedropper Tool", "I", "eyedropper"),
            (1, "Ruler Tool", "I", "ruler"),
            (2, "Count Tool", "I", "count"),
        ],
        6 => &[
            (0, "Spot Healing Brush Tool", "J", "heal"),
            (1, "Red Eye Tool", "J", "eye"),
            (2, "Healing Brush Tool", "J", "heal"),
            (3, "Patch / Remove Tool", "J", "patch"),
        ],
        7 => &[
            (0, "Brush Tool", "B", "brush"),
            (1, "Pencil Tool", "B", "pencil"),
            (2, "Color Replacement Tool", "B", "color-replace"),
            (3, "Mixer Brush Tool", "B", "mixer-brush"),
        ],
        8 => &[
            (0, "Clone Stamp Tool", "S", "stamp"),
            (1, "Pattern Stamp Tool", "S", "pattern-stamp"),
        ],
        9 => &[
            (0, "History Brush Tool", "Y", "history"),
            (1, "Art History Brush Tool", "Y", "art-history"),
        ],
        10 => &[
            (0, "Eraser Tool", "E", "eraser"),
            (1, "Magic Eraser Tool", "E", "wand"),
            (2, "Background Eraser Tool", "E", "bg-eraser"),
        ],
        11 => &[
            (0, "Gradient Tool", "G", "grad-linear"),
            (1, "Paint Bucket Tool", "G", "bucket"),
        ],
        12 => &[
            (0, "Blur Tool", "—", "blur"),
            (1, "Sharpen Tool", "—", "sharpen"),
            (2, "Smudge Tool", "—", "smudge"),
        ],
        13 => &[
            (0, "Dodge Tool", "O", "tone"),
            (1, "Burn Tool", "O", "burn"),
            (2, "Sponge Tool", "O", "sponge"),
        ],
        14 => &[
            (0, "Pen Tool", "P", "pen"),
            (1, "Freeform Pen Tool", "P", "pen"),
            (2, "Curvature Pen Tool", "P", "pen"),
        ],
        15 => &[
            (0, "Horizontal Type Tool", "T", "text"),
            (1, "Vertical Type Tool", "T", "type-v"),
            (2, "Horizontal Type Mask Tool", "T", "type-h"),
            (3, "Vertical Type Mask Tool", "T", "type-v"),
        ],
        16 => &[
            (0, "Path Selection Tool", "A", "path-select"),
            (1, "Direct Selection Tool", "A", "direct-select"),
        ],
        17 => &[
            (0, "Rectangle Tool", "U", "shape"),
            (1, "Rounded Rectangle Tool", "U", "shape-round"),
            (2, "Ellipse Tool", "U", "circle"),
            (3, "Triangle Tool", "U", "shape-tri"),
            (4, "Star Tool", "U", "shape-star"),
            (5, "Line Tool", "U", "shape-line"),
        ],
        18 => &[(0, "Hand Tool", "H", "hand")],
        19 => &[(0, "Zoom Tool", "Z", "zoom-in")],
        20 => &[(0, "Frame Tool", "K", "frame")],
        21 => &[(0, "Rotate View Tool", "R", "rotate-view")],
        _ => &[],
    };
    entries
        .iter()
        .map(|&(sub_index, name, shortcut, icon)| FlyoutVariant {
            sub_index,
            name: SharedString::from(name),
            shortcut: SharedString::from(shortcut),
            icon: SharedString::from(icon),
        })
        .collect()
}

/// Human-readable labels for the 19 Pro Editor tool groups (`RustyPhotos 1.8.0.md` §3).
pub fn editor_tool_label(idx: i32) -> &'static str {
    match idx {
        0 => "Move / Artboard",
        1 => "Marquee Select",
        2 => "Lasso Select",
        3 => "Magic Wand",
        4 => "Crop Frame",
        5 => "Eyedropper / Ruler",
        6 => "Spot Heal / Red Eye",
        7 => "Brush / Pencil",
        8 => "Clone Stamp",
        9 => "History Brush",
        10 => "Eraser",
        11 => "Gradient / Bucket",
        12 => "Blur / Sharpen",
        13 => "Dodge / Burn",
        14 => "Pen Vector",
        15 => "Type Tool",
        16 => "Layer Select",
        17 => "Shapes & Pathfinder",
        18 => "Hand Pan",
        19 => "Zoom",
        20 => "Frame",
        21 => "Rotate View",
        _ => "Brush",
    }
}

/// Exact coordinate mapping from Slint `TouchArea` widget coords to decoded image pixel coords
/// (accounts for `image-fit: contain`, letterboxing, `zoom-factor`, and `pan-x / pan-y`).
pub fn canvas_to_image_px(
    mx: f32,
    my: f32,
    vw: f32,
    vh: f32,
    img_w: u32,
    img_h: u32,
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
) -> Option<(f32, f32)> {
    if vw < 2.0 || vh < 2.0 || img_w == 0 || img_h == 0 {
        return None;
    }
    let box_w = vw * zoom.max(0.1);
    let box_h = vh * zoom.max(0.1);
    let box_x = (vw - box_w) * 0.5 + pan_x;
    let box_y = (vh - box_h) * 0.5 + pan_y;
    let img_aspect = img_w as f32 / img_h as f32;
    let box_aspect = box_w / box_h;
    let (draw_w, draw_h) = if img_aspect > box_aspect {
        (box_w, box_w / img_aspect)
    } else {
        (box_h * img_aspect, box_h)
    };
    let draw_x = box_x + (box_w - draw_w) * 0.5;
    let draw_y = box_y + (box_h - draw_h) * 0.5;
    let nx = ((mx - draw_x) / draw_w).clamp(0.0, 1.0);
    let ny = ((my - draw_y) / draw_h).clamp(0.0, 1.0);
    Some((
        nx * (img_w.saturating_sub(1) as f32),
        ny * (img_h.saturating_sub(1) as f32),
    ))
}

/// Initializes the full-resolution `LayerStack` from `base_image` (falling back to `display_bitmap`).
pub fn ensure_layer_stack(st: &mut AppState) -> bool {
    if st.layer_stack.is_some() {
        return true;
    }
    if let Some(base) = &st.base_image {
        st.layer_stack = Some(LayerStack::from_background(
            base.width,
            base.height,
            base.rgba.clone(),
        ));
        st.editor_rt = EditorRuntime::default();
        return true;
    }
    if let Some(disp) = &st.display_bitmap {
        st.layer_stack = Some(LayerStack::from_background(
            disp.width,
            disp.height,
            disp.rgba.clone(),
        ));
        st.editor_rt = EditorRuntime::default();
        return true;
    }
    false
}

/// Re-pushes the active Edit-mode `LayerStack` composite cleanly (used when entering Edit mode).
pub fn push_active_layer_view(weak: &slint::Weak<MainWindow>, st: &AppState) {
    let qm = weak.upgrade().is_some_and(|u| u.get_editor_quick_mask());
    push_layer_composite(weak, st, qm);
}

/// Display only: paints a transparency checkerboard behind see-through pixels. Never exported.
fn checkerboard_under(width: u32, rgba: &mut [u8]) {
    let w = width.max(1) as usize;
    for (i, p) in rgba.chunks_exact_mut(4).enumerate() {
        let a = u32::from(p[3]);
        if a == 255 {
            continue;
        }
        let bg = if (i % w / 12 + i / w / 12).is_multiple_of(2) {
            204
        } else {
            255
        };
        for c in &mut p[..3] {
            *c = ((u32::from(*c) * a + bg * (255 - a)) / 255) as u8;
        }
        p[3] = 255;
    }
}

fn sync_text_ui_from_data(ui: &MainWindow, d: &TextLayerData) {
    ui.set_text_font_family(SharedString::from(&d.font_family));
    ui.set_text_font_style(SharedString::from(&d.font_style_name));
    ui.set_text_size_px(d.size_px);
    ui.set_text_color(Color::from_rgb_u8(d.color[0], d.color[1], d.color[2]));
    ui.set_text_bold(d.bold);
    ui.set_text_italic(d.italic);
    ui.set_text_underline(d.underline);
    ui.set_text_align(match d.align {
        TextAlign::Left => 0,
        TextAlign::Center => 1,
        TextAlign::Right => 2,
    });
    ui.set_text_leading(d.leading);
    ui.set_text_tracking(d.tracking);
    ui.set_text_kerning(d.kerning);
    ui.set_text_anti_alias(d.anti_alias);
    ui.set_text_aa_mode(d.anti_alias_mode as i32);
    ui.set_text_aa_label(SharedString::from(d.anti_alias_mode.label()));
    ui.set_text_vertical(d.vertical_text);
    let wi = d.warp_style as i32;
    ui.set_text_warp(wi);
    ui.set_text_warp_label(SharedString::from(d.warp_style.label()));
    ui.set_text_warp_bend(d.warp_bend);
    ui.set_text_warp_horizontal(d.warp_horizontal);
    ui.set_text_warp_h_distort(d.warp_h_distort);
    ui.set_text_warp_v_distort(d.warp_v_distort);
    ui.set_text_h_scale(d.h_scale);
    ui.set_text_v_scale(d.v_scale);
    ui.set_text_baseline_shift(d.baseline_shift);
    ui.set_text_strikethrough(d.strikethrough);
    ui.set_text_all_caps(d.all_caps);
    ui.set_text_small_caps(d.small_caps);
    ui.set_text_superscript(d.superscript);
    ui.set_text_subscript(d.subscript);
    ui.set_text_indent_left(d.indent_left);
    ui.set_text_para_spacing(d.para_spacing);
    ui.set_text_outline_w(d.outline_width);
    ui.set_text_outline_color(Color::from_rgb_u8(
        d.outline_color[0],
        d.outline_color[1],
        d.outline_color[2],
    ));
    ui.set_text_shadow(d.shadow_enabled);
    ui.set_text_opacity(d.opacity);
    ui.set_text_is_vector(d.is_vector);
    ui.set_text_raster_scale(d.raster_scale);
    let rlabel = if d.is_vector {
        "Vector".to_owned()
    } else {
        format!("Raster {}%", (d.raster_scale * 100.0).round() as i32)
    };
    ui.set_text_render_label(SharedString::from(rlabel));
}

fn read_text_data_from_ui(ui: &MainWindow, base: &TextLayerData) -> TextLayerData {
    let mut d = base.clone();
    let fam = ui.get_text_font_family().to_string();
    if !fam.is_empty() {
        d.font_family = fam;
    }
    let sty = ui.get_text_font_style().to_string();
    if !sty.is_empty() {
        d.font_style_name = sty;
    }
    d.size_px = ui.get_text_size_px().clamp(6.0, 500.0);
    let c = ui.get_text_color();
    d.color = [c.red(), c.green(), c.blue(), 255];
    d.bold = ui.get_text_bold();
    d.italic = ui.get_text_italic();
    d.underline = ui.get_text_underline();
    d.align = TextAlign::from_index(ui.get_text_align());
    d.leading = ui.get_text_leading().clamp(0.6, 3.0);
    d.tracking = ui.get_text_tracking().clamp(-200.0, 1000.0);
    d.kerning = ui.get_text_kerning();
    d.anti_alias_mode = TextAntiAliasMode::from_index(ui.get_text_aa_mode());
    d.anti_alias = d.anti_alias_mode != TextAntiAliasMode::None;
    d.vertical_text = ui.get_text_vertical();
    d.warp_style = TextWarpStyle::from_index(ui.get_text_warp());
    d.warp_bend = ui.get_text_warp_bend().clamp(-1.0, 1.0);
    d.warp_horizontal = ui.get_text_warp_horizontal();
    d.warp_h_distort = ui.get_text_warp_h_distort().clamp(-1.0, 1.0);
    d.warp_v_distort = ui.get_text_warp_v_distort().clamp(-1.0, 1.0);
    d.h_scale = ui.get_text_h_scale().clamp(0.25, 4.0);
    d.v_scale = ui.get_text_v_scale().clamp(0.25, 4.0);
    d.baseline_shift = ui.get_text_baseline_shift().clamp(-200.0, 200.0);
    d.strikethrough = ui.get_text_strikethrough();
    d.all_caps = ui.get_text_all_caps();
    d.small_caps = ui.get_text_small_caps();
    d.superscript = ui.get_text_superscript();
    d.subscript = ui.get_text_subscript();
    d.indent_left = ui.get_text_indent_left().clamp(0.0, 400.0);
    d.para_spacing = ui.get_text_para_spacing().clamp(0.0, 200.0);
    d.outline_width = ui.get_text_outline_w().clamp(0.0, 24.0);
    let oc = ui.get_text_outline_color();
    d.outline_color = [oc.red(), oc.green(), oc.blue(), 255];
    d.shadow_enabled = ui.get_text_shadow();
    d.opacity = ui.get_text_opacity().clamp(0.05, 1.0);
    d.is_vector = ui.get_text_is_vector();
    d.raster_scale = ui.get_text_raster_scale().clamp(0.25, 4.0);
    d
}

fn text_handle_hit(td: &TextLayerData, px: f32, py: f32, zoom: f32) -> TextDragMode {
    let tol = (12.0 / zoom.max(0.15)).clamp(8.0, 32.0);
    let bbox = measure_text_bbox(td);
    let corners = rotated_box_corners(bbox, td.rotation_deg);
    let cx = bbox.0 + bbox.2 * 0.5;
    let cy = bbox.1 + bbox.3 * 0.5;
    let rot_knob = rotate_pt(cx, bbox.1 - 28.0, cx, cy, td.rotation_deg);
    if (px - rot_knob.0).hypot(py - rot_knob.1) <= tol * 1.2 {
        return TextDragMode::Rotate;
    }
    let handles = [
        corners[0],
        corners[1],
        corners[2],
        corners[3],
        (
            (corners[0].0 + corners[1].0) * 0.5,
            (corners[0].1 + corners[1].1) * 0.5,
        ),
        (
            (corners[1].0 + corners[2].0) * 0.5,
            (corners[1].1 + corners[2].1) * 0.5,
        ),
        (
            (corners[2].0 + corners[3].0) * 0.5,
            (corners[2].1 + corners[3].1) * 0.5,
        ),
        (
            (corners[3].0 + corners[0].0) * 0.5,
            (corners[3].1 + corners[0].1) * 0.5,
        ),
    ];
    for (idx, (hx, hy)) in handles.iter().enumerate() {
        if (px - hx).hypot(py - hy) <= tol {
            return TextDragMode::Resize(idx);
        }
    }
    TextDragMode::None
}

fn active_text_sel(rt: &EditorRuntime, text_len: usize) -> Option<(usize, usize)> {
    if text_len == 0 {
        return None;
    }
    if rt.text_all_selected {
        return Some((0, text_len));
    }
    let anchor = rt.text_sel_anchor?;
    let a = anchor.min(rt.text_caret).min(text_len);
    let b = anchor.max(rt.text_caret).min(text_len);
    if a < b { Some((a, b)) } else { None }
}

fn push_canvas_preview_only(weak: &slint::Weak<MainWindow>, st: &AppState, quick_mask: bool) {
    let Some(stack) = &st.layer_stack else { return };
    let ov = CanvasOverlay {
        quick_mask,
        drag_rect: st.editor_rt.drag_rect,
        drag_line: st.editor_rt.drag_line,
        pen_points: &st.editor_rt.pen_pts,
        lasso_points: &st.editor_rt.lasso_pts,
        count_marks: &st.editor_rt.count_marks,
        crop_frame: st.editor_rt.crop_frame,
        clone_source: st.editor_rt.clone_source,
        brush_cursor: st.editor_rt.brush_cursor,
        text_box_corners: None,
        text_rot_handle: None,
        text_caret: None,
    };
    let (mut w, mut h, mut comp) = stack.composite_display_with_overlays(&ov, 2560);
    if w.max(h) > 2560 {
        let (pw, ph, proxy) = rustyphotos_codec::fast_downscale_rgba(w, h, &comp, 2560);
        w = pw;
        h = ph;
        comp = proxy;
    }
    let show_orig = weak.upgrade().is_some_and(|u| u.get_compare_original());
    if !show_orig && !st.edits.is_identity() {
        let (ew, eh, edited) = rustyphotos_codec::apply_edits(w, h, &comp, &st.edits);
        w = ew;
        h = eh;
        comp = edited;
    }
    checkerboard_under(w, &mut comp);
    if let Some(ui) = weak.upgrade() {
        ui.set_current_image(to_slint_img(w, h, &comp));
        ui.set_has_image(true);
        ui.set_image_dimensions(SharedString::from(format!(
            "{} × {} px",
            stack.width, stack.height
        )));
        ui.set_megapixels(SharedString::from(format!(
            "{:.1} MP",
            (stack.width as f64 * stack.height as f64) / 1_000_000.0
        )));
        ui.set_text_doc_w(stack.width as f32);
        ui.set_text_doc_h(stack.height as f32);
        let zf = ui.get_zoom_factor().max(0.05);
        let dash_doc = ((5.0 / zf).round() as usize).clamp(1, 32);
        let has_sel = stack.has_selection() && !quick_mask;
        ui.set_has_sel_ants(has_sel);
        if has_sel {
            let phase = usize::try_from(ui.get_ants_phase().max(0)).unwrap_or(0);
            let (se, so) = stack.selection_marching_ants_svg(dash_doc, phase);
            ui.set_sel_svg_even(SharedString::from(se));
            ui.set_sel_svg_odd(SharedString::from(so));
        } else {
            ui.set_sel_svg_even(SharedString::from(""));
            ui.set_sel_svg_odd(SharedString::from(""));
        }
        let (le, lo) = rustyphotos_codec::layers::LayerStack::lasso_dashed_svg(
            &st.editor_rt.lasso_pts,
            (5.0 / zf).max(0.8),
        );
        ui.set_lasso_svg_even(SharedString::from(le));
        ui.set_lasso_svg_odd(SharedString::from(lo));
    }
}

fn push_layer_composite(weak: &slint::Weak<MainWindow>, st: &AppState, quick_mask: bool) {
    let Some(stack) = &st.layer_stack else { return };
    let tool = weak.upgrade().map_or(7, |u| u.get_editor_tool());
    push_canvas_preview_only(weak, st, quick_mask);
    let can_u = stack.can_undo();
    let can_r = stack.can_redo();
    let ai_used = stack.used_ai_or_inpaint;
    let layer_summary = format!("{} layer(s)", stack.layers.len());
    let hist_vec: Vec<SharedString> = stack
        .history_labels()
        .into_iter()
        .map(SharedString::from)
        .collect();
    let hist_summary = format!("{} edit step(s)", hist_vec.len());

    // Build top-to-bottom LayerRows matching Photoshop stacking order!
    let stack_w = stack.width.max(1);
    let stack_h = stack.height.max(1);
    let make_layer_thumb = |l: &rustyphotos_codec::layers::Layer| -> slint::Image {
        const TW: u32 = 32;
        const TH: u32 = 32;
        let mut buf = vec![0u8; (TW * TH * 4) as usize];
        let lw = stack_w;
        let lh = stack_h;
        let scale = (TW as f32 / lw as f32).min(TH as f32 / lh as f32);
        let rw = ((lw as f32) * scale).round().max(1.0) as u32;
        let rh = ((lh as f32) * scale).round().max(1.0) as u32;
        let ox = (TW - rw) / 2;
        let oy = (TH - rh) / 2;
        for ty in 0..TH {
            for tx in 0..TW {
                let checker = if ((tx / 4) + (ty / 4)) % 2 == 0 {
                    225u8
                } else {
                    195u8
                };
                let di = ((ty * TW + tx) * 4) as usize;
                buf[di] = checker;
                buf[di + 1] = checker;
                buf[di + 2] = checker;
                buf[di + 3] = 255;
                if tx >= ox && tx < ox + rw && ty >= oy && ty < oy + rh {
                    let sx = (((tx - ox) as f32 / scale).floor() as u32).min(lw - 1);
                    let sy = (((ty - oy) as f32 / scale).floor() as u32).min(lh - 1);
                    let si = ((sy * lw + sx) * 4) as usize;
                    if si + 3 < l.rgba.len() {
                        let a = l.rgba[si + 3] as u32;
                        if a > 0 {
                            let inv = 255 - a;
                            buf[di] = ((l.rgba[si] as u32 * a + checker as u32 * inv) / 255) as u8;
                            buf[di + 1] =
                                ((l.rgba[si + 1] as u32 * a + checker as u32 * inv) / 255) as u8;
                            buf[di + 2] =
                                ((l.rgba[si + 2] as u32 * a + checker as u32 * inv) / 255) as u8;
                        }
                    }
                }
            }
        }
        to_slint_img(TW, TH, &buf)
    };
    let rows: Vec<LayerRow> = stack
        .layers
        .iter()
        .enumerate()
        .rev()
        .map(|(idx, l)| {
            let bi = usize::try_from(blend_mode_to_index(l.blend_mode)).unwrap_or(0);
            LayerRow {
                index: i32::try_from(idx).unwrap_or(0),
                name: SharedString::from(&l.name),
                visible: l.visible,
                active: idx == stack.active_index,
                opacity_pct: (l.opacity * 100.0).round() as i32,
                blend_name: SharedString::from(*BLEND_MODE_NAMES.get(bi).unwrap_or(&"Normal")),
                locked: l.locked,
                thumbnail: make_layer_thumb(l),
                is_text: l.text_data.is_some(),
            }
        })
        .collect();

    let (active_op, active_blend) =
        stack
            .layers
            .get(stack.active_index)
            .map_or((1.0, "Normal"), |l| {
                let bi = usize::try_from(blend_mode_to_index(l.blend_mode)).unwrap_or(0);
                (l.opacity, *BLEND_MODE_NAMES.get(bi).unwrap_or(&"Normal"))
            });

    if let Some(ui) = weak.upgrade() {
        ui.set_editor_can_undo(can_u);
        ui.set_editor_can_redo(can_r);
        ui.set_editor_ai_used(ai_used);
        ui.set_layer_summary(SharedString::from(layer_summary));
        ui.set_history_summary(SharedString::from(hist_summary));
        ui.set_editor_layer_opacity(active_op);
        ui.set_editor_layer_blend(SharedString::from(active_blend));
        ui.set_editor_layer_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
        ui.set_editor_history_steps(ModelRc::from(Rc::new(VecModel::from(hist_vec))));
        ui.set_editor_fg_color(rgba_color_to_slint(stack.fg_color));
        ui.set_editor_bg_color(rgba_color_to_slint(stack.bg_color));
        if (st.editor_rt.text_editing || tool == 15)
            && let Some(td) = stack
                .layers
                .get(stack.active_index)
                .and_then(|l| l.text_data.as_ref())
        {
            let bbox = measure_text_bbox(td);
            let cx = bbox.0 + bbox.2 * 0.5;
            let cy = bbox.1 + bbox.3 * 0.5;
            let ((rx0, ry0), (rx1, ry1)) = caret_segment(td, st.editor_rt.text_caret);
            let (ux, uy0) = rotate_pt(rx0, ry0, cx, cy, -td.rotation_deg);
            let (ux1, uy1) = rotate_pt(rx1, ry1, cx, cy, -td.rotation_deg);
            ui.set_text_box_visible(true);
            ui.set_text_doc_w(stack.width as f32);
            ui.set_text_doc_h(stack.height as f32);
            ui.set_text_box_x(bbox.0);
            ui.set_text_box_y(bbox.1);
            ui.set_text_box_w(bbox.2);
            ui.set_text_box_h(bbox.3);
            ui.set_text_box_rot(td.rotation_deg);
            ui.set_text_caret_on(st.editor_rt.text_caret_visible);
            ui.set_text_caret_x(ux);
            ui.set_text_caret_x1(ux1);
            ui.set_text_caret_y0(uy0);
            ui.set_text_caret_y1(uy1);
            if let Some((sa, sb)) = active_text_sel(&st.editor_rt, td.text.len())
                && let Some((hx, hy, hw, hh)) =
                    rustyphotos_codec::text_engine::selection_highlight_rect(td, sa, sb)
            {
                ui.set_text_sel_visible(true);
                ui.set_text_sel_x(hx);
                ui.set_text_sel_y(hy);
                ui.set_text_sel_w(hw);
                ui.set_text_sel_h(hh);
            } else {
                ui.set_text_sel_visible(false);
            }
        } else {
            ui.set_text_box_visible(false);
            ui.set_text_caret_on(false);
        }
    }
}

fn case_log_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("forensic").join("case_log.jsonl"))
}

fn rgba_color_to_slint(c: [u8; 4]) -> Color {
    Color::from_rgb_u8(c[0], c[1], c[2])
}

/// Wires ALL real interactive Photoshop/Illustrator tools, Layers/History, Create Studio,
/// Forensic v1.8.0, AI Pack verifier, and Privacy URL preview callbacks.
#[allow(clippy::too_many_lines)]
pub fn wire_v180(ui: &MainWindow, state: &Arc<Mutex<AppState>>) {
    let weak = ui.as_weak();

    if let Ok(st) = state.lock() {
        let count = st.people_db.people.len();
        ui.set_people_count_text(SharedString::from(format!(
            "{count} people stored locally (off by default)."
        )));
        ui.set_editor_split_top_h(st.prefs.editor_split_top_h.clamp(112.0, 560.0));
        ui.set_editor_dock_w(st.prefs.editor_dock_w.clamp(276.0, 540.0));
    }

    // ── Gallery Left Navigation Rail ──
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_gallery_nav_selected(move |nav| {
            let Some(ui) = w.upgrade() else { return };
            match nav {
                0 => {
                    ui.set_app_mode(1);
                    if let Ok(mut st) = s.lock() {
                        st.filter.favorites_only = false;
                        st.filter.format_filter = 0;
                        st.filter.size_filter = 0;
                        ui.set_gallery_favorites_only(false);
                        ui.set_gallery_format_filter(0);
                        ui.set_gallery_size_filter(0);
                        refresh_gallery(&w, &mut st, 0);
                    }
                }
                1 => {
                    ui.set_app_mode(1);
                    if let Ok(mut st) = s.lock() {
                        st.filter.favorites_only = true;
                        ui.set_gallery_favorites_only(true);
                        refresh_gallery(&w, &mut st, 0);
                    }
                }
                2 => {
                    ui.set_app_mode(1);
                    if let Ok(mut st) = s.lock() {
                        let count = st.people_db.people.len();
                        ui.set_people_count_text(SharedString::from(format!(
                            "{count} people stored locally ({})",
                            if st.prefs.people_enabled {
                                "clustering enabled"
                            } else {
                                "off by default"
                            }
                        )));
                        refresh_gallery(&w, &mut st, 0);
                    }
                }
                3 => {
                    ui.set_app_mode(1);
                    let tab = ui.get_albums_filter_tab();
                    ui.invoke_apply_albums_filter(tab);
                }
                4 => {
                    ui.set_app_mode(4);
                    refresh_memory_cards_ui(&w, &s);
                    set_status(&w, "Smart Memories — 100% offline (0 MB AI weights)");
                }
                5 => {
                    ui.set_app_mode(3);
                    render_create_preview(&w, &s);
                }
                6 => {
                    ui.set_app_mode(1);
                    ui.invoke_open_folder();
                }
                _ => {}
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_apply_albums_filter(move |tab| {
            let Some(ui) = w.upgrade() else { return };
            if let Ok(mut st) = s.lock() {
                st.filter.favorites_only = tab == 1;
                st.filter.format_filter = match tab {
                    2 => 5, // BMP / TIFF / RAW
                    3 => 2, // PNG
                    _ => 0,
                };
                st.filter.size_filter = if tab == 4 { 3 } else { 0 }; // > 5 MB
                ui.set_gallery_favorites_only(st.filter.favorites_only);
                ui.set_gallery_format_filter(st.filter.format_filter);
                ui.set_gallery_size_filter(st.filter.size_filter);
                refresh_gallery(&w, &mut st, 0);
            }
        });
    }
    {
        let w = weak.clone();
        ui.on_open_ai_settings(move || {
            if let Some(ui) = w.upgrade() {
                ui.set_settings_tab(5);
                ui.set_show_settings(true);
            }
        });
    }

    // ── Tool Switch (ALWAYS sync editor_tool index + label + reset sub_tool!) ──
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_select_tool(move |idx| {
            if let Some(ui) = w.upgrade() {
                ui.set_editor_tool(idx);
                ui.set_editor_tool_name(SharedString::from(editor_tool_label(idx)));
                ui.set_editor_sub_tool(0);
                ui.set_editor_flyout_open(false);
            }
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
            {
                st.editor_rt.dragging = false;
                st.editor_rt.drag_rect = None;
                st.editor_rt.drag_line = None;
                st.editor_rt.last_stroke_px = None;
                if !is_brush_tool(idx) {
                    st.editor_rt.brush_cursor = None;
                }
                if idx != 2 {
                    st.editor_rt.lasso_pts.clear();
                }
                let qm = w.upgrade().is_some_and(|u| u.get_editor_quick_mask());
                push_layer_composite(&w, &st, qm);
            }
        });
    }

    // ── Authentic Photoshop Right-Click Flyout Sub-Tool Menus ──
    {
        let w = weak.clone();
        ui.on_editor_request_flyout(move |tool_id| {
            if let Some(ui) = w.upgrade() {
                let variants = flyout_variants_for(tool_id);
                ui.set_editor_flyout_variants(ModelRc::from(Rc::new(VecModel::from(variants))));
                ui.set_editor_flyout_open(true);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_select_flyout_variant(move |tool_id, sub_idx| {
            let variants = flyout_variants_for(tool_id);
            let chosen_name = variants
                .iter()
                .find(|v| v.sub_index == sub_idx)
                .map(|v| v.name.to_string())
                .unwrap_or_else(|| editor_tool_label(tool_id).to_owned());
            if let Some(ui) = w.upgrade() {
                ui.set_editor_tool(tool_id);
                ui.set_editor_sub_tool(sub_idx);
                ui.set_editor_tool_name(SharedString::from(&chosen_name));
                ui.set_editor_flyout_open(false);
            }
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
            {
                st.editor_rt.dragging = false;
                st.editor_rt.drag_rect = None;
                st.editor_rt.drag_line = None;
                st.editor_rt.last_stroke_px = None;
                if !is_brush_tool(tool_id) {
                    st.editor_rt.brush_cursor = None;
                }
                if tool_id != 2 {
                    st.editor_rt.lasso_pts.clear();
                }
                let qm = w.upgrade().is_some_and(|u| u.get_editor_quick_mask());
                push_layer_composite(&w, &st, qm);
            }
            set_status(&w, format!("Active tool: {chosen_name}"));
        });
    }
    {
        // Photoshop Shift+<key> cycles sub-tool variants inside a tool group!
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_cycle_tool(move |tool_id| {
            let variants = flyout_variants_for(tool_id);
            if variants.is_empty() {
                return;
            }
            let next_idx = if let Some(ui) = w.upgrade() {
                if ui.get_editor_tool() == tool_id {
                    let cur = ui.get_editor_sub_tool();
                    let pos = variants
                        .iter()
                        .position(|v| v.sub_index == cur)
                        .unwrap_or(0);
                    variants[(pos + 1) % variants.len()].sub_index
                } else {
                    variants[0].sub_index
                }
            } else {
                variants[0].sub_index
            };
            let chosen_name = variants
                .iter()
                .find(|v| v.sub_index == next_idx)
                .map(|v| v.name.to_string())
                .unwrap_or_else(|| editor_tool_label(tool_id).to_owned());
            if let Some(ui) = w.upgrade() {
                ui.set_editor_tool(tool_id);
                ui.set_editor_sub_tool(next_idx);
                ui.set_editor_tool_name(SharedString::from(&chosen_name));
                ui.set_editor_flyout_open(false);
            }
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
            {
                st.editor_rt.dragging = false;
                st.editor_rt.drag_rect = None;
                st.editor_rt.drag_line = None;
                st.editor_rt.last_stroke_px = None;
                if !is_brush_tool(tool_id) {
                    st.editor_rt.brush_cursor = None;
                }
                let qm = w.upgrade().is_some_and(|u| u.get_editor_quick_mask());
                push_layer_composite(&w, &st, qm);
            }
            set_status(&w, format!("Active tool: {chosen_name}"));
        });
    }
    {
        // Hover brush ring is rendered on the GPU in app.slint at 144 FPS with 0% CPU overhead,
        // so hover never triggers a software full-image recomposite on 12-24MP photos.
        let s = Arc::clone(state);
        ui.on_editor_hover(move |_mx, _my, _vw, _vh| {
            if let Ok(mut st) = s.lock() {
                st.editor_rt.brush_cursor = None;
            }
        });
    }

    // ── REAL Interactive Canvas Pointer Engine (ALL 19 Photoshop/Illustrator Tools!) ──
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_pointer(move |phase, mx, my, vw, vh, alt, shift| {
            let Some(ui) = w.upgrade() else { return };
            let tool = ui.get_editor_tool();
            let sub = ui.get_editor_sub_tool();
            let size = ui.get_brush_size().max(2.0);
            let hardness = ui.get_brush_hardness().clamp(0.05, 1.0);
            let brush_op = (ui.get_brush_opacity() / 100.0).clamp(0.01, 1.0);
            let brush_flow = (ui.get_brush_flow() / 100.0).clamp(0.01, 1.0);
            let tol = ui.get_editor_wand_tolerance().clamp(2.0, 150.0) as u8;
            let magic_contig = ui.get_magic_contiguous();
            let magic_aa = ui.get_magic_anti_alias();
            let magic_sample_all = ui.get_magic_sample_all();
            let stamp_pat = ui.get_stamp_pattern();
            let qm = ui.get_editor_quick_mask();
            let zoom = ui.get_zoom_factor();
            let pan_x = ui.get_pan_x();
            let pan_y = ui.get_pan_y();

            let Ok(mut st) = s.lock() else { return };
            if !ensure_layer_stack(&mut st) {
                return;
            }
            let Some((iw, ih)) = st.layer_stack.as_ref().map(|ls| (ls.width, ls.height)) else {
                return;
            };
            let Some((px, py)) = canvas_to_image_px(mx, my, vw, vh, iw, ih, zoom, pan_x, pan_y)
            else {
                return;
            };
            let (ux, uy) = (px.round() as u32, py.round() as u32);

            // Fast Modifier: Hold Alt while painting/retouching -> temporary Eyedropper sample!
            if phase == 0 && alt && matches!(tool, 6 | 7 | 10 | 11) {
                if let Some(ls) = &mut st.layer_stack {
                    let c = ls.sample_color(ux, uy);
                    ls.fg_color = c;
                    set_status(
                        &w,
                        format!("Alt+Sampled #{:02X}{:02X}{:02X}", c[0], c[1], c[2]),
                    );
                }
                push_layer_composite(&w, &st, qm);
                return;
            }

            // Handle Clone Source pick mode or Alt+Click
            if phase == 0 && tool == 8 && (alt || st.editor_rt.clone_pick_next) {
                st.editor_rt.clone_source = Some((ux, uy));
                st.editor_rt.clone_pick_next = false;
                st.editor_rt.clone_offset = None;
                push_layer_composite(&w, &st, qm);
                set_status(&w, format!("Clone source set at ({ux}, {uy})"));
                return;
            }

            match phase {
                0 => {
                    // Pointer DOWN
                    st.editor_rt.dragging = true;
                    st.editor_rt.move_pushed = false;
                    st.editor_rt.selection_dragging = false;
                    st.editor_rt.selection_cut_started = false;
                    st.editor_rt.start_px = (px, py);
                    st.editor_rt.last_px = (px, py);
                    let sel_op = if shift {
                        SelectionOp::Add
                    } else if alt {
                        SelectionOp::Subtract
                    } else {
                        SelectionOp::from_index(ui.get_editor_sel_mode())
                    };
                    let inside_sel = !shift
                        && !alt
                        && sel_op == SelectionOp::Replace
                        && st
                            .layer_stack
                            .as_ref()
                            .is_some_and(|ls| ls.point_in_selection(ux, uy));
                    match tool {
                        0 if alt => {
                            if let Some(ls) = &mut st.layer_stack {
                                ls.duplicate_active_layer();
                                st.editor_rt.move_pushed = true;
                                set_status(&w, "Alt+Drag: duplicated active layer");
                            }
                        }
                        0 => {}
                        1..=3 if inside_sel => {
                            st.editor_rt.selection_dragging = true;
                            set_status(&w, "Drag to cut & move selection");
                        }
                        1 => {
                            st.editor_rt.drag_rect = Some((ux, uy, ux, uy));
                        }
                        2 => {
                            if sub == 1 {
                                st.editor_rt.lasso_pts.push((px, py));
                            } else {
                                let pt = if sub == 2 {
                                    st.layer_stack
                                        .as_ref()
                                        .map_or((px, py), |ls| ls.snap_magnetic_edge(px, py, 8))
                                } else {
                                    (px, py)
                                };
                                st.editor_rt.lasso_pts = vec![pt];
                            }
                        }
                        3 => {
                            if let Some(ls) = &mut st.layer_stack {
                                if sub == 1 {
                                    let n = ls.quick_select_brush(
                                        ux,
                                        uy,
                                        (size * 0.5).max(8.0) as u32,
                                        tol,
                                        sel_op,
                                    );
                                    set_status(&w, format!("Quick Select: {n} px"));
                                } else {
                                    let n = ls.select_magic_wand_full(
                                        ux,
                                        uy,
                                        tol,
                                        magic_contig,
                                        magic_aa,
                                        magic_sample_all,
                                        sel_op,
                                    );
                                    set_status(&w, format!("Magic Wand selected {n} px (tol {tol})"));
                                }
                            }
                        }
                        4 => {
                            st.editor_rt.crop_frame = Some((ux, uy, ux, uy));
                        }
                        5 => {
                            if sub == 0 {
                                if let Some(ls) = &mut st.layer_stack {
                                    let c = ls.sample_color(ux, uy);
                                    ls.fg_color = c;
                                    set_status(
                                        &w,
                                        format!("Sampled #{:02X}{:02X}{:02X}", c[0], c[1], c[2]),
                                    );
                                }
                            } else if sub == 2 {
                                st.editor_rt.count_marks.push((ux, uy));
                                set_status(
                                    &w,
                                    format!(
                                        "Count marker #{} placed",
                                        st.editor_rt.count_marks.len()
                                    ),
                                );
                            }
                        }
                        6 => {
                            let clone_src = st.editor_rt.clone_source;
                            let mut new_off = None;
                            if sub == 2 && alt {
                                st.editor_rt.clone_source = Some((ux, uy));
                                st.editor_rt.clone_offset = None;
                                st.editor_rt.dragging = false;
                                set_status(&w, format!("Healing source set at ({ux}, {uy})"));
                            } else if let Some(ls) = &mut st.layer_stack {
                                ls.push_undo(if sub == 1 {
                                    "Red Eye"
                                } else if sub == 2 {
                                    "Healing Brush"
                                } else if sub == 3 {
                                    "Patch / Remove"
                                } else {
                                    "Spot Heal"
                                });
                                if sub == 1 {
                                    ls.reduce_red_eye(ux, uy, (size * 0.5) as u32);
                                } else if sub == 2 {
                                    if let Some((csx, csy)) = clone_src {
                                        let ox = csx as i32 - px.round() as i32;
                                        let oy = csy as i32 - py.round() as i32;
                                        new_off = Some((ox, oy));
                                        ls.healing_brush_dab(
                                            px,
                                            py,
                                            csx as f32,
                                            csy as f32,
                                            size * 0.5,
                                        );
                                    } else {
                                        ls.spot_heal(ux, uy, (size * 0.5) as u32);
                                    }
                                } else if sub == 3 {
                                    ls.multi_pass_inpaint_dab(ux, uy, (size * 0.5).max(4.0) as u32);
                                } else {
                                    ls.spot_heal(ux, uy, (size * 0.5) as u32);
                                }
                            }
                            if let Some(off) = new_off {
                                st.editor_rt.clone_offset = Some(off);
                            }
                        }
                        7 => {
                            let prev_pt = if shift {
                                st.editor_rt.last_stroke_px
                            } else {
                                None
                            };
                            if sub == 3 {
                                let sampled = st
                                    .layer_stack
                                    .as_ref()
                                    .map(|ls| ls.sample_color(ux, uy))
                                    .unwrap_or([128, 128, 128, 255]);
                                st.editor_rt.mixer_reservoir = Some(sampled);
                                if let Some(ls) = &mut st.layer_stack {
                                    ls.push_undo("Mixer Brush");
                                    let mut res = sampled;
                                    ls.mixer_brush_dab(px, py, size * 0.5, hardness, 0.35, &mut res);
                                    st.editor_rt.mixer_reservoir = Some(res);
                                }
                            } else if let Some(ls) = &mut st.layer_stack {
                                ls.push_undo(if sub == 1 {
                                    "Pencil"
                                } else if sub == 2 {
                                    "Color Replace"
                                } else {
                                    "Brush"
                                });
                                ls.begin_stroke();
                                let fg = ls.fg_color;
                                let hard = if sub == 1 { 0.99 } else { hardness };
                                let (sx, sy) = prev_pt.unwrap_or((px, py));
                                ls.stroke_segment_ex(
                                    sx,
                                    sy,
                                    px,
                                    py,
                                    size * 0.5,
                                    hard,
                                    brush_op,
                                    brush_flow,
                                    fg,
                                    false,
                                    sub == 2,
                                );
                            }
                            st.editor_rt.last_stroke_px = Some((px, py));
                        }
                        8 => {
                            if sub == 1 {
                                if let Some(ls) = &mut st.layer_stack {
                                    ls.push_undo("Pattern Stamp");
                                    let (fg, bg) = (ls.fg_color, ls.bg_color);
                                    ls.pattern_stamp_dab(
                                        px,
                                        py,
                                        size * 0.5,
                                        hardness,
                                        brush_op,
                                        stamp_pat,
                                        fg,
                                        bg,
                                    );
                                }
                            } else if let Some((sx, sy)) = st.editor_rt.clone_source {
                                st.editor_rt.clone_offset =
                                    Some((sx as i32 - ux as i32, sy as i32 - uy as i32));
                                if let Some(ls) = &mut st.layer_stack {
                                    ls.push_undo("Clone Stamp");
                                    ls.clone_dab(px, py, sx as f32, sy as f32, size * 0.5, 0.9);
                                }
                            } else {
                                set_status(
                                    &w,
                                    "Alt+Click (or press Set Source) first to pick clone source!",
                                );
                            }
                        }
                        9 => {
                            if let Some(ls) = &mut st.layer_stack {
                                ls.push_undo(if sub == 1 {
                                    "Art History Brush"
                                } else {
                                    "History Brush"
                                });
                                if sub == 1 {
                                    ls.art_history_dab(px, py, 4.0, -3.0, size * 0.5, brush_op);
                                } else {
                                    ls.history_brush_dab_ex(px, py, size * 0.5, hardness, 0.85);
                                }
                            }
                        }
                        10 => {
                            let prev_pt = if shift {
                                st.editor_rt.last_stroke_px
                            } else {
                                None
                            };
                            let mut new_bg_sample = None;
                            if let Some(ls) = &mut st.layer_stack {
                                ls.push_undo(if alt {
                                    "Erase to History"
                                } else if sub == 1 {
                                    "Magic Eraser"
                                } else if sub == 2 {
                                    "Background Eraser"
                                } else {
                                    "Eraser"
                                });
                                if alt {
                                    ls.history_brush_dab_ex(px, py, size * 0.5, hardness, brush_op / 100.0);
                                } else if sub == 1 {
                                    let n = ls.flood_fill_or_erase_ex(
                                        ux,
                                        uy,
                                        tol,
                                        [0, 0, 0, 0],
                                        true,
                                        magic_contig,
                                        magic_aa,
                                        magic_sample_all,
                                    );
                                    set_status(&w, format!("Magic erased {n} px"));
                                } else if sub == 2 {
                                    let sample = ls.sample_color(ux, uy);
                                    new_bg_sample = Some(sample);
                                    ls.background_erase_dab(px, py, size * 0.5, sample, tol);
                                } else {
                                    ls.begin_stroke();
                                    let (sx, sy) = prev_pt.unwrap_or((px, py));
                                    ls.stroke_segment_ex(
                                        sx,
                                        sy,
                                        px,
                                        py,
                                        size * 0.5,
                                        hardness,
                                        brush_op,
                                        brush_flow,
                                        [0, 0, 0, 0],
                                        true,
                                        false,
                                    );
                                }
                            }
                            if let Some(sample) = new_bg_sample {
                                st.editor_rt.bg_eraser_sample = Some(sample);
                            }
                            if sub == 0 {
                                st.editor_rt.last_stroke_px = Some((px, py));
                            } else {
                                st.editor_rt.last_stroke_px = None;
                            }
                        }
                        11 => {
                            if sub == 1
                                && let Some(ls) = &mut st.layer_stack
                            {
                                ls.push_undo("Paint Bucket");
                                let fg = ls.fg_color;
                                let n = ls.flood_fill_or_erase_ex(
                                    ux,
                                    uy,
                                    tol,
                                    fg,
                                    false,
                                    magic_contig,
                                    magic_aa,
                                    magic_sample_all,
                                );
                                set_status(&w, format!("Bucket filled {n} px"));
                            } else {
                                st.editor_rt.drag_line = Some((ux, uy, ux, uy));
                            }
                        }
                        12 => {
                            if let Some(ls) = &mut st.layer_stack {
                                ls.push_undo(if sub == 1 {
                                    "Sharpen"
                                } else if sub == 2 {
                                    "Smudge"
                                } else {
                                    "Blur"
                                });
                                ls.focus_dab(px, py, px, py, size * 0.5, sub);
                            }
                        }
                        13 => {
                            if let Some(ls) = &mut st.layer_stack {
                                ls.push_undo(if sub == 1 {
                                    "Burn"
                                } else if sub == 2 {
                                    "Sponge"
                                } else {
                                    "Dodge"
                                });
                                ls.tone_dab(px, py, size * 0.5, 0.42, sub == 0, sub == 2);
                            }
                        }
                        14 => {
                            st.editor_rt.pen_pts.push((px, py));
                            set_status(
                                &w,
                                format!(
                                    "Pen anchor #{} placed (click Stroke or Fill)",
                                    st.editor_rt.pen_pts.len()
                                ),
                            );
                        }
                        15 => {
                            let active_td = st
                                .layer_stack
                                .as_ref()
                                .and_then(|ls| ls.layers.get(ls.active_index))
                                .and_then(|l| l.text_data.clone());
                            if let Some(td) = active_td {
                                let hit = text_handle_hit(&td, px, py, zoom);
                                if hit != TextDragMode::None {
                                    if let Some(ls) = &mut st.layer_stack {
                                        ls.push_undo("Transform Text");
                                    }
                                    st.editor_rt.text_drag_mode = hit;
                                    st.editor_rt.text_drag_orig = Some(td);
                                    push_layer_composite(&w, &st, qm);
                                    return;
                                }
                            }
                            let hit_layer = st
                                .layer_stack
                                .as_ref()
                                .and_then(|ls| ls.find_text_layer_at(px, py));
                            if let Some(idx) = hit_layer {
                                let td_opt = st.layer_stack.as_mut().and_then(|ls| {
                                    ls.active_index = idx;
                                    ls.layers.get(idx).and_then(|l| l.text_data.clone())
                                });
                                if let Some(td) = td_opt {
                                    sync_text_ui_from_data(&ui, &td);
                                    let new_c = hit_test_caret(&td, px, py);
                                    if shift && st.editor_rt.text_editing {
                                        if st.editor_rt.text_sel_anchor.is_none() {
                                            st.editor_rt.text_sel_anchor = Some(st.editor_rt.text_caret);
                                        }
                                    } else {
                                        st.editor_rt.text_sel_anchor = None;
                                        st.editor_rt.text_all_selected = false;
                                        ui.set_text_all_selected(false);
                                    }
                                    st.editor_rt.text_caret = new_c;
                                    st.editor_rt.text_caret_visible = true;
                                    if !st.editor_rt.text_editing {
                                        st.editor_rt.text_pre_edit = Some(td.clone());
                                        st.editor_rt.text_is_new = false;
                                    }
                                    st.editor_rt.text_editing = true;
                                    st.editor_rt.text_drag_mode = TextDragMode::Move;
                                    st.editor_rt.text_drag_orig = Some(td);
                                    ui.set_text_editing(true);
                                    set_status(
                                        &w,
                                        "Editing text · Drag to move · Ctrl+Enter to commit · Esc to cancel",
                                    );
                                }
                            } else {
                                if st.editor_rt.text_editing {
                                    let empty_cur = st
                                        .layer_stack
                                        .as_ref()
                                        .and_then(|ls| ls.layers.get(ls.active_index))
                                        .and_then(|l| l.text_data.as_ref())
                                        .is_some_and(|td| td.text.trim().is_empty());
                                    if empty_cur && let Some(ls) = &mut st.layer_stack {
                                        ls.delete_active_layer();
                                    }
                                    st.editor_rt.text_editing = false;
                                    st.editor_rt.text_pre_edit = None;
                                    ui.set_text_editing(false);
                                }
                                st.editor_rt.text_drag_mode = TextDragMode::CreateBox;
                                st.editor_rt.drag_rect = Some((ux, uy, ux, uy));
                            }
                        }
                        16 => {
                            if let Some(ls) = &mut st.layer_stack
                                && let Some(idx) = ls.pick_layer_at(ux, uy)
                            {
                                let name = ls.layers[idx].name.clone();
                                set_status(&w, format!("Selected layer '{name}'"));
                            }
                        }
                        17 | 20 => {
                            st.editor_rt.drag_rect = Some((ux, uy, ux, uy));
                        }
                        19 => {
                            st.editor_rt.dragging = false;
                            let new_z = if alt {
                                (zoom / 1.25).max(0.15)
                            } else {
                                (zoom * 1.25).min(8.0)
                            };
                            st.zoom = new_z;
                            crate::update_zoom_ui(&ui, new_z);
                            set_status(&w, format!("Zoom {}%", (new_z * 100.0).round() as i32));
                            return;
                        }
                        _ => {}
                    }
                    push_layer_composite(&w, &st, qm);
                }
                1 => {
                    // Pointer MOVE (drag)
                    if !st.editor_rt.dragging {
                        return;
                    }
                    let (lx, ly) = st.editor_rt.last_px;
                    let (dx, dy) = (px - lx, py - ly);
                    if dx.hypot(dy) < 1.0 {
                        return;
                    }
                    st.editor_rt.last_px = (px, py);

                    match tool {
                        0 | 16 => {
                            if !st.editor_rt.move_pushed {
                                if let Some(ls) = &mut st.layer_stack {
                                    ls.push_undo("Move Layer");
                                }
                                st.editor_rt.move_pushed = true;
                            }
                            if let Some(ls) = &mut st.layer_stack {
                                ls.translate_active_layer(dx.round() as i32, dy.round() as i32);
                            }
                        }
                        1..=3 if st.editor_rt.selection_dragging => {
                            if !st.editor_rt.selection_cut_started
                                && let Some(ls) = &mut st.layer_stack
                                && ls.cut_selection_to_new_layer()
                            {
                                st.editor_rt.selection_cut_started = true;
                            }
                            if st.editor_rt.selection_cut_started
                                && let Some(ls) = &mut st.layer_stack
                            {
                                let dxi = dx.round() as i32;
                                let dyi = dy.round() as i32;
                                ls.translate_active_layer(dxi, dyi);
                                ls.translate_selection(dxi, dyi);
                            }
                        }
                        1 | 17 | 20 => {
                            let (sx, sy) = st.editor_rt.start_px;
                            st.editor_rt.drag_rect =
                                Some((sx.round() as u32, sy.round() as u32, ux, uy));
                        }
                        2 => {
                            if sub == 2 {
                                let pt = st
                                    .layer_stack
                                    .as_ref()
                                    .map_or((px, py), |ls| ls.snap_magnetic_edge(px, py, 8));
                                st.editor_rt.lasso_pts.push(pt);
                            } else if sub == 0 {
                                // Pure Photoshop freehand Lasso hairline — NO diagonal blue line back to start!
                                st.editor_rt.lasso_pts.push((px, py));
                            }
                        }
                        3 if sub == 1 => {
                            if let Some(ls) = &mut st.layer_stack {
                                ls.quick_select_brush(
                                    ux,
                                    uy,
                                    (size * 0.5).max(8.0) as u32,
                                    tol,
                                    SelectionOp::Add,
                                );
                            }
                        }
                        4 => {
                            let (sx, sy) = st.editor_rt.start_px;
                            st.editor_rt.crop_frame =
                                Some((sx.round() as u32, sy.round() as u32, ux, uy));
                        }
                        5 if sub == 1 => {
                            let (sx, sy) = st.editor_rt.start_px;
                            st.editor_rt.drag_line =
                                Some((sx.round() as u32, sy.round() as u32, ux, uy));
                            let d = (px - sx).hypot(py - sy);
                            let ang = (py - sy).atan2(px - sx).to_degrees();
                            set_status(&w, format!("Ruler: {d:.1} px · Angle: {ang:.1}°"));
                        }
                        6 => {
                            let heal_off = st.editor_rt.clone_offset;
                            if let Some(ls) = &mut st.layer_stack {
                                if sub == 1 {
                                    ls.reduce_red_eye(ux, uy, (size * 0.5) as u32);
                                } else if sub == 2 {
                                    if let Some((ox, oy)) = heal_off {
                                        ls.healing_brush_dab(
                                            px,
                                            py,
                                            px + ox as f32,
                                            py + oy as f32,
                                            size * 0.5,
                                        );
                                    } else {
                                        ls.spot_heal(ux, uy, (size * 0.5) as u32);
                                    }
                                } else if sub == 3 {
                                    ls.multi_pass_inpaint_dab(ux, uy, (size * 0.5).max(4.0) as u32);
                                } else {
                                    ls.spot_heal(ux, uy, (size * 0.5) as u32);
                                }
                            }
                        }
                        7 => {
                            if sub == 3 {
                                let mut res = st.editor_rt.mixer_reservoir.unwrap_or([128, 128, 128, 255]);
                                if let Some(ls) = &mut st.layer_stack {
                                    ls.mixer_brush_dab(px, py, size * 0.5, hardness, 0.35, &mut res);
                                }
                                st.editor_rt.mixer_reservoir = Some(res);
                            } else if let Some(ls) = &mut st.layer_stack {
                                let fg = ls.fg_color;
                                let hard = if sub == 1 { 0.99 } else { hardness };
                                ls.stroke_segment_ex(
                                    lx,
                                    ly,
                                    px,
                                    py,
                                    size * 0.5,
                                    hard,
                                    brush_op,
                                    brush_flow,
                                    fg,
                                    false,
                                    sub == 2,
                                );
                            }
                            st.editor_rt.last_stroke_px = Some((px, py));
                        }
                        8 => {
                            if sub == 1 {
                                if let Some(ls) = &mut st.layer_stack {
                                    let (fg, bg) = (ls.fg_color, ls.bg_color);
                                    ls.pattern_stamp_dab(
                                        px,
                                        py,
                                        size * 0.5,
                                        hardness,
                                        brush_op,
                                        stamp_pat,
                                        fg,
                                        bg,
                                    );
                                }
                            } else if let Some((ox, oy)) = st.editor_rt.clone_offset
                                && let Some(ls) = &mut st.layer_stack
                            {
                                ls.clone_dab(
                                    px,
                                    py,
                                    px + ox as f32,
                                    py + oy as f32,
                                    size * 0.5,
                                    0.9,
                                );
                            }
                        }
                        9 => {
                            if let Some(ls) = &mut st.layer_stack {
                                if sub == 1 {
                                    ls.art_history_dab(px, py, px - lx, py - ly, size * 0.5, brush_op);
                                } else {
                                    ls.history_brush_segment(
                                        lx,
                                        ly,
                                        px,
                                        py,
                                        size * 0.5,
                                        hardness,
                                        0.85,
                                    );
                                }
                            }
                        }
                        10 if sub == 2 => {
                            if let Some(sample) = st.editor_rt.bg_eraser_sample
                                && let Some(ls) = &mut st.layer_stack
                            {
                                ls.background_erase_dab(px, py, size * 0.5, sample, tol);
                            }
                        }
                        10 if sub == 0 => {
                            if let Some(ls) = &mut st.layer_stack {
                                ls.stroke_segment_ex(
                                    lx,
                                    ly,
                                    px,
                                    py,
                                    size * 0.5,
                                    hardness,
                                    brush_op,
                                    brush_flow,
                                    [0, 0, 0, 0],
                                    true,
                                    false,
                                );
                            }
                            st.editor_rt.last_stroke_px = Some((px, py));
                        }
                        11 if sub == 0 => {
                            let (sx, sy) = st.editor_rt.start_px;
                            st.editor_rt.drag_line =
                                Some((sx.round() as u32, sy.round() as u32, ux, uy));
                        }
                        12 => {
                            if let Some(ls) = &mut st.layer_stack {
                                ls.focus_dab(px, py, lx, ly, size * 0.5, sub);
                            }
                        }
                        13 => {
                            if let Some(ls) = &mut st.layer_stack {
                                ls.tone_dab(px, py, size * 0.5, 0.42, sub == 0, sub == 2);
                            }
                        }
                        14 if sub == 1 => {
                            // Freeform Pen: dragging appends anchors smoothly along pointer
                            st.editor_rt.pen_pts.push((px, py));
                        }
                        14 if sub == 1 => {
                            // Freeform Pen: dragging appends anchors smoothly along pointer
                            st.editor_rt.pen_pts.push((px, py));
                        }
                        15 => {
                            let (sx, sy) = st.editor_rt.start_px;
                            match st.editor_rt.text_drag_mode {
                                TextDragMode::CreateBox => {
                                    st.editor_rt.drag_rect =
                                        Some((sx.round() as u32, sy.round() as u32, ux, uy));
                                }
                                TextDragMode::Move => {
                                    if (px - sx).hypot(py - sy) >= 4.0
                                        && let Some(orig) = st.editor_rt.text_drag_orig.clone()
                                    {
                                        if !st.editor_rt.move_pushed {
                                            if let Some(ls) = &mut st.layer_stack {
                                                ls.push_undo("Move Text");
                                            }
                                            st.editor_rt.move_pushed = true;
                                        }
                                        let mut updated = orig;
                                        updated.x += px - sx;
                                        updated.y += py - sy;
                                        if let Some(ls) = &mut st.layer_stack {
                                            ls.update_active_text_layer(updated);
                                        }
                                    }
                                }
                                TextDragMode::Resize(h_idx) => {
                                    if let Some(orig) = st.editor_rt.text_drag_orig.clone() {
                                        let (ldx, ldy) = rotate_pt(
                                            px - sx,
                                            py - sy,
                                            0.0,
                                            0.0,
                                            -orig.rotation_deg,
                                        );
                                        let mut updated = orig.clone();
                                        if orig.is_box {
                                            match h_idx {
                                                0 => {
                                                    let nw = (orig.box_width - ldx).max(24.0);
                                                    let nh = (orig.box_height - ldy).max(20.0);
                                                    updated.x += orig.box_width - nw;
                                                    updated.y += orig.box_height - nh;
                                                    updated.box_width = nw;
                                                    updated.box_height = nh;
                                                }
                                                1 => {
                                                    let nh = (orig.box_height - ldy).max(20.0);
                                                    updated.y += orig.box_height - nh;
                                                    updated.box_width = (orig.box_width + ldx).max(24.0);
                                                    updated.box_height = nh;
                                                }
                                                2 => {
                                                    updated.box_width = (orig.box_width + ldx).max(24.0);
                                                    updated.box_height = (orig.box_height + ldy).max(20.0);
                                                }
                                                3 => {
                                                    let nw = (orig.box_width - ldx).max(24.0);
                                                    updated.x += orig.box_width - nw;
                                                    updated.box_width = nw;
                                                    updated.box_height = (orig.box_height + ldy).max(20.0);
                                                }
                                                4 => {
                                                    let nh = (orig.box_height - ldy).max(20.0);
                                                    updated.y += orig.box_height - nh;
                                                    updated.box_height = nh;
                                                }
                                                5 => {
                                                    updated.box_width = (orig.box_width + ldx).max(24.0);
                                                }
                                                6 => {
                                                    updated.box_height = (orig.box_height + ldy).max(20.0);
                                                }
                                                7 => {
                                                    let nw = (orig.box_width - ldx).max(24.0);
                                                    updated.x += orig.box_width - nw;
                                                    updated.box_width = nw;
                                                }
                                                _ => {}
                                            }
                                        } else {
                                            let bbox = measure_text_bbox(&orig);
                                            let base_dim = bbox.2.max(bbox.3).max(24.0);
                                            let delta = match h_idx {
                                                0 | 3 | 7 => -ldx,
                                                4 => -ldy,
                                                6 => ldy,
                                                _ => ldx,
                                            };
                                            let scale = ((base_dim + delta) / base_dim).clamp(0.2, 6.0);
                                            updated.size_px = (orig.size_px * scale).clamp(6.0, 500.0);
                                            ui.set_text_size_px(updated.size_px);
                                        }
                                        if let Some(ls) = &mut st.layer_stack {
                                            ls.update_active_text_layer(updated);
                                        }
                                    }
                                }
                                TextDragMode::Rotate => {
                                    if let Some(orig) = st.editor_rt.text_drag_orig.clone() {
                                        let bbox = measure_text_bbox(&orig);
                                        let cx = bbox.0 + bbox.2 * 0.5;
                                        let cy = bbox.1 + bbox.3 * 0.5;
                                        let mut deg = (py - cy).atan2(px - cx).to_degrees() + 90.0;
                                        if shift {
                                            deg = (deg / 15.0).round() * 15.0;
                                        }
                                        let mut updated = orig;
                                        updated.rotation_deg = deg.rem_euclid(360.0);
                                        if let Some(ls) = &mut st.layer_stack {
                                            ls.update_active_text_layer(updated);
                                        }
                                    }
                                }
                                TextDragMode::None => {}
                            }
                        }
                        _ => {}
                    }
                    push_canvas_preview_only(&w, &st, qm);
                }
                2 => {
                    // Pointer UP (commit drag geometry!)
                    if !st.editor_rt.dragging {
                        return;
                    }
                    st.editor_rt.dragging = false;
                    if let Some(ls) = &mut st.layer_stack {
                        ls.end_stroke();
                    }
                    let (sx, sy) = st.editor_rt.start_px;
                    let (sxu, syu) = (sx.round() as u32, sy.round() as u32);
                    let sel_op = if shift {
                        SelectionOp::Add
                    } else if alt {
                        SelectionOp::Subtract
                    } else {
                        SelectionOp::from_index(ui.get_editor_sel_mode())
                    };
                    match tool {
                        1..=3 if st.editor_rt.selection_dragging => {
                            let was_cut = st.editor_rt.selection_cut_started;
                            st.editor_rt.selection_dragging = false;
                            st.editor_rt.selection_cut_started = false;
                            if !was_cut && let Some(ls) = &mut st.layer_stack {
                                if tool == 3 {
                                    let n = ls.select_magic_wand_full(
                                        ux,
                                        uy,
                                        tol,
                                        magic_contig,
                                        magic_aa,
                                        magic_sample_all,
                                        sel_op,
                                    );
                                    set_status(&w, format!("Magic Wand selected {n} px"));
                                } else {
                                    ls.selection = None;
                                    set_status(&w, "Selection cleared");
                                }
                            } else if was_cut {
                                set_status(&w, "Moved cut selection to new layer");
                            }
                        }
                        1 => {
                            st.editor_rt.drag_rect = None;
                            if let Some(ls) = &mut st.layer_stack {
                                let n = ls.select_marquee_op(sxu, syu, ux, uy, sub, sel_op);
                                set_status(&w, format!("Selection active: {n} px (Shift + / Ctrl −)"));
                            }
                        }
                        2 => {
                            st.editor_rt.drag_line = None;
                            if sub == 1 {
                                // Polygonal Lasso: close when clicking near start point
                                let close = st.editor_rt.lasso_pts.len() >= 3 && {
                                    let (fx, fy) = st.editor_rt.lasso_pts[0];
                                    (px - fx).hypot(py - fy) < 12.0
                                };
                                if close {
                                    let pts = std::mem::take(&mut st.editor_rt.lasso_pts);
                                    if let Some(ls) = &mut st.layer_stack {
                                        let n = ls.select_polygon_op(&pts, sel_op);
                                        set_status(&w, format!("Polygonal Lasso selected {n} px"));
                                    }
                                } else {
                                    set_status(
                                        &w,
                                        format!(
                                            "Polygonal Lasso: {} pts (click start to close)",
                                            st.editor_rt.lasso_pts.len()
                                        ),
                                    );
                                }
                            } else {
                                let pts = std::mem::take(&mut st.editor_rt.lasso_pts);
                                if let Some(ls) = &mut st.layer_stack {
                                    let n = ls.select_polygon_op(&pts, sel_op);
                                    set_status(
                                        &w,
                                        format!("Lasso selected {n} px (Shift + / Ctrl −)"),
                                    );
                                }
                            }
                        }
                        5 if sub == 1 => {
                            st.editor_rt.drag_line = None;
                        }
                        11 if sub == 0 => {
                            st.editor_rt.drag_line = None;
                            let gmode = ui.get_editor_grad_mode();
                            if let Some(ls) = &mut st.layer_stack {
                                let (fg, bg) = (ls.fg_color, ls.bg_color);
                                ls.push_undo("Gradient Fill");
                                ls.fill_gradient_ex(sx, sy, px, py, fg, bg, gmode);
                            }
                        }
                        14 if sub == 1 => {
                            // Freeform Pen: dragging appends anchors smoothly along pointer
                            st.editor_rt.pen_pts.push((px, py));
                        }
                        15 => {
                            if st.editor_rt.text_drag_mode == TextDragMode::CreateBox {
                                st.editor_rt.drag_rect = None;
                                let w_box = (px - sx).abs();
                                let h_box = (py - sy).abs();
                                let is_box = w_box >= 24.0 && h_box >= 18.0;
                                let mut td = TextLayerData {
                                    x: if is_box { sx.min(px) } else { px },
                                    y: if is_box { sy.min(py) } else { py },
                                    is_box,
                                    box_width: if is_box { w_box.max(48.0) } else { 320.0 },
                                    box_height: if is_box { h_box.max(24.0) } else { 120.0 },
                                    ..TextLayerData::default()
                                };
                                td = read_text_data_from_ui(&ui, &td);
                                td.vertical_text = matches!(sub, 1 | 3);
                                ui.set_text_vertical(td.vertical_text);
                                td.text = String::new();
                                if matches!(sub, 2 | 3) {
                                    // Type Mask preview tint (red rubylith while editing; committed as selection!)
                                    td.color = [235, 35, 50, 195];
                                }
                                if let Some(ls) = &mut st.layer_stack {
                                    ls.add_text_layer(td);
                                }
                                st.editor_rt.text_editing = true;
                                st.editor_rt.text_is_new = true;
                                st.editor_rt.text_pre_edit = None;
                                st.editor_rt.text_caret = 0;
                                st.editor_rt.text_sel_anchor = None;
                                st.editor_rt.text_caret_visible = true;
                                st.editor_rt.text_all_selected = false;
                                ui.set_text_all_selected(false);
                                ui.set_text_editing(true);
                                set_status(
                                    &w,
                                    if is_box {
                                        "Text box ready — type on canvas · Ctrl+Enter to commit · Esc to cancel"
                                    } else {
                                        "Type on canvas · Ctrl+Enter to commit · Esc to cancel"
                                    },
                                );
                            }
                            st.editor_rt.text_drag_mode = TextDragMode::None;
                            st.editor_rt.text_drag_orig = None;
                        }
                        17 => {
                            st.editor_rt.drag_rect = None;
                            if let Some(ls) = &mut st.layer_stack {
                                let fg = ls.fg_color;
                                let kind = match sub {
                                    1 => ShapeKind::RoundedRect { radius: 22.0 },
                                    2 => ShapeKind::Ellipse,
                                    3 => ShapeKind::Triangle,
                                    4 => ShapeKind::Star { points: 5 },
                                    5 => ShapeKind::Line,
                                    _ => ShapeKind::Rect,
                                };
                                ls.add_layer("Shape Layer");
                                ls.draw_shape_bbox(kind, sxu, syu, ux, uy, fg);
                                set_status(&w, "Vector shape layer created");
                            }
                        }
                        20 => {
                            st.editor_rt.drag_rect = None;
                            if let Some(ls) = &mut st.layer_stack {
                                let fg = ls.fg_color;
                                ls.add_layer("Frame Layer");
                                ls.draw_shape_bbox(ShapeKind::Rect, sxu, syu, ux, uy, fg);
                                set_status(&w, "Frame layer created");
                            }
                        }
                        _ => {}
                    }
                    push_layer_composite(&w, &st, qm);
                }
                _ => {}
            }
        });
    }

    // ── Sub-tool & Layers/History Callbacks ──
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_free_transform_action(move |act| {
            let Some(ui) = w.upgrade() else { return };
            let Ok(mut st) = s.lock() else { return };
            if !ensure_layer_stack(&mut st) {
                return;
            }
            let qm = ui.get_editor_quick_mask();
            match act {
                0 => {
                    // Enter Free Transform (Ctrl+T)
                    if ui.get_free_transform_active() {
                        return;
                    }
                    let orig = st.layer_stack.as_ref().and_then(|ls| {
                        ls.layers.get(ls.active_index).map(|l| l.rgba.clone())
                    });
                    if let Some(rgba) = orig {
                        st.editor_rt.ft_orig_rgba = Some(rgba);
                        ui.set_ft_scale_x(100.0);
                        ui.set_ft_scale_y(100.0);
                        ui.set_ft_rot_deg(0.0);
                        ui.set_free_transform_active(true);
                        set_status(&w, "Free Transform active · Adjust W/H/Angle or corner handle · Enter commit, Esc cancel");
                    }
                }
                1 => {
                    // Commit Free Transform
                    if let Some(orig) = st.editor_rt.ft_orig_rgba.take()
                        && let Some(ls) = &mut st.layer_stack
                    {
                        let final_rgba = ls.layers.get(ls.active_index).map(|l| l.rgba.clone());
                        if let Some(l) = ls.layers.get_mut(ls.active_index) {
                            l.rgba = orig;
                        }
                        ls.push_undo("Free Transform");
                        if let (Some(l), Some(fin)) = (ls.layers.get_mut(ls.active_index), final_rgba) {
                            l.rgba = fin;
                        }
                    }
                    ui.set_free_transform_active(false);
                    push_layer_composite(&w, &st, qm);
                    set_status(&w, "Committed Free Transform");
                }
                2 => {
                    // Cancel Free Transform
                    if let Some(orig) = st.editor_rt.ft_orig_rgba.take()
                        && let Some(ls) = &mut st.layer_stack
                        && let Some(l) = ls.layers.get_mut(ls.active_index)
                    {
                        l.rgba = orig;
                    }
                    ui.set_free_transform_active(false);
                    push_layer_composite(&w, &st, qm);
                    set_status(&w, "Cancelled Free Transform");
                }
                3..=6 => {
                    // Live preview (3=Flip H, 4=Flip V, 5=Rot +90, 6=Apply W/H/Angle)
                    if act == 5 {
                        let r = (ui.get_ft_rot_deg() + 90.0).rem_euclid(360.0);
                        ui.set_ft_rot_deg(if r > 180.0 { r - 360.0 } else { r });
                    }
                    let sx = if act == 3 { -ui.get_ft_scale_x() } else { ui.get_ft_scale_x() };
                    let sy = if act == 4 { -ui.get_ft_scale_y() } else { ui.get_ft_scale_y() };
                    let rot = ui.get_ft_rot_deg();
                    let st_mut = &mut *st;
                    if let (Some(orig), Some(ls)) = (
                        st_mut.editor_rt.ft_orig_rgba.as_deref(),
                        &mut st_mut.layer_stack,
                    ) {
                        let (lw, lh) = (ls.width, ls.height);
                        let transformed = LayerStack::transform_layer_rgba(
                            lw,
                            lh,
                            orig,
                            sx.abs(),
                            sy.abs(),
                            rot,
                            sx < 0.0,
                            sy < 0.0,
                        );
                        if let Some(l) = ls.layers.get_mut(ls.active_index) {
                            l.rgba = transformed;
                        }
                    }
                    push_canvas_preview_only(&w, &st, qm);
                }
                _ => {}
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_pen_action(move |act| {
            let Ok(mut st) = s.lock() else { return };
            if !ensure_layer_stack(&mut st) {
                return;
            }
            let raw_pts = st.editor_rt.pen_pts.clone();
            let sub = w.upgrade().map_or(0, |u| u.get_editor_sub_tool());
            let pts = if sub == 2 && raw_pts.len() >= 3 {
                // Curvature Pen: Catmull-Rom smooth subdivision
                let mut smooth = Vec::with_capacity(raw_pts.len() * 6);
                let n = raw_pts.len();
                for i in 0..n - 1 {
                    let p0 = raw_pts[i.saturating_sub(1)];
                    let p1 = raw_pts[i];
                    let p2 = raw_pts[i + 1];
                    let p3 = raw_pts[(i + 2).min(n - 1)];
                    for step in 0..6 {
                        let t = step as f32 / 6.0;
                        let t2 = t * t;
                        let t3 = t2 * t;
                        let x = 0.5
                            * ((2.0 * p1.0)
                                + (-p0.0 + p2.0) * t
                                + (2.0 * p0.0 - 5.0 * p1.0 + 4.0 * p2.0 - p3.0) * t2
                                + (-p0.0 + 3.0 * p1.0 - 3.0 * p2.0 + p3.0) * t3);
                        let y = 0.5
                            * ((2.0 * p1.1)
                                + (-p0.1 + p2.1) * t
                                + (2.0 * p0.1 - 5.0 * p1.1 + 4.0 * p2.1 - p3.1) * t2
                                + (-p0.1 + 3.0 * p1.1 - 3.0 * p2.1 + p3.1) * t3);
                        smooth.push((x, y));
                    }
                }
                if let Some(&last) = raw_pts.last() {
                    smooth.push(last);
                }
                smooth
            } else {
                raw_pts
            };
            if act == 2 {
                st.editor_rt.pen_pts.clear();
                set_status(&w, "Pen path cleared");
            } else if let Some(ls) = &mut st.layer_stack {
                let fg = ls.fg_color;
                if act == 0 && pts.len() >= 2 {
                    ls.add_layer("Pen Stroke");
                    ls.stroke_pen_path(&pts, fg, 4);
                    st.editor_rt.pen_pts.clear();
                    set_status(&w, "Stroked vector Pen path");
                } else if act == 1 && pts.len() >= 3 {
                    ls.add_layer("Pen Fill");
                    ls.fill_pen_path(&pts, fg);
                    st.editor_rt.pen_pts.clear();
                    set_status(&w, "Filled vector Pen path");
                }
            }
            push_layer_composite(
                &w,
                &st,
                w.upgrade().is_some_and(|u| u.get_editor_quick_mask()),
            );
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_crop_action(move |act| {
            let Ok(mut st) = s.lock() else { return };
            if act == 0
                && let Some((x0, y0, x1, y1)) = st.editor_rt.crop_frame.take()
            {
                let cropped_dims = st.layer_stack.as_mut().and_then(|ls| {
                    ls.crop_all_layers(x0, y0, x1, y1)
                        .then_some((ls.width, ls.height))
                });
                if let Some((cw, ch)) = cropped_dims {
                    st.editor_rt.count_marks.clear();
                    st.editor_rt.pen_pts.clear();
                    st.editor_rt.clone_source = None;
                    st.editor_rt.last_stroke_px = None;
                    if let Some(ui) = w.upgrade() {
                        ui.set_image_dimensions(SharedString::from(format!("{cw} × {ch} px")));
                    }
                    set_status(&w, format!("Cropped canvas to {cw}×{ch}"));
                }
            } else {
                st.editor_rt.crop_frame = None;
                set_status(&w, "Crop cancelled");
            }
            push_layer_composite(
                &w,
                &st,
                w.upgrade().is_some_and(|u| u.get_editor_quick_mask()),
            );
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_select_action(move |act| {
            let Ok(mut st) = s.lock() else { return };
            if !ensure_layer_stack(&mut st) {
                return;
            }
            let qm = w.upgrade().is_some_and(|u| u.get_editor_quick_mask());
            match act {
                0 => {
                    if let Some(ls) = &mut st.layer_stack {
                        ls.selection = None;
                    }
                    set_status(&w, "Selection cleared");
                }
                1 => {
                    if let Some(ls) = &mut st.layer_stack {
                        ls.invert_selection();
                    }
                    set_status(&w, "Selection inverted");
                }
                2 => {
                    let copied = st.layer_stack.as_ref().and_then(LayerStack::copy_selection);
                    if let Some(clip) = copied {
                        let _ = copy_rgba_to_clipboard(clip.width, clip.height, &clip.rgba);
                        set_status(
                            &w,
                            format!(
                                "Copied {}×{} selection (Ctrl+V / Ctrl+Shift+V)",
                                clip.width, clip.height
                            ),
                        );
                        st.editor_rt.clipboard = Some(clip);
                    } else {
                        set_status(&w, "Nothing selected to copy");
                    }
                }
                3 => {
                    let cut = st.layer_stack.as_mut().and_then(LayerStack::cut_selection);
                    if let Some(clip) = cut {
                        let _ = copy_rgba_to_clipboard(clip.width, clip.height, &clip.rgba);
                        set_status(
                            &w,
                            format!(
                                "Cut {}×{} selection (Ctrl+Shift+V to Paste in Place)",
                                clip.width, clip.height
                            ),
                        );
                        st.editor_rt.clipboard = Some(clip);
                    } else {
                        set_status(&w, "Nothing selected to cut");
                    }
                }
                4 | 5 => {
                    let in_place = act == 5;
                    if let Some(clip) = st.editor_rt.clipboard.clone() {
                        if let Some(ls) = &mut st.layer_stack {
                            ls.paste_clipboard(&clip, in_place);
                            ls.selection = None;
                        }
                        if let Some(ui) = w.upgrade() {
                            ui.set_editor_tool(0);
                            ui.set_editor_tool_name(SharedString::from(editor_tool_label(0)));
                            ui.set_editor_sub_tool(0);
                        }
                        st.editor_rt.brush_cursor = None;
                        set_status(
                            &w,
                            if in_place {
                                format!(
                                    "Pasted {}×{} in place — Move tool active",
                                    clip.width, clip.height
                                )
                            } else {
                                format!(
                                    "Pasted {}×{} on new layer — drag to move",
                                    clip.width, clip.height
                                )
                            },
                        );
                    } else {
                        set_status(
                            &w,
                            "Selection clipboard empty — Copy (Ctrl+C) or Cut (Ctrl+X) first",
                        );
                    }
                }
                6 => {
                    let cleared = st.layer_stack.as_mut().map_or(0, |ls| {
                        if ls.selection.is_some() {
                            ls.push_undo("Delete Selection");
                            ls.delete_selection()
                        } else {
                            0
                        }
                    });
                    if cleared > 0 {
                        set_status(&w, format!("Deleted {cleared} selected pixel(s)"));
                    } else {
                        set_status(&w, "Make a selection first to delete pixels");
                    }
                }
                7 => {
                    if let Some(ls) = &mut st.layer_stack {
                        ls.select_all();
                        set_status(&w, format!("Selected all ({}×{})", ls.width, ls.height));
                    }
                }
                8 => {
                    // Ctrl+Shift+J: Layer via Cut
                    if let Some(ls) = &mut st.layer_stack {
                        if ls.cut_selection_to_new_layer() {
                            set_status(&w, "Layer via Cut");
                        } else {
                            set_status(&w, "Make a selection first for Layer via Cut");
                        }
                    }
                }
                9 => {
                    // Ctrl+J: Layer via Copy (or Duplicate Layer if no selection)
                    if let Some(ls) = &mut st.layer_stack {
                        if let Some(clip) = ls.copy_selection() {
                            ls.paste_clipboard(&clip, true);
                            ls.selection = None;
                            set_status(&w, "Layer via Copy");
                        } else if ls.duplicate_active_layer().is_some() {
                            set_status(&w, "Duplicated active layer");
                        }
                    }
                }
                10 => {
                    // Ctrl+I: Invert active layer colors
                    if let Some(ls) = &mut st.layer_stack
                        && ls.invert_active_layer()
                    {
                        set_status(&w, "Inverted layer colors");
                    }
                }
                11 => {
                    // Ctrl+Shift+U: Desaturate active layer
                    if let Some(ls) = &mut st.layer_stack
                        && ls.desaturate_active_layer()
                    {
                        set_status(&w, "Desaturated active layer");
                    }
                }
                _ => {}
            }
            push_layer_composite(&w, &st, qm);
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_clone_pick_mode(move || {
            if let Ok(mut st) = s.lock() {
                st.editor_rt.clone_pick_next = true;
                set_status(&w, "Click anywhere on the photo to set Clone Stamp source");
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_toggle_quick_mask(move || {
            if let Ok(st) = s.lock() {
                push_layer_composite(
                    &w,
                    &st,
                    w.upgrade().is_some_and(|u| u.get_editor_quick_mask()),
                );
            }
        });
    }

    // ── Photoshop/Illustrator Live Type Tool Callbacks & 500ms Caret Blinker ──
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        let timer = Timer::default();
        timer.start(
            TimerMode::Repeated,
            std::time::Duration::from_millis(500),
            move || {
                let Some(ui) = w.upgrade() else { return };
                if !ui.get_text_editing() {
                    return;
                }
                if let Ok(mut st) = s.lock()
                    && st.editor_rt.text_editing
                {
                    st.editor_rt.text_caret_visible = !st.editor_rt.text_caret_visible;
                    ui.set_text_caret_on(st.editor_rt.text_caret_visible);
                }
            },
        );
        // Keep timer alive for the lifetime of the application
        std::mem::forget(timer);
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_key_input(move |ch, ctrl, _shift, alt| {
            if ctrl || alt || ch.is_empty() {
                return;
            }
            let s_str = ch.as_str();
            if s_str.chars().all(char::is_control) {
                return;
            }
            let Some(ui) = w.upgrade() else { return };
            let Ok(mut st) = s.lock() else { return };
            if !st.editor_rt.text_editing {
                return;
            }
            let sel_range = active_text_sel(&st.editor_rt, usize::MAX);
            let caret = st.editor_rt.text_caret;
            let mut new_caret = caret;
            if let Some(ls) = &mut st.layer_stack
                && let Some(mut td) = ls
                    .layers
                    .get(ls.active_index)
                    .and_then(|l| l.text_data.clone())
            {
                if let Some((sa, sb)) =
                    sel_range.map(|(a, b)| (a.min(td.text.len()), b.min(td.text.len())))
                    && sa < sb
                {
                    let mut s0 = sa;
                    let mut s1 = sb;
                    while s0 > 0 && !td.text.is_char_boundary(s0) {
                        s0 -= 1;
                    }
                    while s1 > 0 && !td.text.is_char_boundary(s1) {
                        s1 -= 1;
                    }
                    if s0 < s1 {
                        td.text.drain(s0..s1);
                        td.adjust_spans_on_delete(s0, s1);
                        new_caret = s0;
                    }
                }
                let mut idx = new_caret.min(td.text.len());
                while idx > 0 && !td.text.is_char_boundary(idx) {
                    idx -= 1;
                }
                td.text.insert_str(idx, s_str);
                td.adjust_spans_on_insert(idx, s_str.len());
                new_caret = idx + s_str.len();
                let preview: String = td
                    .text
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(18)
                    .collect();
                if let Some(layer) = ls.layers.get_mut(ls.active_index) {
                    layer.name = if preview.is_empty() {
                        "Text Layer".to_owned()
                    } else {
                        format!("Text: {preview}")
                    };
                }
                ls.update_active_text_layer(td);
            }
            st.editor_rt.text_caret = new_caret;
            st.editor_rt.text_sel_anchor = None;
            st.editor_rt.text_caret_visible = true;
            st.editor_rt.text_all_selected = false;
            ui.set_text_all_selected(false);
            push_layer_composite(&w, &st, ui.get_editor_quick_mask());
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_special_key(move |key, _ctrl, shift| {
            let Some(ui) = w.upgrade() else { return };
            let Ok(mut st) = s.lock() else { return };
            if !st.editor_rt.text_editing {
                return;
            }
            match key.as_str() {
                "commit" => {
                    let is_mask_mode = matches!(ui.get_editor_sub_tool(), 2 | 3);
                    let is_empty = st
                        .layer_stack
                        .as_ref()
                        .and_then(|ls| ls.layers.get(ls.active_index))
                        .and_then(|l| l.text_data.as_ref())
                        .is_some_and(|td| td.text.trim().is_empty());
                    let mut mask_px = 0_usize;
                    if is_mask_mode
                        && !is_empty
                        && let Some(ls) = &mut st.layer_stack
                    {
                        let alpha: Vec<u8> = ls
                            .layers
                            .get(ls.active_index)
                            .map(|l| l.rgba.chunks_exact(4).map(|p| p[3]).collect())
                            .unwrap_or_default();
                        mask_px = ls.set_selection_from_alpha(&alpha);
                        ls.delete_active_layer();
                    } else if is_empty && let Some(ls) = &mut st.layer_stack {
                        ls.delete_active_layer();
                    }
                    st.editor_rt.text_editing = false;
                    st.editor_rt.text_pre_edit = None;
                    st.editor_rt.text_is_new = false;
                    st.editor_rt.text_all_selected = false;
                    ui.set_text_all_selected(false);
                    ui.set_text_editing(false);
                    set_status(
                        &w,
                        if is_empty {
                            "Discarded empty text layer".to_owned()
                        } else if is_mask_mode {
                            format!("Created Type Mask selection ({mask_px} px)")
                        } else {
                            "Committed text layer".to_owned()
                        },
                    );
                }
                "cancel" => {
                    let is_new = st.editor_rt.text_is_new;
                    let pre = st.editor_rt.text_pre_edit.take();
                    if let Some(ls) = &mut st.layer_stack {
                        if is_new {
                            ls.delete_active_layer();
                        } else if let Some(prev) = pre {
                            ls.update_active_text_layer(prev);
                        }
                    }
                    st.editor_rt.text_editing = false;
                    st.editor_rt.text_is_new = false;
                    st.editor_rt.text_all_selected = false;
                    ui.set_text_all_selected(false);
                    ui.set_text_editing(false);
                    set_status(&w, "Cancelled text edit");
                }
                "select-all" => {
                    if let Some(td) = st
                        .layer_stack
                        .as_ref()
                        .and_then(|ls| ls.layers.get(ls.active_index))
                        .and_then(|l| l.text_data.as_ref())
                    {
                        st.editor_rt.text_caret = td.text.len();
                    }
                    st.editor_rt.text_all_selected = true;
                    st.editor_rt.text_sel_anchor = Some(0);
                    st.editor_rt.text_caret_visible = true;
                    ui.set_text_all_selected(true);
                }
                "enter" | "newline" => {
                    let all_sel = st.editor_rt.text_all_selected;
                    let mut new_caret = st.editor_rt.text_caret;
                    if let Some(ls) = &mut st.layer_stack
                        && let Some(mut td) = ls
                            .layers
                            .get(ls.active_index)
                            .and_then(|l| l.text_data.clone())
                    {
                        if all_sel {
                            td.text.clear();
                            new_caret = 0;
                        }
                        let mut idx = new_caret.min(td.text.len());
                        while idx > 0 && !td.text.is_char_boundary(idx) {
                            idx -= 1;
                        }
                        td.text.insert(idx, '\n');
                        new_caret = idx + 1;
                        ls.update_active_text_layer(td);
                    }
                    st.editor_rt.text_all_selected = false;
                    ui.set_text_all_selected(false);
                    st.editor_rt.text_caret = new_caret;
                    st.editor_rt.text_caret_visible = true;
                }
                "backspace" => {
                    let sel_range = active_text_sel(&st.editor_rt, usize::MAX);
                    let caret = st.editor_rt.text_caret;
                    let mut new_caret = caret;
                    if (sel_range.is_some() || caret > 0)
                        && let Some(ls) = &mut st.layer_stack
                        && let Some(mut td) = ls
                            .layers
                            .get(ls.active_index)
                            .and_then(|l| l.text_data.clone())
                    {
                        if let Some((sa, sb)) =
                            sel_range.map(|(a, b)| (a.min(td.text.len()), b.min(td.text.len())))
                            && sa < sb
                        {
                            td.text.drain(sa..sb);
                            td.adjust_spans_on_delete(sa, sb);
                            new_caret = sa;
                            ls.update_active_text_layer(td);
                        } else {
                            let prev = caret_prev(&td, caret);
                            if prev < caret && caret <= td.text.len() {
                                td.text.drain(prev..caret);
                                td.adjust_spans_on_delete(prev, caret);
                                new_caret = prev;
                                ls.update_active_text_layer(td);
                            }
                        }
                    }
                    st.editor_rt.text_all_selected = false;
                    st.editor_rt.text_sel_anchor = None;
                    ui.set_text_all_selected(false);
                    st.editor_rt.text_caret = new_caret;
                    st.editor_rt.text_caret_visible = true;
                }
                "delete" => {
                    let sel_range = active_text_sel(&st.editor_rt, usize::MAX);
                    let caret = st.editor_rt.text_caret;
                    let mut new_caret = caret;
                    if let Some(ls) = &mut st.layer_stack
                        && let Some(mut td) = ls
                            .layers
                            .get(ls.active_index)
                            .and_then(|l| l.text_data.clone())
                    {
                        if let Some((sa, sb)) =
                            sel_range.map(|(a, b)| (a.min(td.text.len()), b.min(td.text.len())))
                            && sa < sb
                        {
                            td.text.drain(sa..sb);
                            td.adjust_spans_on_delete(sa, sb);
                            new_caret = sa;
                            ls.update_active_text_layer(td);
                        } else {
                            let next = caret_next(&td, caret);
                            if caret < next && next <= td.text.len() {
                                td.text.drain(caret..next);
                                td.adjust_spans_on_delete(caret, next);
                                ls.update_active_text_layer(td);
                            }
                        }
                    }
                    st.editor_rt.text_caret = new_caret;
                    st.editor_rt.text_sel_anchor = None;
                    st.editor_rt.text_all_selected = false;
                    ui.set_text_all_selected(false);
                    st.editor_rt.text_caret_visible = true;
                }
                "left" => {
                    if shift && st.editor_rt.text_sel_anchor.is_none() {
                        st.editor_rt.text_sel_anchor = Some(st.editor_rt.text_caret);
                    }
                    if let Some(td) = st
                        .layer_stack
                        .as_ref()
                        .and_then(|ls| ls.layers.get(ls.active_index))
                        .and_then(|l| l.text_data.as_ref())
                    {
                        st.editor_rt.text_caret = caret_prev(td, st.editor_rt.text_caret);
                    }
                    if !shift {
                        st.editor_rt.text_sel_anchor = None;
                    }
                    st.editor_rt.text_all_selected = false;
                    ui.set_text_all_selected(false);
                    st.editor_rt.text_caret_visible = true;
                }
                "right" => {
                    if shift && st.editor_rt.text_sel_anchor.is_none() {
                        st.editor_rt.text_sel_anchor = Some(st.editor_rt.text_caret);
                    }
                    if let Some(td) = st
                        .layer_stack
                        .as_ref()
                        .and_then(|ls| ls.layers.get(ls.active_index))
                        .and_then(|l| l.text_data.as_ref())
                    {
                        st.editor_rt.text_caret = caret_next(td, st.editor_rt.text_caret);
                    }
                    if !shift {
                        st.editor_rt.text_sel_anchor = None;
                    }
                    st.editor_rt.text_all_selected = false;
                    ui.set_text_all_selected(false);
                    st.editor_rt.text_caret_visible = true;
                }
                "home" => {
                    if shift && st.editor_rt.text_sel_anchor.is_none() {
                        st.editor_rt.text_sel_anchor = Some(st.editor_rt.text_caret);
                    }
                    if let Some(td) = st
                        .layer_stack
                        .as_ref()
                        .and_then(|ls| ls.layers.get(ls.active_index))
                        .and_then(|l| l.text_data.as_ref())
                    {
                        let c = st.editor_rt.text_caret.min(td.text.len());
                        st.editor_rt.text_caret = td.text[..c].rfind('\n').map_or(0, |p| p + 1);
                    }
                    if !shift {
                        st.editor_rt.text_sel_anchor = None;
                    }
                    st.editor_rt.text_all_selected = false;
                    ui.set_text_all_selected(false);
                    st.editor_rt.text_caret_visible = true;
                }
                "end" => {
                    if shift && st.editor_rt.text_sel_anchor.is_none() {
                        st.editor_rt.text_sel_anchor = Some(st.editor_rt.text_caret);
                    }
                    if let Some(td) = st
                        .layer_stack
                        .as_ref()
                        .and_then(|ls| ls.layers.get(ls.active_index))
                        .and_then(|l| l.text_data.as_ref())
                    {
                        let c = st.editor_rt.text_caret.min(td.text.len());
                        st.editor_rt.text_caret =
                            td.text[c..].find('\n').map_or(td.text.len(), |p| c + p);
                    }
                    if !shift {
                        st.editor_rt.text_sel_anchor = None;
                    }
                    st.editor_rt.text_all_selected = false;
                    ui.set_text_all_selected(false);
                    st.editor_rt.text_caret_visible = true;
                }
                _ => {}
            }
            push_layer_composite(&w, &st, ui.get_editor_quick_mask());
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_param_changed(move || {
            let Some(ui) = w.upgrade() else { return };
            let Ok(mut st) = s.lock() else { return };
            let sel = active_text_sel(&st.editor_rt, usize::MAX);
            if let Some(ls) = &mut st.layer_stack
                && let Some(mut cur) = ls
                    .layers
                    .get(ls.active_index)
                    .and_then(|l| l.text_data.clone())
            {
                let sub_range = sel
                    .map(|(a, b)| (a.min(cur.text.len()), b.min(cur.text.len())))
                    .filter(|&(a, b)| a < b && !(a == 0 && b == cur.text.len()));
                let updated = if let Some((sa, sb)) = sub_range {
                    // Apply part-by-part overrides strictly to selected sub-range!
                    let sz = ui.get_text_size_px().clamp(6.0, 500.0);
                    let bold = ui.get_text_bold();
                    let italic = ui.get_text_italic();
                    let underline = ui.get_text_underline();
                    let c = ui.get_text_color();
                    cur.apply_span_style(sa, sb, |sp| {
                        sp.size_px = Some(sz);
                        sp.bold = Some(bold);
                        sp.italic = Some(italic);
                        sp.underline = Some(underline);
                        sp.color = Some([c.red(), c.green(), c.blue(), 255]);
                    });
                    cur.vertical_text = ui.get_text_vertical();
                    cur.align = TextAlign::from_index(ui.get_text_align());
                    cur
                } else {
                    read_text_data_from_ui(&ui, &cur)
                };
                ls.update_active_text_layer(updated);
                push_layer_composite(&w, &st, ui.get_editor_quick_mask());
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_open_font_picker(move || {
            let Some(ui) = w.upgrade() else { return };
            let Ok(mut st) = s.lock() else { return };
            if st.editor_rt.cached_font_families.is_empty() {
                st.editor_rt.cached_font_families = list_system_font_families();
            }
            let list: Vec<SharedString> = st
                .editor_rt
                .cached_font_families
                .iter()
                .map(SharedString::from)
                .collect();
            ui.set_font_search_query(SharedString::default());
            ui.set_font_picker_list(ModelRc::from(Rc::new(VecModel::from(list))));
            ui.set_show_font_picker(true);
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_search_fonts(move |q| {
            let Some(ui) = w.upgrade() else { return };
            let Ok(mut st) = s.lock() else { return };
            if st.editor_rt.cached_font_families.is_empty() {
                st.editor_rt.cached_font_families = list_system_font_families();
            }
            let needle = q.as_str().trim().to_ascii_lowercase();
            let list: Vec<SharedString> = st
                .editor_rt
                .cached_font_families
                .iter()
                .filter(|f| needle.is_empty() || f.to_ascii_lowercase().contains(&needle))
                .map(SharedString::from)
                .collect();
            ui.set_font_picker_list(ModelRc::from(Rc::new(VecModel::from(list))));
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_select_font(move |fam| {
            let Some(ui) = w.upgrade() else { return };
            let fam_str = fam.as_str().to_owned();
            ui.set_text_font_family(fam);
            ui.set_show_font_picker(false);

            // Update Recent fonts (MRU up to 4)
            let mut recents: Vec<SharedString> = vec![SharedString::from(&fam_str)];
            for r in ui.get_recent_fonts().iter() {
                if r.as_str() != fam_str && recents.len() < 4 {
                    recents.push(r);
                }
            }
            ui.set_recent_fonts(ModelRc::from(Rc::new(VecModel::from(recents))));

            // Populate real styles for this font family
            let styles = list_font_styles(&fam_str);
            let cur_style = ui.get_text_font_style().to_string();
            if !styles.contains(&cur_style)
                && let Some(first) = styles.first()
            {
                ui.set_text_font_style(SharedString::from(first));
            }
            let style_models: Vec<SharedString> =
                styles.into_iter().map(SharedString::from).collect();
            ui.set_text_font_styles(ModelRc::from(Rc::new(VecModel::from(style_models))));

            let Ok(mut st) = s.lock() else { return };
            let sel = active_text_sel(&st.editor_rt, usize::MAX);
            if let Some(ls) = &mut st.layer_stack
                && let Some(mut cur) = ls
                    .layers
                    .get(ls.active_index)
                    .and_then(|l| l.text_data.clone())
            {
                let sub_range = sel
                    .map(|(a, b)| (a.min(cur.text.len()), b.min(cur.text.len())))
                    .filter(|&(a, b)| a < b && !(a == 0 && b == cur.text.len()));
                let updated = if let Some((sa, sb)) = sub_range {
                    let f_clone = fam_str.clone();
                    cur.apply_span_style(sa, sb, |sp| {
                        sp.font_family = Some(f_clone);
                    });
                    cur
                } else {
                    read_text_data_from_ui(&ui, &cur)
                };
                ls.update_active_text_layer(updated);
                push_layer_composite(&w, &st, ui.get_editor_quick_mask());
            }
        });
    }
    {
        let w = weak.clone();
        ui.on_text_open_style_picker(move || {
            let Some(ui) = w.upgrade() else { return };
            let fam = ui.get_text_font_family().to_string();
            let styles: Vec<SharedString> = list_font_styles(&fam)
                .into_iter()
                .map(SharedString::from)
                .collect();
            ui.set_text_font_styles(ModelRc::from(Rc::new(VecModel::from(styles))));
            ui.set_show_style_picker(!ui.get_show_style_picker());
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_select_style(move |sty| {
            let Some(ui) = w.upgrade() else { return };
            let low = sty.as_str().to_ascii_lowercase();
            ui.set_text_font_style(sty);
            ui.set_text_bold(low.contains("bold") && !low.contains("semi"));
            ui.set_text_italic(low.contains("italic") || low.contains("oblique"));
            ui.set_show_style_picker(false);
            let Ok(mut st) = s.lock() else { return };
            let sel = active_text_sel(&st.editor_rt, usize::MAX);
            if let Some(ls) = &mut st.layer_stack
                && let Some(mut cur_td) = ls
                    .layers
                    .get(ls.active_index)
                    .and_then(|l| l.text_data.clone())
            {
                let sub_range = sel
                    .map(|(a, b)| (a.min(cur_td.text.len()), b.min(cur_td.text.len())))
                    .filter(|&(a, b)| a < b && !(a == 0 && b == cur_td.text.len()));
                let updated = if let Some((sa, sb)) = sub_range {
                    let sty_name = ui.get_text_font_style().to_string();
                    let bold = ui.get_text_bold();
                    let italic = ui.get_text_italic();
                    cur_td.apply_span_style(sa, sb, |sp| {
                        sp.font_style_name = Some(sty_name);
                        sp.bold = Some(bold);
                        sp.italic = Some(italic);
                    });
                    cur_td
                } else {
                    read_text_data_from_ui(&ui, &cur_td)
                };
                ls.update_active_text_layer(updated);
                push_layer_composite(&w, &st, ui.get_editor_quick_mask());
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_select_render_mode(move |is_vec, scale| {
            let Some(ui) = w.upgrade() else { return };
            let clamped = scale.clamp(0.25, 4.0);
            ui.set_text_is_vector(is_vec);
            ui.set_text_raster_scale(clamped);
            let rlabel = if is_vec {
                "Vector".to_owned()
            } else {
                format!("Raster {}%", (clamped * 100.0).round() as i32)
            };
            ui.set_text_render_label(SharedString::from(rlabel));
            let Ok(mut st) = s.lock() else { return };
            if let Some(ls) = &mut st.layer_stack
                && let Some(cur_td) = ls
                    .layers
                    .get(ls.active_index)
                    .and_then(|l| l.text_data.clone())
            {
                let updated = read_text_data_from_ui(&ui, &cur_td);
                ls.update_active_text_layer(updated);
                push_layer_composite(&w, &st, ui.get_editor_quick_mask());
            }
        });
    }
    {
        let w = weak.clone();
        ui.on_text_open_aa_picker(move || {
            if let Some(ui) = w.upgrade() {
                ui.set_show_aa_picker(!ui.get_show_aa_picker());
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_select_aa(move |idx| {
            let Some(ui) = w.upgrade() else { return };
            let mode = TextAntiAliasMode::from_index(idx);
            ui.set_text_aa_mode(idx);
            ui.set_text_aa_label(SharedString::from(mode.label()));
            ui.set_text_anti_alias(mode != TextAntiAliasMode::None);
            let Ok(mut st) = s.lock() else { return };
            if let Some(ls) = &mut st.layer_stack
                && let Some(cur_td) = ls
                    .layers
                    .get(ls.active_index)
                    .and_then(|l| l.text_data.clone())
            {
                let updated = read_text_data_from_ui(&ui, &cur_td);
                ls.update_active_text_layer(updated);
                push_layer_composite(&w, &st, ui.get_editor_quick_mask());
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_select_render_mode(move |is_vec, scale| {
            let Some(ui) = w.upgrade() else { return };
            let clamped = scale.clamp(0.25, 4.0);
            ui.set_text_is_vector(is_vec);
            ui.set_text_raster_scale(clamped);
            let rlabel = if is_vec {
                "Vector".to_owned()
            } else {
                format!("Raster {}%", (clamped * 100.0).round() as i32)
            };
            ui.set_text_render_label(SharedString::from(rlabel));
            let Ok(mut st) = s.lock() else { return };
            if let Some(ls) = &mut st.layer_stack
                && let Some(cur_td) = ls
                    .layers
                    .get(ls.active_index)
                    .and_then(|l| l.text_data.clone())
            {
                let updated = read_text_data_from_ui(&ui, &cur_td);
                ls.update_active_text_layer(updated);
                push_layer_composite(&w, &st, ui.get_editor_quick_mask());
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_select_warp(move |idx| {
            let Some(ui) = w.upgrade() else { return };
            let style = TextWarpStyle::from_index(idx);
            ui.set_text_warp(idx);
            ui.set_text_warp_label(SharedString::from(style.label()));
            let Ok(mut st) = s.lock() else { return };
            if let Some(ls) = &mut st.layer_stack
                && let Some(cur_td) = ls
                    .layers
                    .get(ls.active_index)
                    .and_then(|l| l.text_data.clone())
            {
                let updated = read_text_data_from_ui(&ui, &cur_td);
                ls.update_active_text_layer(updated);
                push_layer_composite(&w, &st, ui.get_editor_quick_mask());
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_select_render_mode(move |is_vec, scale| {
            let Some(ui) = w.upgrade() else { return };
            let clamped = scale.clamp(0.25, 4.0);
            ui.set_text_is_vector(is_vec);
            ui.set_text_raster_scale(clamped);
            let rlabel = if is_vec {
                "Vector".to_owned()
            } else {
                format!("Raster {}%", (clamped * 100.0).round() as i32)
            };
            ui.set_text_render_label(SharedString::from(rlabel));
            let Ok(mut st) = s.lock() else { return };
            if let Some(ls) = &mut st.layer_stack
                && let Some(cur_td) = ls
                    .layers
                    .get(ls.active_index)
                    .and_then(|l| l.text_data.clone())
            {
                let updated = read_text_data_from_ui(&ui, &cur_td);
                ls.update_active_text_layer(updated);
                push_layer_composite(&w, &st, ui.get_editor_quick_mask());
            }
        });
    }
    {
        let w = weak.clone();
        ui.on_tool_reset_current(move || {
            let Some(ui) = w.upgrade() else { return };
            if ui.get_editor_tool() == 15 {
                sync_text_ui_from_data(&ui, &TextLayerData::default());
            } else {
                ui.set_brush_size(28.0);
                ui.set_brush_hardness(0.35);
                ui.set_brush_opacity(100.0);
                ui.set_brush_flow(100.0);
                ui.set_editor_wand_tolerance(28.0);
            }
            set_status(&w, "Reset active tool options");
        });
    }
    {
        let w = weak.clone();
        ui.on_tool_reset_all(move || {
            let Some(ui) = w.upgrade() else { return };
            sync_text_ui_from_data(&ui, &TextLayerData::default());
            ui.set_brush_size(28.0);
            ui.set_brush_hardness(0.35);
            ui.set_brush_opacity(100.0);
            ui.set_brush_flow(100.0);
            ui.set_editor_wand_tolerance(28.0);
            set_status(&w, "Reset all tool options to defaults");
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_text_open_color(move |is_outline| {
            let Some(ui) = w.upgrade() else { return };
            let Ok(mut st) = s.lock() else { return };
            ensure_layer_stack(&mut st);
            if st.editor_rt.cp_swatches.is_empty() {
                st.editor_rt.cp_swatches = vec![
                    [242, 107, 33],
                    [0, 0, 0],
                    [255, 255, 255],
                    [239, 68, 68],
                    [34, 197, 94],
                    [59, 130, 246],
                    [234, 179, 8],
                    [168, 85, 247],
                ];
            }
            let col = if is_outline {
                ui.get_text_outline_color()
            } else {
                ui.get_text_color()
            };
            let rgb = [col.red(), col.green(), col.blue()];
            let (h, sa, v) = crate::color_math::rgb_to_hsv(rgb);
            st.editor_rt.text_color_target = if is_outline { 2 } else { 1 };
            st.editor_rt.cp_editing_bg = false;
            st.editor_rt.cp_hue = h;
            st.editor_rt.cp_sat = sa;
            st.editor_rt.cp_bri = v;
            ui.set_cp_editing_bg(false);
            ui.set_cp_current_color(Color::from_rgb_u8(rgb[0], rgb[1], rgb[2]));
            let (hw, hh, hbuf) = crate::color_math::render_hue_bar(16, 180);
            ui.set_cp_hue_image(to_slint_img(hw, hh, &hbuf));
            sync_cp_ui(&ui, &st.editor_rt, true);
            ui.set_show_color_picker(true);
        });
    }
    // ── Photoshop-style Color Picker Callbacks (HSV ↔ RGB ↔ CMYK + Swatches) ──
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_cp_open(move |editing_bg| {
            let Ok(mut st) = s.lock() else { return };
            ensure_layer_stack(&mut st);
            if st.editor_rt.cp_swatches.is_empty() {
                st.editor_rt.cp_swatches = vec![
                    [242, 107, 33],
                    [0, 0, 0],
                    [255, 255, 255],
                    [239, 68, 68],
                    [34, 197, 94],
                    [59, 130, 246],
                    [234, 179, 8],
                    [168, 85, 247],
                ];
            }
            let c = st.layer_stack.as_ref().map_or([242, 107, 33, 255], |ls| {
                if editing_bg { ls.bg_color } else { ls.fg_color }
            });
            let (h, sa, v) = crate::color_math::rgb_to_hsv([c[0], c[1], c[2]]);
            st.editor_rt.cp_editing_bg = editing_bg;
            st.editor_rt.cp_hue = h;
            st.editor_rt.cp_sat = sa;
            st.editor_rt.cp_bri = v;
            if let Some(ui) = w.upgrade() {
                ui.set_cp_editing_bg(editing_bg);
                ui.set_cp_current_color(Color::from_rgb_u8(c[0], c[1], c[2]));
                let (hw, hh, hbuf) = crate::color_math::render_hue_bar(16, 180);
                ui.set_cp_hue_image(to_slint_img(hw, hh, &hbuf));
                sync_cp_ui(&ui, &st.editor_rt, true);
                ui.set_show_color_picker(true);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_cp_sv_picked(move |sa, br| {
            let Ok(mut st) = s.lock() else { return };
            st.editor_rt.cp_sat = sa.clamp(0.0, 1.0);
            st.editor_rt.cp_bri = br.clamp(0.0, 1.0);
            if let Some(ui) = w.upgrade() {
                sync_cp_ui(&ui, &st.editor_rt, false);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_cp_hue_picked(move |h| {
            let Ok(mut st) = s.lock() else { return };
            st.editor_rt.cp_hue = h.clamp(0.0, 359.9);
            if let Some(ui) = w.upgrade() {
                sync_cp_ui(&ui, &st.editor_rt, true);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_cp_hex_submitted(move |raw| {
            if let Some(rgb_u32) = crate::theme_engine::parse_hex_rgb(raw.as_str()) {
                let rgb = [
                    ((rgb_u32 >> 16) & 0xFF) as u8,
                    ((rgb_u32 >> 8) & 0xFF) as u8,
                    (rgb_u32 & 0xFF) as u8,
                ];
                let (h, sa, v) = crate::color_math::rgb_to_hsv(rgb);
                if let Ok(mut st) = s.lock() {
                    st.editor_rt.cp_hue = h;
                    st.editor_rt.cp_sat = sa;
                    st.editor_rt.cp_bri = v;
                    if let Some(ui) = w.upgrade() {
                        sync_cp_ui(&ui, &st.editor_rt, true);
                    }
                }
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_cp_add_swatch(move || {
            let Ok(mut st) = s.lock() else { return };
            let rgb = crate::color_math::hsv_to_rgb(
                st.editor_rt.cp_hue,
                st.editor_rt.cp_sat,
                st.editor_rt.cp_bri,
            );
            if st.editor_rt.cp_swatches.len() >= 14 {
                st.editor_rt.cp_swatches.remove(0);
            }
            st.editor_rt.cp_swatches.push(rgb);
            if let Some(ui) = w.upgrade() {
                sync_cp_ui(&ui, &st.editor_rt, false);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_cp_pick_swatch(move |col| {
            let (h, sa, v) = crate::color_math::rgb_to_hsv([col.red(), col.green(), col.blue()]);
            if let Ok(mut st) = s.lock() {
                st.editor_rt.cp_hue = h;
                st.editor_rt.cp_sat = sa;
                st.editor_rt.cp_bri = v;
                if let Some(ui) = w.upgrade() {
                    sync_cp_ui(&ui, &st.editor_rt, true);
                }
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_cp_confirm(move || {
            let Ok(mut st) = s.lock() else { return };
            let rgb = crate::color_math::hsv_to_rgb(
                st.editor_rt.cp_hue,
                st.editor_rt.cp_sat,
                st.editor_rt.cp_bri,
            );
            let target = st.editor_rt.text_color_target;
            st.editor_rt.text_color_target = 0;
            let editing_bg = st.editor_rt.cp_editing_bg;
            if let Some(ui) = w.upgrade() {
                ui.set_show_color_picker(false);
                if target == 1 {
                    let sel = active_text_sel(&st.editor_rt, usize::MAX);
                    ui.set_text_color(Color::from_rgb_u8(rgb[0], rgb[1], rgb[2]));
                    if let Some(ls) = &mut st.layer_stack
                        && let Some(mut cur) = ls
                            .layers
                            .get(ls.active_index)
                            .and_then(|l| l.text_data.clone())
                    {
                        let sub_range = sel
                            .map(|(a, b)| (a.min(cur.text.len()), b.min(cur.text.len())))
                            .filter(|&(a, b)| a < b && !(a == 0 && b == cur.text.len()));
                        let updated = if let Some((sa, sb)) = sub_range {
                            cur.apply_span_style(sa, sb, |sp| {
                                sp.color = Some([rgb[0], rgb[1], rgb[2], 255]);
                            });
                            cur
                        } else {
                            read_text_data_from_ui(&ui, &cur)
                        };
                        ls.update_active_text_layer(updated);
                    }
                    push_layer_composite(&w, &st, ui.get_editor_quick_mask());
                    set_status(
                        &w,
                        format!("Text color #{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]),
                    );
                    return;
                } else if target == 2 {
                    ui.set_text_outline_color(Color::from_rgb_u8(rgb[0], rgb[1], rgb[2]));
                    if let Some(ls) = &mut st.layer_stack
                        && let Some(cur) = ls
                            .layers
                            .get(ls.active_index)
                            .and_then(|l| l.text_data.clone())
                    {
                        let updated = read_text_data_from_ui(&ui, &cur);
                        ls.update_active_text_layer(updated);
                    }
                    push_layer_composite(&w, &st, ui.get_editor_quick_mask());
                    set_status(
                        &w,
                        format!("Outline color #{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]),
                    );
                    return;
                }
            }
            if ensure_layer_stack(&mut st)
                && let Some(ls) = &mut st.layer_stack
            {
                if editing_bg {
                    ls.bg_color = [rgb[0], rgb[1], rgb[2], 255];
                } else {
                    ls.fg_color = [rgb[0], rgb[1], rgb[2], 255];
                }
            }
            if let Some(ui) = w.upgrade() {
                push_layer_composite(&w, &st, ui.get_editor_quick_mask());
            }
            set_status(
                &w,
                format!(
                    "Set {} color to #{:02X}{:02X}{:02X}",
                    if editing_bg {
                        "background"
                    } else {
                        "foreground"
                    },
                    rgb[0],
                    rgb[1],
                    rgb[2]
                ),
            );
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_undo(move || {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
                && let Some(lbl) = ls.undo()
            {
                push_layer_composite(
                    &w,
                    &st,
                    w.upgrade().is_some_and(|u| u.get_editor_quick_mask()),
                );
                set_status(&w, format!("Undid: {lbl}"));
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_redo(move || {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
                && let Some(lbl) = ls.redo()
            {
                push_layer_composite(
                    &w,
                    &st,
                    w.upgrade().is_some_and(|u| u.get_editor_quick_mask()),
                );
                set_status(&w, format!("Redid: {lbl}"));
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_add_layer(move || {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(ls) = &mut st.layer_stack
            {
                let n = ls.layers.len() + 1;
                ls.add_layer(&format!("Layer {n}"));
                push_active_layer_view(&w, &st);
                set_status(&w, format!("Added Layer {n}"));
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_layer_dup(move || {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(ls) = &mut st.layer_stack
            {
                ls.duplicate_active_layer();
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_layer_del(move || {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
                && ls.delete_active_layer()
            {
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_layer_flatten(move || {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
            {
                ls.flatten_layers();
                push_active_layer_view(&w, &st);
                set_status(&w, "Flattened all visible layers");
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_layer_move(move |d| {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
                && ls.move_active_layer(d)
            {
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_layer_reorder(move |from, to| {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
                && let (Ok(f), Ok(t)) = (usize::try_from(from), usize::try_from(to))
                && ls.reorder_layer(f, t)
            {
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_layer_toggle_lock(move |idx| {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
                && let Ok(i) = usize::try_from(idx)
                && let Some(locked) = ls.toggle_layer_lock(i)
            {
                push_active_layer_view(&w, &st);
                set_status(
                    &w,
                    if locked {
                        "Layer locked"
                    } else {
                        "Layer unlocked"
                    },
                );
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_layer_select(move |idx| {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
            {
                let i = usize::try_from(idx.max(0)).unwrap_or(0);
                if i < ls.layers.len() {
                    ls.active_index = i;
                    if let Some(td) = ls.layers[i].text_data.as_ref()
                        && let Some(ui) = w.upgrade()
                    {
                        sync_text_ui_from_data(&ui, td);
                    }
                }
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_layer_toggle_vis(move |idx| {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
            {
                let i = usize::try_from(idx.max(0)).unwrap_or(0);
                if let Some(l) = ls.layers.get_mut(i) {
                    l.visible = !l.visible;
                }
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_layer_opacity_changed(move |v| {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
            {
                if let Some(l) = ls.layers.get_mut(ls.active_index) {
                    l.opacity = v.clamp(0.0, 1.0);
                }
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_layer_cycle_blend(move || {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
            {
                if let Some(l) = ls.layers.get_mut(ls.active_index) {
                    let next = (blend_mode_to_index(l.blend_mode) + 1) % 27;
                    l.blend_mode = blend_mode_from_index(next);
                }
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_layer_set_blend(move |idx| {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
            {
                if let Some(l) = ls.layers.get_mut(ls.active_index) {
                    l.blend_mode = blend_mode_from_index(idx.clamp(0, 26));
                }
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_draw_shape(move |shape_idx| {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(ls) = &mut st.layer_stack
            {
                let fg = ls.fg_color;
                ls.add_layer("Shape Layer");
                let kind = match shape_idx {
                    1 => ShapeKind::Ellipse,
                    2 => ShapeKind::Triangle,
                    3 => ShapeKind::Star { points: 5 },
                    _ => ShapeKind::RoundedRect { radius: 24.0 },
                };
                ls.draw_shape(kind, fg);
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_apply_gradient(move || {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(ls) = &mut st.layer_stack
            {
                let (fg, bg) = (ls.fg_color, ls.bg_color);
                ls.add_layer("Gradient Fill");
                if let Some(l) = ls.layers.get_mut(ls.active_index) {
                    l.opacity = 0.45;
                }
                ls.fill_linear_gradient(fg, bg, true);
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_pathfinder(move |op| {
            let p_op = match op {
                1 => PathfinderOp::Subtract,
                2 => PathfinderOp::Intersect,
                3 => PathfinderOp::Exclude,
                _ => PathfinderOp::Union,
            };
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
            {
                if ls.apply_pathfinder_top_two(p_op) {
                    push_active_layer_view(&w, &st);
                    set_status(&w, format!("Applied Pathfinder {p_op:?} to top 2 layers"));
                } else {
                    set_status(&w, "Draw 2 shape layers first to combine with Pathfinder");
                }
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_clear_selection(move || {
            if let Ok(mut st) = s.lock()
                && let Some(ls) = &mut st.layer_stack
            {
                ls.selection = None;
                st.editor_rt.drag_rect = None;
                st.editor_rt.drag_line = None;
                push_active_layer_view(&w, &st);
                set_status(&w, "Selection cleared");
            }
        });
    }
    {
        // Arrow keys in Edit mode nudge active layer content (NEVER cycle next/prev photo!).
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_nudge(move |dx, dy| {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(ls) = &mut st.layer_stack
            {
                ls.push_undo("Nudge Layer");
                ls.translate_active_layer(dx, dy);
                let qm = w.upgrade().is_some_and(|u| u.get_editor_quick_mask());
                push_layer_composite(&w, &st, qm);
                set_status(&w, format!("Nudged layer ({dx}, {dy} px)"));
            }
        });
    }
    {
        // Fast modifier: Alt+Backspace fills Foreground; Ctrl+Backspace fills Background!
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_fill_color(move |is_fg| {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(ls) = &mut st.layer_stack
            {
                let col = if is_fg { ls.fg_color } else { ls.bg_color };
                ls.push_undo(if is_fg {
                    "Fill Foreground"
                } else {
                    "Fill Background"
                });
                ls.fill_with_color(col);
                let qm = w.upgrade().is_some_and(|u| u.get_editor_quick_mask());
                push_layer_composite(&w, &st, qm);
                set_status(
                    &w,
                    if is_fg {
                        "Filled with Foreground color"
                    } else {
                        "Filled with Background color"
                    },
                );
            }
        });
    }
    {
        // Play native Windows alert sound when user clicks outside an active modal dialog.
        ui.on_modal_beep(move || {
            crate::win32_dwm::play_alert_beep();
        });
    }
    {
        // Dedicated Edit Topbar Revert button — resets LayerStack cleanly to untouched original.
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_revert(move || {
            if let Ok(mut st) = s.lock()
                && let Some(disp) = &st.display_bitmap
            {
                st.layer_stack = Some(LayerStack::from_background(
                    disp.width,
                    disp.height,
                    disp.rgba.clone(),
                ));
                st.editor_rt = EditorRuntime::default();
                push_active_layer_view(&w, &st);
                set_status(&w, "Reverted Edit canvas to untouched original");
            }
        });
    }
    {
        // Persist user's dragged vertical split height in Edit mode's Photoshop right dock!
        let s = Arc::clone(state);
        ui.on_editor_split_resized(move |h| {
            if let Ok(mut st) = s.lock() {
                st.prefs.editor_split_top_h = h.clamp(112.0, 560.0);
                st.prefs.save();
            }
        });
    }
    {
        // Animate black/white marching ants without recompositing the image buffer!
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_ants_tick(move |phase| {
            let (Ok(st), Some(ui)) = (s.lock(), w.upgrade()) else {
                return;
            };
            let Some(stack) = &st.layer_stack else {
                ui.set_has_sel_ants(false);
                return;
            };
            if ui.get_editor_quick_mask() || !stack.has_selection() {
                ui.set_has_sel_ants(false);
                ui.set_sel_svg_even(SharedString::from(""));
                ui.set_sel_svg_odd(SharedString::from(""));
                return;
            }
            let zf = ui.get_zoom_factor().max(0.05);
            let dash_doc = ((5.0 / zf).round() as usize).clamp(1, 32);
            let p = usize::try_from(phase.max(0)).unwrap_or(0);
            let (se, so) = stack.selection_marching_ants_svg(dash_doc, p);
            ui.set_sel_svg_even(SharedString::from(se));
            ui.set_sel_svg_odd(SharedString::from(so));
        });
    }
    {
        // Persist user's dragged Edit right-dock width!
        let s = Arc::clone(state);
        ui.on_editor_dock_resized(move |dw| {
            if let Ok(mut st) = s.lock() {
                st.prefs.editor_dock_w = dw.clamp(276.0, 540.0);
                st.prefs.save();
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_swap_colors(move || {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(ls) = &mut st.layer_stack
            {
                std::mem::swap(&mut ls.fg_color, &mut ls.bg_color);
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_reset_colors(move || {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(ls) = &mut st.layer_stack
            {
                ls.fg_color = [242, 107, 33, 255];
                ls.bg_color = [255, 255, 255, 255];
                push_active_layer_view(&w, &st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_save_rpx(move || {
            let Some(dest) = rfd::FileDialog::new()
                .set_file_name("project.rpx")
                .pick_folder()
            else {
                return;
            };
            let res = if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(ls) = &st.layer_stack
            {
                ls.save_rpx(&dest)
            } else {
                return;
            };
            set_status(
                &w,
                match res {
                    Ok(()) => "Saved .rpx bundle".to_owned(),
                    Err(e) => format!("RPX failed: {e}"),
                },
            );
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_export_svg(move || {
            let Some(dest) = rfd::FileDialog::new()
                .add_filter("SVG", &["svg"])
                .set_file_name("layers.svg")
                .save_file()
            else {
                return;
            };
            let res = if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(ls) = &st.layer_stack
            {
                ls.export_svg(&dest)
            } else {
                return;
            };
            set_status(
                &w,
                match res {
                    Ok(()) => "Exported SVG vector layers".to_owned(),
                    Err(e) => format!("SVG failed: {e}"),
                },
            );
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_export_pdf(move || {
            let Some(dest) = rfd::FileDialog::new()
                .add_filter("PDF", &["pdf"])
                .set_file_name("export.pdf")
                .save_file()
            else {
                return;
            };
            let data = s.lock().ok().and_then(|mut st| {
                if ensure_layer_stack(&mut st) {
                    st.layer_stack
                        .as_ref()
                        .map(|ls| (ls.width, ls.height, ls.composite_rgba()))
                } else {
                    None
                }
            });
            if let Some((iw, ih, rgba)) = data {
                set_status(
                    &w,
                    match export_image_pdf(&dest, iw, ih, &rgba) {
                        Ok(()) => "Exported composite PDF".to_owned(),
                        Err(e) => format!("PDF failed: {e}"),
                    },
                );
            }
        });
    }

    // ── Create Studio Callbacks ──
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_create_select_template(move |idx| {
            if let Ok(mut st) = s.lock() {
                st.create_tpl_idx = idx.max(0) as usize;
                st.create_custom_tpl = None;
            }
            render_create_preview(&w, &s);
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_create_add_photos(move || {
            let Some(files) = rfd::FileDialog::new()
                .add_filter(
                    "Images",
                    &["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff"],
                )
                .pick_files()
            else {
                return;
            };
            let loaded: Vec<_> = files
                .into_iter()
                .filter(|p| !crate::privacy::is_cloud_placeholder(p))
                .take(9)
                .filter_map(|p| rustyphotos_codec::decode_thumbnail(&p, 640).ok())
                .collect();
            let count = loaded.len();
            if let Ok(mut st) = s.lock() {
                st.create_photos = loaded;
            }
            if let Some(ui) = w.upgrade() {
                ui.set_create_status_note(SharedString::from(format!(
                    "Loaded {count} local photo(s)."
                )));
            }
            render_create_preview(&w, &s);
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_create_export_png(move || {
            let Some(dest) = rfd::FileDialog::new()
                .add_filter("PNG", &["png"])
                .add_filter("JPEG", &["jpg", "jpeg"])
                .set_file_name("rustyphotos-creation.png")
                .save_file()
            else {
                return;
            };
            let rendered = s
                .lock()
                .ok()
                .map(|st| render_template(&active_create_template(&st), &st.create_photos, 1.0));
            if let Some((cw, ch, rgba)) = rendered {
                set_status(
                    &w,
                    match save_rgba_copy(&dest, cw, ch, &rgba) {
                        Ok(()) => "Exported Create Studio image".to_owned(),
                        Err(e) => format!("Export failed: {e}"),
                    },
                );
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_create_import_template(move || {
            let Some(p) = rfd::FileDialog::new()
                .add_filter("JSON", &["json"])
                .pick_file()
            else {
                return;
            };
            match import_template_json(&p) {
                Ok(tpl) => {
                    let name = tpl.name.clone();
                    if let Ok(mut st) = s.lock() {
                        st.create_custom_tpl = Some(tpl);
                    }
                    render_create_preview(&w, &s);
                    set_status(&w, format!("Imported template: {name}"));
                }
                Err(e) => set_status(&w, format!("Import failed: {e}")),
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_create_export_template(move || {
            let Some(dest) = rfd::FileDialog::new()
                .add_filter("JSON", &["json"])
                .set_file_name("template.json")
                .save_file()
            else {
                return;
            };
            let tpl = s.lock().ok().map(|st| active_create_template(&st));
            if let Some(t) = tpl {
                set_status(
                    &w,
                    match export_template_json(&t, &dest) {
                        Ok(()) => "Saved JSON template".to_owned(),
                        Err(e) => format!("Save failed: {e}"),
                    },
                );
            }
        });
    }

    // ── Forensic v1.8.0 Overlays & Reports ──
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_forensic_overlay(move |kind| {
            let input = s.lock().ok().and_then(|st| {
                let p = st.active_path.clone()?;
                st.display_bitmap
                    .as_ref()
                    .map(|d| (p, d.width, d.height, d.rgba.clone()))
            });
            let Some((target_path, iw, ih, rgba)) = input else {
                return;
            };
            let label = match kind {
                1 => "ELA",
                2 => "Noise",
                3 => "Bit-plane",
                4 => "Clone",
                _ => "Original",
            };
            if kind == 0 {
                if let Some(ui) = w.upgrade()
                    && ui.get_app_mode() != 2
                {
                    ui.set_current_image(to_slint_img(iw, ih, &rgba));
                    ui.set_forensic_overlay_label(SharedString::from(label));
                    ui.set_forensic_case_status(SharedString::from(
                        "Viewing original read-only image",
                    ));
                }
                return;
            }
            let w_bg = w.clone();
            let s_bg = Arc::clone(&s);
            let _ = thread::Builder::new()
                .name("rustyphotos-forensic-vis".to_owned())
                .spawn(move || {
                    let (out_rgba, note) = match kind {
                        1 => match compute_ela_rgba(iw, ih, &rgba, 16.0) {
                            Ok(b) => (b, "ELA Q90 indicator (not proof)".to_owned()),
                            Err(e) => (rgba, format!("ELA failed: {e}")),
                        },
                        2 => (
                            compute_noise_map_rgba(iw, ih, &rgba),
                            "Noise residual indicator (not proof)".to_owned(),
                        ),
                        3 => (
                            extract_channel_bitplane(&rgba, 0, 0),
                            "Red LSB (bit 0) plane indicator".to_owned(),
                        ),
                        4 => {
                            let (b, g) = compute_clone_heatmap_rgba(iw, ih, &rgba);
                            (
                                b,
                                format!("Clone indicator: {g} matching 8×8 group(s) (not proof)"),
                            )
                        }
                        _ => (rgba, "Original".to_owned()),
                    };
                    let _ = slint::invoke_from_event_loop(move || {
                        let still_active = s_bg
                            .lock()
                            .ok()
                            .is_some_and(|st| st.active_path.as_ref() == Some(&target_path));
                        if still_active
                            && let Some(ui) = w_bg.upgrade()
                            && ui.get_app_mode() != 2
                        {
                            ui.set_current_image(to_slint_img(iw, ih, &out_rgba));
                            ui.set_forensic_overlay_label(SharedString::from(label));
                            ui.set_forensic_case_status(SharedString::from(note));
                        }
                    });
                });
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_forensic_export_pdf(move || {
            let Some(dest) = rfd::FileDialog::new()
                .add_filter("PDF", &["pdf"])
                .set_file_name("forensic-report.pdf")
                .save_file()
            else {
                return;
            };
            let info = s.lock().ok().and_then(|st| {
                let rep = st.forensic_report.as_ref()?;
                let name = st
                    .active_path
                    .as_ref()?
                    .file_name()?
                    .to_string_lossy()
                    .into_owned();
                Some((name.clone(), rep.sha256.clone(), rep.to_plain_text(&name)))
            });
            if let Some((name, sha, text)) = info {
                match export_text_report_pdf(
                    &dest,
                    &format!("RustyPhotos v1.8.0 Forensic — {name}"),
                    &text,
                ) {
                    Ok(()) => {
                        if let Some(l) = case_log_path() {
                            let _ = append_case_log(&l, &name, &sha, "export_report_pdf");
                        }
                        set_status(&w, "Exported forensic PDF report");
                    }
                    Err(e) => set_status(&w, format!("PDF failed: {e}")),
                }
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_forensic_export_json(move || {
            let Some(dest) = rfd::FileDialog::new().add_filter("JSON", &["json"]).set_file_name("forensic-report.json").save_file() else { return };
            let info = s.lock().ok().and_then(|st| {
                let rep = st.forensic_report.as_ref()?;
                let name = st.active_path.as_ref()?.file_name()?.to_string_lossy().into_owned();
                Some((name.clone(), rep.sha256.clone(), serde_json::json!({ "app_version": crate::updater::CURRENT_VERSION, "file_name": name, "sha256": rep.sha256, "blake3": rep.blake3, "bytes": rep.byte_size, "magic": rep.detected_magic, "entropy": rep.shannon_entropy, "trailing": rep.trailing_bytes, "markers": rep.markers_found })))
            });
            if let Some((name, sha, val)) = info
                && let Ok(j) = serde_json::to_string_pretty(&val)
                && fs::write(&dest, j).is_ok()
            {
                if let Some(l) = case_log_path() {
                    let _ = append_case_log(&l, &name, &sha, "export_report_json");
                }
                set_status(&w, "Exported forensic JSON report");
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_forensic_batch_hash(move || {
            let paths: Vec<PathBuf> = s
                .lock()
                .ok()
                .map(|st| st.folder_items.iter().map(|e| e.path.clone()).collect())
                .unwrap_or_default();
            if paths.is_empty() {
                return;
            }
            let Some(dest) = rfd::FileDialog::new()
                .add_filter("SHA-256", &["txt"])
                .set_file_name("SHA256SUMS-folder.txt")
                .save_file()
            else {
                return;
            };
            let w_bg = w.clone();
            let _ = thread::Builder::new()
                .name("rustyphotos-batch-hash".to_owned())
                .spawn(move || {
                    let mut out = String::new();
                    let mut hashed = 0_usize;
                    for p in &paths {
                        if crate::privacy::is_cloud_placeholder(p) {
                            continue;
                        }
                        if let Ok(bytes) = fs::read(p) {
                            let mut h = String::with_capacity(64);
                            for b in Sha256::digest(&bytes) {
                                let _ = write!(h, "{b:02x}");
                            }
                            let _ = writeln!(
                                out,
                                "{h} *{}",
                                p.file_name()
                                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                            );
                            hashed += 1;
                        }
                    }
                    let ok = fs::write(&dest, out).is_ok();
                    let _ = slint::invoke_from_event_loop(move || {
                        set_status(
                            &w_bg,
                            if ok {
                                format!("Batch hashed {hashed} local files")
                            } else {
                                "Failed writing manifest".to_owned()
                            },
                        );
                    });
                });
        });
    }
    {
        let w = weak.clone();
        ui.on_forensic_verify_log(move || {
            let Some(log) = case_log_path() else { return };
            let msg = if !log.exists() {
                "Case log clean (no entries yet)"
            } else if verify_case_log(&log) {
                "Case log SHA-256 chain VERIFIED"
            } else {
                "WARNING: Case log tampered!"
            };
            if let Some(ui) = w.upgrade() {
                ui.set_forensic_case_status(SharedString::from(msg));
            }
            set_status(&w, msg);
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_ai_import_pack(move || {
            let Some(dir) = rfd::FileDialog::new().pick_folder() else {
                return;
            };
            let msg = match install_verified_pack(&dir) {
                Ok(m) => format!(
                    "Verified & installed '{}' ({}, SHA-256 OK).",
                    m.id, m.license
                ),
                Err(e) => e,
            };
            let rt = inspect_runtime_status();
            if let Ok(mut st) = s.lock() {
                st.ai_lifecycle.unload_if_idle(0);
            }
            if let Some(ui) = w.upgrade() {
                ui.set_ai_status_text(SharedString::from(msg));
                ui.set_ai_runtime_summary(SharedString::from(rt.summary));
            }
        });
    }
    {
        let w = weak.clone();
        ui.on_ai_verify_runtime(move || {
            let rt = inspect_runtime_status();
            if let Some(ui) = w.upgrade() {
                ui.set_ai_runtime_summary(SharedString::from(&rt.summary));
                let detail = if rt.installed_packs.is_empty() {
                    "No verified packs installed yet. Viewer & Gallery run 100% pure Rust."
                        .to_owned()
                } else {
                    let names: Vec<String> = rt
                        .installed_packs
                        .iter()
                        .map(|m| format!("{} [{}]", m.id, m.task))
                        .collect();
                    format!("Verified local packs: {}", names.join(", "))
                };
                ui.set_ai_status_text(SharedString::from(detail));
            }
            set_status(&w, rt.summary);
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_ai_remove_all_packs(move || {
            let msg = match remove_all_packs() {
                Ok(n) => format!("Removed {n} installed local model pack(s)."),
                Err(e) => format!("Failed removing packs: {e}"),
            };
            if let Ok(mut st) = s.lock() {
                st.ai_lifecycle.active_model_id = None;
                st.ai_lifecycle.last_used = None;
            }
            let rt = inspect_runtime_status();
            if let Some(ui) = w.upgrade() {
                ui.set_ai_status_text(SharedString::from(&msg));
                ui.set_ai_runtime_summary(SharedString::from(rt.summary));
            }
            set_status(&w, msg);
        });
    }

    // ── Part A: Pure-Rust Smart Memories (background worker, strictly lazy!) ──
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_memories_build(move || {
            let (entries, favs, hidden, cancel) = {
                let Ok(mut st) = s.lock() else { return };
                if let Some(old) = st.memories_cancel.take() {
                    old.cancel();
                }
                if st.folder_items.is_empty() {
                    if let Some(ui) = w.upgrade() {
                        ui.set_memories_status(SharedString::from("Open a folder of photos first, then click Build Memories."));
                    }
                    return;
                }
                let tok = CancelToken::new();
                st.memories_cancel = Some(tok.clone());
                (st.folder_items.clone(), st.prefs.favorites.clone(), st.memories_hidden.clone(), tok)
            };
            if let Some(ui) = w.upgrade() {
                ui.set_memories_scanning(true);
                ui.set_memories_progress(0.0);
                ui.set_memories_status(SharedString::from(format!("Scoring {} photos locally (sharpness, exposure, dHash)…", entries.len())));
            }
            let w_bg = w.clone();
            let s_bg = Arc::clone(&s);
            let _ = thread::Builder::new().name("rustyphotos-memories".to_owned()).spawn(move || {
                let mut last_pct = 0_usize;
                let cancel_cb = cancel.clone();
                let scored = score_folder_entries(&entries, &favs, &hidden, &cancel, |done, total| {
                    if cancel_cb.is_cancelled() {
                        return;
                    }
                    let pct = if total > 0 { (done * 100) / total } else { 100 };
                    if pct >= last_pct + 4 || done == total {
                        last_pct = pct;
                        let frac = if total > 0 { done as f32 / total as f32 } else { 1.0 };
                        let wb = w_bg.clone();
                        let cc = cancel_cb.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if !cc.is_cancelled()
                                && let Some(ui) = wb.upgrade()
                            {
                                ui.set_memories_progress(frac);
                            }
                        });
                    }
                });
                if cancel.is_cancelled() {
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = w_bg.upgrade()
                            && ui.get_memories_scanning()
                        {
                            ui.set_memories_scanning(false);
                            ui.set_memories_status(SharedString::from("Memory scan cancelled."));
                        }
                    });
                    return;
                }
                let now_secs = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| i64::try_from(d.as_secs()).unwrap_or(0))
                    .unwrap_or(0);
                let cards = build_memory_cards(&scored, now_secs, &hidden);
                let count = cards.len();
                let total_scored = scored.len();
                let still_current = if let Ok(mut st) = s_bg.lock() {
                    if cancel.is_cancelled() {
                        false
                    } else {
                        st.memory_cards = cards;
                        st.memories_cancel = None;
                        true
                    }
                } else {
                    false
                };
                if !still_current {
                    return;
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if cancel.is_cancelled() {
                        return;
                    }
                    if let Some(ui) = w_bg.upgrade() {
                        ui.set_memories_scanning(false);
                        ui.set_memories_progress(1.0);
                        ui.set_memories_status(SharedString::from(format!(
                            "Built {count} memories from {total_scored} photos (100% offline, 0 MB AI)."
                        )));
                    }
                    refresh_memory_cards_ui(&w_bg, &s_bg);
                });
            });
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_memories_cancel(move || {
            if let Ok(st) = s.lock()
                && let Some(tok) = &st.memories_cancel
            {
                tok.cancel();
            }
            if let Some(ui) = w.upgrade() {
                ui.set_memories_scanning(false);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_memories_hide(move |idx| {
            if let Ok(mut st) = s.lock()
                && let Ok(i) = usize::try_from(idx.max(0))
                && i < st.memory_cards.len()
            {
                let id = st.memory_cards[i].id.clone();
                st.memories_hidden.hidden_memory_ids.insert(id);
                st.memories_hidden.save();
                st.memory_cards.remove(i);
            }
            refresh_memory_cards_ui(&w, &s);
            set_status(&w, "Memory hidden permanently (local store)");
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_memories_reset_hidden(move || {
            if let Ok(mut st) = s.lock() {
                st.memories_hidden.reset_all();
            }
            if let Some(ui) = w.upgrade() {
                ui.set_memories_status(SharedString::from(
                    "Hidden memories restored — click Build Memories to rebuild.",
                ));
            }
            set_status(&w, "Restored all hidden memories");
        });
    }

    // ── Part B: Animated Ken Burns Recap Player + Pure-Rust WAV Beat Sync + Export ──
    let recap_timer = Rc::new(Timer::default());
    {
        let (w, s, t) = (weak.clone(), Arc::clone(state), Rc::clone(&recap_timer));
        ui.on_memories_play_recap(move |idx| {
            let Some((title, paths)) = s.lock().ok().and_then(|st| {
                let c = st.memory_cards.get(usize::try_from(idx.max(0)).ok()?)?;
                Some((c.title.clone(), c.photo_paths.clone()))
            }) else {
                return;
            };
            let mut slides = Vec::with_capacity(paths.len().min(24));
            for p in paths.iter().take(24) {
                if crate::privacy::is_cloud_placeholder(p) {
                    continue;
                }
                if let Ok((sw, sh, rgba)) = decode_thumbnail(p, 1280) {
                    slides.push((sw, sh, rgba));
                }
            }
            if slides.is_empty() {
                return;
            }
            if let Ok(mut st) = s.lock() {
                st.recap_rt = RecapRuntime {
                    title: title.clone(),
                    photo_paths: paths,
                    slides,
                    slide_idx: 0,
                    slide_progress: 0.0,
                    playing: true,
                    audio_path: None,
                    beat_cuts: Vec::new(),
                    slide_duration_sec: 3.0,
                    export_cancel: None,
                };
            }
            if let Some(ui) = w.upgrade() {
                ui.set_recap_title(SharedString::from(title));
                ui.set_recap_audio_label(SharedString::from("No audio (3.0s cadence)"));
                ui.set_recap_export_status(SharedString::from(""));
                ui.set_recap_playing(true);
                ui.set_show_recap(true);
            }
            push_recap_frame(&w, &s);
            let (wt, st_t) = (w.clone(), Arc::clone(&s));
            t.start(
                TimerMode::Repeated,
                std::time::Duration::from_millis(50),
                move || {
                    let advance = {
                        let Ok(mut st) = st_t.lock() else { return };
                        if !st.recap_rt.playing || st.recap_rt.slides.is_empty() {
                            return;
                        }
                        let dur = st.recap_rt.slide_duration_sec.max(1.2);
                        st.recap_rt.slide_progress += 0.05 / dur;
                        if st.recap_rt.slide_progress >= 1.0 {
                            st.recap_rt.slide_progress = 0.0;
                            st.recap_rt.slide_idx =
                                (st.recap_rt.slide_idx + 1) % st.recap_rt.slides.len();
                        }
                        true
                    };
                    if advance {
                        push_recap_frame(&wt, &st_t);
                    }
                },
            );
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_recap_toggle_play(move || {
            let playing = if let Ok(mut st) = s.lock() {
                st.recap_rt.playing = !st.recap_rt.playing;
                st.recap_rt.playing
            } else {
                false
            };
            if let Some(ui) = w.upgrade() {
                ui.set_recap_playing(playing);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_recap_prev(move || {
            if let Ok(mut st) = s.lock()
                && !st.recap_rt.slides.is_empty()
            {
                let n = st.recap_rt.slides.len();
                st.recap_rt.slide_idx = (st.recap_rt.slide_idx + n - 1) % n;
                st.recap_rt.slide_progress = 0.0;
            }
            push_recap_frame(&w, &s);
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_recap_next(move || {
            if let Ok(mut st) = s.lock()
                && !st.recap_rt.slides.is_empty()
            {
                st.recap_rt.slide_idx = (st.recap_rt.slide_idx + 1) % st.recap_rt.slides.len();
                st.recap_rt.slide_progress = 0.0;
            }
            push_recap_frame(&w, &s);
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_recap_load_audio(move || {
            let Some(p) = rfd::FileDialog::new()
                .add_filter("PCM Audio", &["wav"])
                .pick_file()
            else {
                return;
            };
            match detect_beats_wav(&p, 1.5, 4.5) {
                Ok(track) => {
                    let count = track.cut_times_sec.len();
                    let avg = if count > 0 {
                        (track.duration_sec / count as f32).clamp(1.5, 4.5)
                    } else {
                        3.0
                    };
                    let fname = p
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    if let Ok(mut st) = s.lock() {
                        st.recap_rt.audio_path = Some(p);
                        st.recap_rt.beat_cuts = track.cut_times_sec;
                        st.recap_rt.slide_duration_sec = avg;
                    }
                    if let Some(ui) = w.upgrade() {
                        ui.set_recap_audio_label(SharedString::from(format!(
                            "{fname} ({count} beats · {avg:.1}s/slide)"
                        )));
                    }
                }
                Err(e) => {
                    if let Some(ui) = w.upgrade() {
                        ui.set_recap_export_status(SharedString::from(e));
                    }
                }
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_recap_export(move || {
            let Some(dest) = rfd::FileDialog::new()
                .set_file_name("rustyphotos-recap")
                .pick_folder()
            else {
                return;
            };
            let (title, paths, audio, beats, cancel) = {
                let Ok(mut st) = s.lock() else { return };
                let tok = CancelToken::new();
                st.recap_rt.export_cancel = Some(tok.clone());
                (
                    st.recap_rt.title.clone(),
                    st.recap_rt.photo_paths.clone(),
                    st.recap_rt.audio_path.clone(),
                    st.recap_rt.beat_cuts.clone(),
                    tok,
                )
            };
            if let Some(ui) = w.upgrade() {
                ui.set_recap_export_status(SharedString::from("Exporting recap offline…"));
            }
            let w_bg = w.clone();
            let _ = thread::Builder::new()
                .name("rustyphotos-recap-export".to_owned())
                .spawn(move || {
                    let msg = match export_recap(
                        &title,
                        &paths,
                        audio.as_deref(),
                        &beats,
                        &dest,
                        &cancel,
                    ) {
                        Ok(m) | Err(m) => m,
                    };
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = w_bg.upgrade() {
                            ui.set_recap_export_status(SharedString::from(&msg));
                        }
                        set_status(&w_bg, msg);
                    });
                });
        });
    }
    {
        let (w, s, t) = (weak.clone(), Arc::clone(state), Rc::clone(&recap_timer));
        ui.on_recap_close(move || {
            t.stop();
            if let Ok(mut st) = s.lock() {
                st.recap_rt.playing = false;
                if let Some(tok) = st.recap_rt.export_cancel.take() {
                    tok.cancel();
                }
                st.recap_rt.slides.clear();
            }
            if let Some(ui) = w.upgrade() {
                ui.set_show_recap(false);
                ui.set_recap_playing(false);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_people_delete_all(move || {
            if let Ok(mut st) = s.lock() {
                let _ = st.people_db.delete_all_face_data();
                st.people_db = PeopleDb::default();
            }
            if let Some(ui) = w.upgrade() {
                ui.set_people_count_text(SharedString::from(
                    "All face data permanently deleted (0 records).",
                ));
            }
            set_status(&w, "Deleted all local face data");
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_update_request_preview(move || {
            let offline = s.lock().ok().is_some_and(|st| st.prefs.offline_lock);
            let Some(ui) = w.upgrade() else { return };
            if let Err(msg) = check_network_allowed(offline, "Check for Updates") {
                ui.set_show_url_preview(false);
                ui.set_update_phase(6);
                ui.set_update_status(SharedString::from(msg));
                return;
            }
            ui.set_url_preview_text(SharedString::from(updater_endpoints_preview(GITHUB_REPO)));
            ui.set_show_url_preview(true);
        });
    }
    {
        let (w, s) = (weak, Arc::clone(state));
        ui.on_update_confirm_check(move || {
            let offline = s.lock().ok().is_some_and(|st| st.prefs.offline_lock);
            if let Err(msg) = check_network_allowed(offline, "Check for Updates") {
                if let Some(ui) = w.upgrade() {
                    ui.set_update_phase(6);
                    ui.set_update_status(SharedString::from(msg));
                }
                return;
            }
            if let Some(ui) = w.upgrade() {
                ui.invoke_update_check();
            }
        });
    }
}

fn sync_cp_ui(ui: &MainWindow, rt: &EditorRuntime, regen_sv: bool) {
    let rgb = crate::color_math::hsv_to_rgb(rt.cp_hue, rt.cp_sat, rt.cp_bri);
    let (c, m, y, k) = crate::color_math::rgb_to_cmyk(rgb);
    if regen_sv {
        let (sw, sh, sbuf) = crate::color_math::render_sv_square(rt.cp_hue, 180);
        ui.set_cp_sv_image(to_slint_img(sw, sh, &sbuf));
    }
    ui.set_cp_hue(rt.cp_hue);
    ui.set_cp_sat(rt.cp_sat);
    ui.set_cp_bri(rt.cp_bri);
    ui.set_cp_new_color(Color::from_rgb_u8(rgb[0], rgb[1], rgb[2]));
    ui.set_cp_r(i32::from(rgb[0]));
    ui.set_cp_g(i32::from(rgb[1]));
    ui.set_cp_b(i32::from(rgb[2]));
    ui.set_cp_c(c);
    ui.set_cp_m(m);
    ui.set_cp_y(y);
    ui.set_cp_k(k);
    ui.set_cp_hex(SharedString::from(format!(
        "{:02x}{:02x}{:02x}",
        rgb[0], rgb[1], rgb[2]
    )));
    let sw_cols: Vec<Color> = rt
        .cp_swatches
        .iter()
        .map(|s| Color::from_rgb_u8(s[0], s[1], s[2]))
        .collect();
    ui.set_cp_swatches(ModelRc::from(Rc::new(VecModel::from(sw_cols))));
}

fn active_create_template(st: &AppState) -> crate::create_studio::CreateTemplate {
    if let Some(c) = &st.create_custom_tpl {
        return c.clone();
    }
    let all = builtin_templates();
    all.get(st.create_tpl_idx)
        .cloned()
        .unwrap_or_else(|| all[0].clone())
}

fn render_create_preview(weak: &slint::Weak<MainWindow>, state: &Arc<Mutex<AppState>>) {
    let rendered = state
        .lock()
        .ok()
        .map(|st| render_template(&active_create_template(&st), &st.create_photos, 0.35));
    if let Some((w, h, rgba)) = rendered
        && let Some(ui) = weak.upgrade()
    {
        ui.set_create_preview_image(to_slint_img(w, h, &rgba));
        ui.set_create_has_preview(true);
    }
}

fn refresh_memory_cards_ui(weak: &slint::Weak<MainWindow>, state: &Arc<Mutex<AppState>>) {
    let raw: Vec<(usize, String, String, String, PathBuf)> = state
        .lock()
        .ok()
        .map(|st| {
            st.memory_cards
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    (
                        i,
                        c.kind.badge().to_owned(),
                        c.title.clone(),
                        c.subtitle.clone(),
                        c.cover_path.clone(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let items: Vec<MemoryCardItem> = raw
        .into_iter()
        .map(|(i, badge, title, subtitle, cover_path)| {
            let decoded = decode_thumbnail(&cover_path, 320).ok();
            let (has_cover, cover) = match decoded {
                Some((tw, th, rgba)) => (true, to_slint_img(tw, th, &rgba)),
                None => (false, slint::Image::default()),
            };
            MemoryCardItem {
                index: i32::try_from(i).unwrap_or(0),
                badge: SharedString::from(badge),
                title: SharedString::from(title),
                subtitle: SharedString::from(subtitle),
                cover,
                has_cover,
            }
        })
        .collect();
    if let Some(ui) = weak.upgrade() {
        ui.set_memory_cards(ModelRc::from(Rc::new(VecModel::from(items))));
    }
}

fn push_recap_frame(weak: &slint::Weak<MainWindow>, state: &Arc<Mutex<AppState>>) {
    let frame_info = state.lock().ok().and_then(|st| {
        let rt = &st.recap_rt;
        let (sw, sh, rgba) = rt.slides.get(rt.slide_idx)?;
        let (dw, dh) = (960_u32, 540_u32);
        let mut frame =
            render_ken_burns_frame(*sw, *sh, rgba, dw, dh, rt.slide_progress, rt.slide_idx);
        // Smooth crossfade on first 14% of each slide
        if rt.slide_progress < 0.14 && rt.slides.len() > 1 {
            let prev_idx = (rt.slide_idx + rt.slides.len() - 1) % rt.slides.len();
            let (pw, ph, prgba) = &rt.slides[prev_idx];
            let prev = render_ken_burns_frame(*pw, *ph, prgba, dw, dh, 1.0, prev_idx);
            frame = blend_frames(&prev, &frame, rt.slide_progress / 0.14);
        }
        let counter = format!("{} / {}", rt.slide_idx + 1, rt.slides.len());
        Some((dw, dh, frame, counter, rt.slide_progress))
    });
    if let Some((w, h, rgba, counter, prog)) = frame_info
        && let Some(ui) = weak.upgrade()
    {
        ui.set_recap_frame_image(to_slint_img(w, h, &rgba));
        ui.set_recap_has_frame(true);
        ui.set_recap_counter(SharedString::from(counter));
        ui.set_recap_progress(prog);
    }
}

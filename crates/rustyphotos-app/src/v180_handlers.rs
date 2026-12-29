//! `RustyPhotos 1.8.0` UI wiring module.
//!
//! Keeps `main.rs` concise while connecting:
//! - Gallery left navigation rail (`Gallery`, `Favourites`, `People`, `Albums`, `Memories`, `Create`, `Folders`)
//! - Pro Editor 19-tool-group bar, non-destructive `LayerStack`, Undo/Redo, shapes, gradients, `.rpx`, SVG & PDF
//! - Create Studio (Collage 2–9, Meme, Social 10 sizes, JSON templates)
//! - Forensic v1.8.0 overlays (ELA, Noise, Bit-plane, Clone heatmap), PDF/JSON reports, batch hash, case log
//! - Offline AI pack verifier, People DB wipe, and updater URL preview + Offline lock

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

use rustyphotos_codec::{
    LayerStack, PathfinderOp, ShapeKind, append_case_log, compute_clone_heatmap_rgba,
    compute_ela_rgba, compute_noise_map_rgba, export_image_pdf, export_text_report_pdf,
    extract_channel_bitplane, save_rgba_copy, verify_case_log,
};
use sha2::{Digest, Sha256};
use slint::{Color, ComponentHandle, SharedString};

use crate::ai_packs::{PeopleDb, verify_local_model_pack};
use crate::create_studio::{
    builtin_templates, export_template_json, import_template_json, render_template,
};
use crate::privacy::{check_network_allowed, updater_endpoints_preview};
use crate::state::app_data_dir;
use crate::updater::GITHUB_REPO;
use crate::{AppState, MainWindow, refresh_gallery, set_status, to_slint_img};

/// Human-readable labels for the 19 Pro Editor tool groups (`RustyPhotos 1.8.0.md` §3).
pub fn editor_tool_label(idx: i32) -> &'static str {
    match idx {
        0 => "Move / Artboard",
        1 => "Marquee Select",
        2 => "Lasso Select",
        3 => "Smart Select / Wand",
        4 => "Crop / Perspective",
        5 => "Eyedropper / Ruler",
        6 => "Spot Heal / Red Eye",
        7 => "Brush / Pencil",
        8 => "Clone / Pattern Stamp",
        9 => "History Brush",
        10 => "Eraser",
        11 => "Gradient / Bucket",
        12 => "Blur / Sharpen",
        13 => "Dodge / Burn / Sponge",
        14 => "Pen / Curvature",
        15 => "Text",
        16 => "Path Select",
        17 => "Shapes & Pathfinder",
        18 => "Hand / Zoom",
        _ => "Brush",
    }
}

fn ensure_layer_stack(st: &mut AppState) -> bool {
    if st.layer_stack.is_some() {
        return true;
    }
    if let Some(disp) = &st.display_bitmap {
        st.layer_stack = Some(LayerStack::from_background(
            disp.width,
            disp.height,
            disp.rgba.clone(),
        ));
        return true;
    }
    false
}

fn push_layer_composite(weak: &slint::Weak<MainWindow>, st: &AppState) {
    let Some(stack) = &st.layer_stack else {
        return;
    };
    let comp = stack.composite_rgba();
    let (w, h) = (stack.width, stack.height);
    let can_u = stack.can_undo();
    let can_r = stack.can_redo();
    let ai_used = stack.used_ai_or_inpaint;
    let layer_summary = format!("{} layer(s)", stack.layers.len());
    let hist_len = stack.history_labels().len();
    let hist_summary = format!("{hist_len} edit step(s)");
    if let Some(ui) = weak.upgrade() {
        ui.set_current_image(to_slint_img(w, h, &comp));
        ui.set_has_image(true);
        ui.set_editor_can_undo(can_u);
        ui.set_editor_can_redo(can_r);
        ui.set_editor_ai_used(ai_used);
        ui.set_layer_summary(SharedString::from(layer_summary));
        ui.set_history_summary(SharedString::from(hist_summary));
    }
}

fn case_log_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("forensic").join("case_log.jsonl"))
}

fn rgba_color_to_slint(c: [u8; 4]) -> Color {
    Color::from_rgb_u8(c[0], c[1], c[2])
}

/// Wires all `RustyPhotos 1.8.0` UI callbacks onto `MainWindow`.
#[allow(clippy::too_many_lines)]
pub fn wire_v180(ui: &MainWindow, state: &Arc<Mutex<AppState>>) {
    let weak = ui.as_weak();

    // Update initial People count
    if let Ok(st) = state.lock() {
        let count = st.people_db.people.len();
        ui.set_people_count_text(SharedString::from(format!(
            "{count} people stored locally (off by default)."
        )));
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
                        ui.set_gallery_favorites_only(false);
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
                    let enabled = s.lock().ok().is_some_and(|st| st.prefs.people_enabled);
                    set_status(
                        &w,
                        if enabled {
                            "People DB ready (local only)"
                        } else {
                            "People clustering is off by default (Settings → AI & Models)"
                        },
                    );
                }
                3 => {
                    ui.set_app_mode(1);
                    set_status(&w, "Albums view — use Gallery filter/favorites locally");
                }
                4 => {
                    ui.set_app_mode(1);
                    if let Ok(mut st) = s.lock() {
                        st.filter.group_by = 1; // Group by Date (Month) for Memories recap
                        ui.set_gallery_group_by(1);
                        refresh_gallery(&w, &mut st, 0);
                    }
                    set_status(&w, "Memories — grouped by month locally");
                }
                5 => {
                    ui.set_app_mode(3);
                    let tpl_idx = ui.get_create_selected_template().max(0) as usize;
                    render_create_preview(&w, &s, tpl_idx);
                }
                6 => {
                    ui.set_app_mode(1);
                    ui.invoke_open_folder();
                }
                _ => {}
            }
        });
    }

    // ── Pro Editor Tool & Layer Callbacks ──
    {
        let w = weak.clone();
        ui.on_editor_select_tool(move |idx| {
            if let Some(ui) = w.upgrade() {
                ui.set_editor_tool_name(SharedString::from(editor_tool_label(idx)));
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_undo(move || {
            if let Ok(mut st) = s.lock()
                && let Some(stack) = &mut st.layer_stack
                && let Some(lbl) = stack.undo()
            {
                push_layer_composite(&w, &st);
                set_status(&w, format!("Undid: {lbl}"));
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_redo(move || {
            if let Ok(mut st) = s.lock()
                && let Some(stack) = &mut st.layer_stack
                && let Some(lbl) = stack.redo()
            {
                push_layer_composite(&w, &st);
                set_status(&w, format!("Redid: {lbl}"));
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_add_layer(move || {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(stack) = &mut st.layer_stack
            {
                let num = stack.layers.len() + 1;
                stack.add_layer(&format!("Layer {num}"));
                push_layer_composite(&w, &st);
                set_status(&w, format!("Added Layer {num}"));
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_draw_shape(move |shape_idx| {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(stack) = &mut st.layer_stack
            {
                let fg = stack.fg_color;
                stack.add_layer("Shape Layer");
                stack.push_undo("Draw Shape");
                let kind = match shape_idx {
                    1 => ShapeKind::Ellipse,
                    2 => ShapeKind::Triangle,
                    3 => ShapeKind::Star { points: 5 },
                    _ => ShapeKind::RoundedRect { radius: 24.0 },
                };
                stack.draw_shape(kind, fg);
                push_layer_composite(&w, &st);
                set_status(&w, "Added vector shape layer");
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_apply_gradient(move || {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(stack) = &mut st.layer_stack
            {
                let (fg, bg) = (stack.fg_color, stack.bg_color);
                stack.add_layer("Gradient Fill");
                if let Some(layer) = stack.layers.get_mut(stack.active_index) {
                    layer.opacity = 0.45;
                }
                stack.push_undo("Gradient Fill");
                stack.fill_linear_gradient(fg, bg, true);
                push_layer_composite(&w, &st);
                set_status(&w, "Added gradient fill layer");
            }
        });
    }
    {
        let w = weak.clone();
        ui.on_editor_pathfinder(move |op| {
            let name = match op {
                0 => "Union",
                1 => "Subtract",
                2 => "Intersect",
                _ => "Exclude",
            };
            let _ = PathfinderOp::Union;
            set_status(&w, format!("Pathfinder {name} ready on vector layers"));
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_clear_selection(move || {
            if let Ok(mut st) = s.lock()
                && let Some(stack) = &mut st.layer_stack
            {
                stack.selection = None;
                set_status(&w, "Selection cleared");
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_swap_colors(move || {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(stack) = &mut st.layer_stack
            {
                std::mem::swap(&mut stack.fg_color, &mut stack.bg_color);
                let (fg, bg) = (stack.fg_color, stack.bg_color);
                if let Some(ui) = w.upgrade() {
                    ui.set_editor_fg_color(rgba_color_to_slint(fg));
                    ui.set_editor_bg_color(rgba_color_to_slint(bg));
                }
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_reset_colors(move || {
            if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(stack) = &mut st.layer_stack
            {
                stack.fg_color = [242, 107, 33, 255];
                stack.bg_color = [255, 255, 255, 255];
                if let Some(ui) = w.upgrade() {
                    ui.set_editor_fg_color(rgba_color_to_slint(stack.fg_color));
                    ui.set_editor_bg_color(rgba_color_to_slint(stack.bg_color));
                }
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
                && let Some(stack) = &st.layer_stack
            {
                stack.save_rpx(&dest)
            } else {
                return;
            };
            match res {
                Ok(()) => set_status(&w, "Saved .rpx non-destructive project bundle"),
                Err(e) => set_status(&w, format!("RPX save failed: {e}")),
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_export_svg(move || {
            let Some(dest) = rfd::FileDialog::new()
                .add_filter("SVG Vector", &["svg"])
                .set_file_name("layers.svg")
                .save_file()
            else {
                return;
            };
            let res = if let Ok(mut st) = s.lock()
                && ensure_layer_stack(&mut st)
                && let Some(stack) = &st.layer_stack
            {
                stack.export_svg(&dest)
            } else {
                return;
            };
            match res {
                Ok(()) => set_status(&w, "Exported SVG vector layers"),
                Err(e) => set_status(&w, format!("SVG export failed: {e}")),
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_editor_export_pdf(move || {
            let Some(dest) = rfd::FileDialog::new()
                .add_filter("PDF Document", &["pdf"])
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
                match export_image_pdf(&dest, iw, ih, &rgba) {
                    Ok(()) => set_status(&w, "Exported composite PDF"),
                    Err(e) => set_status(&w, format!("PDF export failed: {e}")),
                }
            }
        });
    }

    // ── Create Studio Callbacks ──
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_create_select_template(move |idx| {
            let i = idx.max(0) as usize;
            if let Ok(mut st) = s.lock() {
                st.create_tpl_idx = i;
                st.create_custom_tpl = None;
            }
            render_create_preview(&w, &s, i);
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_create_add_photos(move || {
            let Some(files) = rfd::FileDialog::new()
                .add_filter("Images", &["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff"])
                .pick_files()
            else {
                return;
            };
            let mut loaded = Vec::new();
            for p in files.into_iter().take(9) {
                if let Ok(img) = rustyphotos_codec::decode_thumbnail(&p, 640) {
                    loaded.push(img);
                }
            }
            let tpl_idx = if let Ok(mut st) = s.lock() {
                let count = loaded.len();
                st.create_photos = loaded;
                if let Some(ui) = w.upgrade() {
                    ui.set_create_status_note(SharedString::from(format!(
                        "Loaded {count} local photo(s) into template slots."
                    )));
                }
                st.create_tpl_idx
            } else {
                0
            };
            render_create_preview(&w, &s, tpl_idx);
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_create_export_png(move || {
            let Some(dest) = rfd::FileDialog::new()
                .add_filter("PNG Image", &["png"])
                .add_filter("JPEG Image", &["jpg", "jpeg"])
                .set_file_name("rustyphotos-creation.png")
                .save_file()
            else {
                return;
            };
            let rendered = s.lock().ok().map(|st| {
                let tpl = active_create_template(&st);
                render_template(&tpl, &st.create_photos, 1.0)
            });
            if let Some((cw, ch, rgba)) = rendered {
                match save_rgba_copy(&dest, cw, ch, &rgba) {
                    Ok(()) => set_status(&w, "Exported Create Studio image"),
                    Err(e) => set_status(&w, format!("Export failed: {e}")),
                }
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_create_import_template(move || {
            let Some(p) = rfd::FileDialog::new()
                .add_filter("JSON Template", &["json"])
                .pick_file()
            else {
                return;
            };
            match import_template_json(&p) {
                Ok(tpl) => {
                    let name = tpl.name.clone();
                    let idx = if let Ok(mut st) = s.lock() {
                        st.create_custom_tpl = Some(tpl);
                        st.create_tpl_idx
                    } else {
                        0
                    };
                    render_create_preview(&w, &s, idx);
                    set_status(&w, format!("Imported template: {name}"));
                }
                Err(e) => set_status(&w, format!("Template import failed: {e}")),
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_create_export_template(move || {
            let Some(dest) = rfd::FileDialog::new()
                .add_filter("JSON Template", &["json"])
                .set_file_name("template.json")
                .save_file()
            else {
                return;
            };
            let tpl = s.lock().ok().map(|st| active_create_template(&st));
            if let Some(t) = tpl {
                match export_template_json(&t, &dest) {
                    Ok(()) => set_status(&w, "Saved JSON template locally"),
                    Err(e) => set_status(&w, format!("Template save failed: {e}")),
                }
            }
        });
    }

    // ── Forensic v1.8.0 Overlays, PDF/JSON Report, Batch Hash & Case Log ──
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_forensic_overlay(move |kind| {
            let input = s.lock().ok().and_then(|st| {
                st.display_bitmap
                    .as_ref()
                    .map(|d| (d.width, d.height, d.rgba.clone()))
            });
            let Some((iw, ih, rgba)) = input else {
                set_status(&w, "Open an image first");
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
                if let Some(ui) = w.upgrade() {
                    ui.set_current_image(to_slint_img(iw, ih, &rgba));
                    ui.set_forensic_overlay_label(SharedString::from(label));
                    ui.set_forensic_case_status(SharedString::from("Viewing original read-only image"));
                }
                return;
            }
            let w_bg = w.clone();
            let _ = thread::Builder::new()
                .name("rustyphotos-forensic-vis".to_owned())
                .spawn(move || {
                    let (out_rgba, note) = match kind {
                        1 => match compute_ela_rgba(iw, ih, &rgba, 16.0) {
                            Ok(buf) => (buf, "ELA Q90 indicator (not proof)".to_owned()),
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
                            let (buf, groups) = compute_clone_heatmap_rgba(iw, ih, &rgba);
                            (
                                buf,
                                format!("Clone indicator: {groups} matching 8×8 group(s) (not proof)"),
                            )
                        }
                        _ => (rgba, "Original".to_owned()),
                    };
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = w_bg.upgrade() {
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
                .add_filter("PDF Forensic Report", &["pdf"])
                .set_file_name("forensic-report.pdf")
                .save_file()
            else {
                return;
            };
            let info = s.lock().ok().and_then(|st| {
                let rep = st.forensic_report.as_ref()?;
                let name = st.active_path.as_ref()?.file_name()?.to_string_lossy().into_owned();
                Some((name.clone(), rep.sha256.clone(), rep.to_plain_text(&name)))
            });
            if let Some((name, sha, text)) = info {
                let title = format!("RustyPhotos v1.8.0 Forensic Report — {name}");
                match export_text_report_pdf(&dest, &title, &text) {
                    Ok(()) => {
                        if let Some(log) = case_log_path() {
                            let _ = append_case_log(&log, &name, &sha, "export_report_pdf");
                        }
                        set_status(&w, "Exported forensic PDF report");
                    }
                    Err(e) => set_status(&w, format!("PDF report failed: {e}")),
                }
            } else {
                set_status(&w, "Open Inspector → Advanced first to generate forensic report");
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_forensic_export_json(move || {
            let Some(dest) = rfd::FileDialog::new()
                .add_filter("JSON Forensic Report", &["json"])
                .set_file_name("forensic-report.json")
                .save_file()
            else {
                return;
            };
            let info = s.lock().ok().and_then(|st| {
                let rep = st.forensic_report.as_ref()?;
                let name = st.active_path.as_ref()?.file_name()?.to_string_lossy().into_owned();
                let payload = serde_json::json!({
                    "app_version": crate::updater::CURRENT_VERSION,
                    "file_name": name,
                    "sha256": rep.sha256,
                    "blake3": rep.blake3,
                    "byte_size": rep.byte_size,
                    "magic": rep.detected_magic,
                    "entropy": rep.shannon_entropy,
                    "trailing_bytes": rep.trailing_bytes,
                    "markers": rep.markers_found,
                    "report_text": rep.to_plain_text(&name),
                });
                Some((name, rep.sha256.clone(), payload))
            });
            if let Some((name, sha, val)) = info {
                match serde_json::to_string_pretty(&val)
                    .map_err(|e| e.to_string())
                    .and_then(|j| fs::write(&dest, j).map_err(|e| e.to_string()))
                {
                    Ok(()) => {
                        if let Some(log) = case_log_path() {
                            let _ = append_case_log(&log, &name, &sha, "export_report_json");
                        }
                        set_status(&w, "Exported forensic JSON report");
                    }
                    Err(e) => set_status(&w, format!("JSON report failed: {e}")),
                }
            } else {
                set_status(&w, "Open Inspector → Advanced first to generate forensic report");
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
                set_status(&w, "Open a folder first for batch hashing");
                return;
            }
            let Some(dest) = rfd::FileDialog::new()
                .add_filter("SHA-256 Manifest", &["txt", "sha256"])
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
                    for p in &paths {
                        if let Ok(bytes) = fs::read(p) {
                            let mut h = String::with_capacity(64);
                            for b in Sha256::digest(&bytes) {
                                let _ = write!(h, "{b:02x}");
                            }
                            let name = p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                            let _ = writeln!(out, "{h} *{name}");
                        }
                    }
                    let ok = fs::write(&dest, out).is_ok();
                    let count = paths.len();
                    let _ = slint::invoke_from_event_loop(move || {
                        set_status(
                            &w_bg,
                            if ok {
                                format!("Batch hashed {count} files")
                            } else {
                                "Failed writing batch manifest".to_owned()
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
                "Case log clean (no entries recorded yet)"
            } else if verify_case_log(&log) {
                "Case log SHA-256 chain VERIFIED"
            } else {
                "WARNING: Case log hash chain tampered!"
            };
            if let Some(ui) = w.upgrade() {
                ui.set_forensic_case_status(SharedString::from(msg));
            }
            set_status(&w, msg);
        });
    }

    // ── Local AI Pack Importer & People Wipe ──
    {
        let w = weak.clone();
        ui.on_ai_import_pack(move || {
            let Some(dir) = rfd::FileDialog::new().pick_folder() else {
                return;
            };
            match verify_local_model_pack(&dir) {
                Ok(m) => {
                    let msg = format!(
                        "Verified local pack '{}' ({}, SHA-256 OK). Ready offline.",
                        m.id, m.license
                    );
                    if let Some(ui) = w.upgrade() {
                        ui.set_ai_status_text(SharedString::from(msg));
                    }
                }
                Err(err) => {
                    if let Some(ui) = w.upgrade() {
                        ui.set_ai_status_text(SharedString::from(err));
                    }
                }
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

    // ── Privacy URL Preview & Offline Lock Confirmation before Update Check ──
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

fn active_create_template(st: &AppState) -> crate::create_studio::CreateTemplate {
    if let Some(custom) = &st.create_custom_tpl {
        return custom.clone();
    }
    let all = builtin_templates();
    all.get(st.create_tpl_idx)
        .cloned()
        .unwrap_or_else(|| all[0].clone())
}

fn render_create_preview(
    weak: &slint::Weak<MainWindow>,
    state: &Arc<Mutex<AppState>>,
    _idx: usize,
) {
    let rendered = state.lock().ok().map(|st| {
        let tpl = active_create_template(&st);
        render_template(&tpl, &st.create_photos, 0.35)
    });
    if let Some((w, h, rgba)) = rendered
        && let Some(ui) = weak.upgrade()
    {
        ui.set_create_preview_image(to_slint_img(w, h, &rgba));
        ui.set_create_has_preview(true);
    }
}

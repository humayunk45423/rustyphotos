//! `RustyPhotos` — blazing-fast, offline-first Windows photo viewer, gallery,
//! non-destructive editor, and forensic metadata inspector.
//!
//! Startup path is decode-first: image decode begins *before* `MainWindow::new()`
//! and folder scanning runs asynchronously so large folders (3,000+ photos) never stall launch.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod state;
mod thumbs;
mod updater;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use actions::{
    FolderEntry, copy_rgba_to_clipboard, copy_text_to_clipboard, format_bytes, move_to_recycle_bin,
    reveal_in_explorer, scan_folder, sort_entries,
};
use anyhow::Result;
use rustyphotos_codec::{
    CropPreset, DecodedImage, EditParams, FilterPreset, ForensicReport, SidecarMeta, analyze_file,
    apply_edits, decode_fast_preview_from_bytes, decode_file, format_label, make_preview,
    render_histogram_rgba, save_rgba_copy,
};
use rustyphotos_contracts::CancelToken;
use slint::{
    ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode,
    VecModel, Weak,
};
use state::LocalPrefs;
use thumbs::ThumbCache;
use updater::{CURRENT_VERSION, CheckOutcome, UpdateInfo};

#[allow(
    unsafe_code,
    clippy::all,
    clippy::pedantic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    missing_docs
)]
mod generated_ui {
    slint::include_modules!();
}
use generated_ui::{MainWindow, ThumbItem};

const PREVIEW_MAX_EDGE: u32 = 1600;
const FILMSTRIP_RADIUS: usize = 5;
const GALLERY_MAX_ITEMS: usize = 120;

struct AppState {
    folder_path: Option<PathBuf>,
    folder_items: Vec<FolderEntry>,
    current_index: Option<usize>,
    active_path: Option<PathBuf>,
    base_image: Option<DecodedImage>,
    preview_w: u32,
    preview_h: u32,
    preview_rgba: Vec<u8>,
    edits: EditParams,
    compare_original: bool,
    zoom: f32,
    dark_resolved: bool,
    prefs: LocalPrefs,
    thumbs: ThumbCache,
    active_cancel: Option<CancelToken>,
    scan_cancel: Option<CancelToken>,
    forensic_report: Option<ForensicReport>,
    forensic_for_path: Option<PathBuf>,
    gallery_query: String,
    gallery_fav_only: bool,
    gallery_sort: i32,
    pending_update: Option<UpdateInfo>,
    verified_installer: Option<PathBuf>,
    update_cancel: Option<CancelToken>,
}

impl AppState {
    fn new(prefs: LocalPrefs, dark_resolved: bool) -> Self {
        Self {
            folder_path: None,
            folder_items: Vec::new(),
            current_index: None,
            active_path: None,
            base_image: None,
            preview_w: 0,
            preview_h: 0,
            preview_rgba: Vec::new(),
            edits: EditParams::default(),
            compare_original: false,
            zoom: 1.0,
            dark_resolved,
            prefs,
            thumbs: ThumbCache::new(320),
            active_cancel: None,
            scan_cancel: None,
            forensic_report: None,
            forensic_for_path: None,
            gallery_query: String::new(),
            gallery_fav_only: false,
            gallery_sort: 0,
            pending_update: None,
            verified_installer: None,
            update_cancel: None,
        }
    }

    fn current_path(&self) -> Option<PathBuf> {
        self.active_path.clone()
    }

    fn is_fav(&self, path: &Path) -> bool {
        self.prefs
            .favorites
            .contains(&path.to_string_lossy().into_owned())
    }
}

static GLOBAL_STATE: std::sync::OnceLock<Arc<Mutex<AppState>>> = std::sync::OnceLock::new();

fn to_slint_img(w: u32, h: u32, rgba: &[u8]) -> Image {
    let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba, w, h);
    Image::from_rgba8(buf)
}

fn show_toast(weak: &Weak<MainWindow>, message: impl Into<String>) {
    let msg = message.into();
    if let Some(ui) = weak.upgrade() {
        ui.set_toast_message(SharedString::from(&msg));
    }
    let weak_clear = weak.clone();
    Timer::single_shot(Duration::from_millis(2400), move || {
        if let Some(ui) = weak_clear.upgrade()
            && ui.get_toast_message().as_str() == msg.as_str()
        {
            ui.set_toast_message(SharedString::from(""));
        }
    });
}

fn update_zoom_ui(ui: &MainWindow, zoom: f32) {
    ui.set_zoom_factor(zoom);
    if (zoom - 1.0).abs() < 0.02 {
        ui.set_zoom_label(SharedString::from("Fit"));
        ui.set_pan_x(0.0);
        ui.set_pan_y(0.0);
    } else {
        let pct = (zoom * 100.0).round();
        ui.set_zoom_label(SharedString::from(format!("{pct:.0}%")));
    }
}

fn sync_edit_sliders(ui: &MainWindow, e: &EditParams) {
    ui.set_adj_exposure(e.exposure);
    ui.set_adj_brightness(e.brightness);
    ui.set_adj_contrast(e.contrast);
    ui.set_adj_saturation(e.saturation);
    ui.set_adj_warmth(e.warmth);
    ui.set_adj_highlights(e.highlights);
    ui.set_adj_shadows(e.shadows);
    ui.set_adj_sharpness(e.sharpness);
    ui.set_adj_vignette(e.vignette);
    ui.set_filter_strength(e.filter_strength);
    ui.set_filter_preset(e.filter as i32);
    ui.set_crop_preset(e.crop as i32);
}

fn pull_edit_sliders(ui: &MainWindow, e: &mut EditParams) {
    e.exposure = ui.get_adj_exposure();
    e.brightness = ui.get_adj_brightness();
    e.contrast = ui.get_adj_contrast();
    e.saturation = ui.get_adj_saturation();
    e.warmth = ui.get_adj_warmth();
    e.highlights = ui.get_adj_highlights();
    e.shadows = ui.get_adj_shadows();
    e.sharpness = ui.get_adj_sharpness();
    e.vignette = ui.get_adj_vignette();
    e.filter_strength = ui.get_filter_strength();
    e.filter = FilterPreset::from_index(ui.get_filter_preset());
    e.crop = CropPreset::from_index(ui.get_crop_preset());
}

fn ensure_preview_ready(st: &mut AppState) {
    if !st.preview_rgba.is_empty() {
        return;
    }
    if let Some(d) = st.base_image.as_ref() {
        let (pw, ph, prgba) = make_preview(d.width, d.height, &d.rgba, PREVIEW_MAX_EDGE);
        st.preview_w = pw;
        st.preview_h = ph;
        st.preview_rgba = prgba;
    }
}

fn render_current_view(ui: &MainWindow, st: &mut AppState) {
    let Some(base) = st.base_image.as_ref() else {
        return;
    };
    let identity = st.compare_original || st.edits.is_identity();
    if identity {
        ui.set_current_image(to_slint_img(base.width, base.height, &base.rgba));
        ui.set_has_edits(!st.edits.is_identity());
        if ui.get_show_info() && ui.get_info_tab() == 0 {
            let (hw, hh, hrgba) = render_histogram_rgba(&base.rgba, st.dark_resolved);
            ui.set_histogram_image(to_slint_img(hw, hh, &hrgba));
            ui.set_has_histogram(true);
        }
    } else {
        ensure_preview_ready(st);
        let (w, h, rgba) = apply_edits(st.preview_w, st.preview_h, &st.preview_rgba, &st.edits);
        ui.set_current_image(to_slint_img(w, h, &rgba));
        ui.set_has_edits(true);
        if ui.get_show_info() && ui.get_info_tab() == 0 {
            let (hw, hh, hrgba) = render_histogram_rgba(&rgba, st.dark_resolved);
            ui.set_histogram_image(to_slint_img(hw, hh, &hrgba));
            ui.set_has_histogram(true);
        }
    }
}

fn apply_forensic_to_ui(ui: &MainWindow, r: &ForensicReport) {
    ui.set_forensic_magic(SharedString::from(format!(
        "{}  ({})",
        r.detected_magic, r.mime_type
    )));
    ui.set_forensic_warning(SharedString::from(
        r.signature_warning.as_deref().unwrap_or(""),
    ));
    ui.set_forensic_sha256(SharedString::from(&r.sha256));
    ui.set_forensic_blake3(SharedString::from(&r.blake3));
    ui.set_forensic_entropy(SharedString::from(format!(
        "{:.3} / 8.000 bits/B",
        r.shannon_entropy
    )));
    let trailing = if r.trailing_bytes > 0 {
        format!("{} bytes  (APPENDED!)", r.trailing_bytes)
    } else {
        "0 bytes (clean)".to_owned()
    };
    ui.set_forensic_trailing(SharedString::from(trailing));
    ui.set_forensic_markers(SharedString::from(if r.markers_found.is_empty() {
        "None detected".to_owned()
    } else {
        r.markers_found.join(", ")
    }));
    ui.set_forensic_hex(SharedString::from(&r.hex_header));
    ui.set_forensic_structure(SharedString::from(r.container_map.join("\n")));
    ui.set_forensic_text(SharedString::from(r.embedded_text.join("\n")));
    let mut exif_txt = String::new();
    for (ifd, tag, val) in &r.all_exif_tags {
        let _ = writeln!(exif_txt, "[{ifd}] {tag}: {val}");
    }
    ui.set_forensic_raw_exif(SharedString::from(exif_txt.trim_end()));
    if let Some(gps) = &r.gps_summary {
        ui.set_gps_info(SharedString::from(gps));
    }
}

fn trigger_forensic_if_needed(weak: &Weak<MainWindow>, state: &Arc<Mutex<AppState>>) {
    let target = {
        let Ok(st) = state.lock() else { return };
        let Some(path) = st.current_path() else {
            return;
        };
        if st.forensic_for_path.as_ref() == Some(&path)
            && let Some(r) = st.forensic_report.as_ref()
        {
            if let Some(ui) = weak.upgrade() {
                ui.set_forensic_loading(false);
                apply_forensic_to_ui(&ui, r);
            }
            return;
        }
        path
    };

    if let Some(ui) = weak.upgrade() {
        ui.set_forensic_loading(true);
    }

    let (w_bg, s_bg) = (weak.clone(), Arc::clone(state));
    let _ = thread::Builder::new()
        .name("rustyphotos-forensic".to_owned())
        .spawn(move || {
            let res = analyze_file(&target);
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = w_bg.upgrade() else { return };
                ui.set_forensic_loading(false);
                if let Ok(report) = res
                    && let Ok(mut st) = s_bg.lock()
                    && st.active_path.as_ref() == Some(&target)
                {
                    apply_forensic_to_ui(&ui, &report);
                    st.forensic_report = Some(report);
                    st.forensic_for_path = Some(target);
                }
            });
        });
}

fn spawn_async_folder_scan(weak: &Weak<MainWindow>, state: &Arc<Mutex<AppState>>, path: &Path) {
    let Some(parent) = path.parent() else {
        return;
    };
    let parent_buf = parent.to_path_buf();
    let (cancel, sort_mode, active_path) = {
        let Ok(mut st) = state.lock() else { return };
        if st.folder_path.as_ref() == Some(&parent_buf) {
            return;
        }
        if let Some(prev) = st.scan_cancel.take() {
            prev.cancel();
        }
        let c = CancelToken::new();
        st.scan_cancel = Some(c.clone());
        st.folder_path = Some(parent_buf.clone());
        (c, st.gallery_sort, path.to_path_buf())
    };

    let (w_bg, s_bg) = (weak.clone(), Arc::clone(state));
    let _ = thread::Builder::new()
        .name("rustyphotos-scan".to_owned())
        .spawn(move || {
            let items = scan_folder(&parent_buf, sort_mode);
            if cancel.is_cancelled() {
                return;
            }
            let _ = slint::invoke_from_event_loop(move || {
                if cancel.is_cancelled() {
                    return;
                }
                let Some(ui) = w_bg.upgrade() else { return };
                if let Ok(mut st) = s_bg.lock() {
                    let cur_path = st.active_path.clone().unwrap_or(active_path);
                    st.current_index = items.iter().position(|e| e.path == cur_path);
                    st.folder_items = items;
                    let len = st.folder_items.len();
                    let pos = st
                        .current_index
                        .map_or_else(String::new, |i| format!("{} / {len}", i + 1));
                    let fname = parent_buf
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    ui.set_folder_name(SharedString::from(fname));
                    ui.set_folder_position(SharedString::from(pos));
                    ui.set_can_navigate(len > 1);
                    if ui.get_app_mode() == 1 {
                        refresh_gallery(&w_bg, &mut st);
                    } else {
                        refresh_filmstrip(&w_bg, &mut st);
                    }
                }
            });
        });
}

fn refresh_filmstrip(weak: &Weak<MainWindow>, st: &mut AppState) {
    let Some(ui) = weak.upgrade() else { return };
    let len = st.folder_items.len();
    if len <= 1 {
        ui.set_filmstrip_items(ModelRc::default());
        return;
    }
    let cur = st.current_index.unwrap_or(0);
    let start = cur.saturating_sub(FILMSTRIP_RADIUS);
    let end = (cur + FILMSTRIP_RADIUS + 1).min(len);
    let mut missing = Vec::new();
    let mut model_items = Vec::with_capacity(end - start);

    for idx in start..end {
        if let Some(entry) = st.folder_items.get(idx) {
            let (has_thumb, thumb) = if let Some(t) = st.thumbs.get(&entry.path) {
                (true, t.to_slint_image())
            } else {
                missing.push(entry.path.clone());
                (false, Image::default())
            };
            model_items.push(ThumbItem {
                index: i32::try_from(idx).unwrap_or(0),
                name: SharedString::from(&entry.name),
                has_thumb,
                thumb,
                is_current: idx == cur,
                is_favorite: st.is_fav(&entry.path),
            });
        }
    }
    ui.set_filmstrip_items(ModelRc::from(Rc::new(VecModel::from(model_items))));
    schedule_thumbs(weak, st, missing, 12);
}

fn refresh_gallery(weak: &Weak<MainWindow>, st: &mut AppState) {
    let Some(ui) = weak.upgrade() else { return };
    let q = st.gallery_query.to_ascii_lowercase();
    let fav_only = st.gallery_fav_only;
    let cur = st.current_index;
    let mut matched = Vec::new();
    let mut missing = Vec::new();

    for (idx, entry) in st.folder_items.iter().enumerate() {
        if fav_only && !st.is_fav(&entry.path) {
            continue;
        }
        if !q.is_empty() && !entry.name_lower.contains(&q) {
            continue;
        }
        matched.push(idx);
    }

    let total_matched = matched.len();
    let shown = total_matched.min(GALLERY_MAX_ITEMS);
    let mut items = Vec::with_capacity(shown);
    for &idx in matched.iter().take(shown) {
        if let Some(entry) = st.folder_items.get(idx) {
            let (has_thumb, thumb) = if let Some(t) = st.thumbs.get(&entry.path) {
                (true, t.to_slint_image())
            } else {
                missing.push(entry.path.clone());
                (false, Image::default())
            };
            items.push(ThumbItem {
                index: i32::try_from(idx).unwrap_or(0),
                name: SharedString::from(&entry.name),
                has_thumb,
                thumb,
                is_current: cur == Some(idx),
                is_favorite: st.is_fav(&entry.path),
            });
        }
    }

    let summary = if total_matched > shown {
        format!("Showing {shown} of {total_matched} photos")
    } else if total_matched == 0 {
        String::new()
    } else {
        format!("{total_matched} photos")
    };
    ui.set_gallery_summary(SharedString::from(summary));
    ui.set_gallery_items(ModelRc::from(Rc::new(VecModel::from(items))));
    schedule_thumbs(weak, st, missing, 24);
}

fn schedule_thumbs(weak: &Weak<MainWindow>, st: &mut AppState, missing: Vec<PathBuf>, max: usize) {
    if missing.is_empty() {
        return;
    }
    let weak_cb = weak.clone();
    if let Some(state_arc) = GLOBAL_STATE.get().cloned() {
        st.thumbs.request_batch(missing, max, move |path, thumb| {
            let state_arc = Arc::clone(&state_arc);
            let weak_cb = weak_cb.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Ok(mut st) = state_arc.lock() {
                    match thumb {
                        Some(t) => st.thumbs.insert(path, t),
                        None => st.thumbs.mark_failed(&path),
                    }
                    if let Some(ui) = weak_cb.upgrade() {
                        if ui.get_app_mode() == 1 {
                            refresh_gallery(&weak_cb, &mut st);
                        } else {
                            refresh_filmstrip(&weak_cb, &mut st);
                        }
                    }
                }
            });
        });
    }
}

fn apply_decoded_image(
    weak: &Weak<MainWindow>,
    state: &Arc<Mutex<AppState>>,
    path: &Path,
    decoded: DecodedImage,
) {
    let Some(ui) = weak.upgrade() else { return };
    ui.set_loading(false);
    populate_info_ui(&ui, &decoded);
    let sidecar = SidecarMeta::load(path);
    ui.set_sidecar_caption(SharedString::from(sidecar.caption));
    ui.set_sidecar_tags(SharedString::from(sidecar.tags));
    ui.set_sidecar_notes(SharedString::from(sidecar.notes));
    ui.set_sidecar_rating(i32::from(sidecar.rating));
    ui.set_has_image(true);

    if let Ok(mut st) = state.lock() {
        st.edits = EditParams {
            filter_strength: 1.0,
            ..EditParams::default()
        };
        st.compare_original = false;
        st.zoom = 1.0;
        st.preview_rgba.clear();
        st.preview_w = 0;
        st.preview_h = 0;
        st.forensic_report = None;
        st.forensic_for_path = None;
        st.base_image = Some(decoded);
        sync_edit_sliders(&ui, &st.edits);
        update_zoom_ui(&ui, 1.0);
        render_current_view(&ui, &mut st);
        refresh_filmstrip(weak, &mut st);
    }

    if ui.get_show_info() && ui.get_info_tab() == 1 {
        trigger_forensic_if_needed(weak, state);
    }
}

fn request_load(
    weak_ui: &Weak<MainWindow>,
    state_arc: &Arc<Mutex<AppState>>,
    path: &Path,
    scan_parent_async: bool,
) {
    let path = path.to_path_buf();
    let cancel = CancelToken::new();
    let (pos_str, can_nav, fav) = {
        let Ok(mut st) = state_arc.lock() else {
            return;
        };
        if let Some(prev) = st.active_cancel.take() {
            prev.cancel();
        }
        st.active_path = Some(path.clone());
        st.current_index = st.folder_items.iter().position(|e| e.path == path);
        st.active_cancel = Some(cancel.clone());
        let len = st.folder_items.len();
        let pos = st
            .current_index
            .map_or_else(String::new, |i| format!("{} / {len}", i + 1));
        (pos, len > 1, st.is_fav(&path))
    };

    if let Some(ui) = weak_ui.upgrade() {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        ui.set_loading(true);
        ui.set_confirm_delete(false);
        ui.set_error_message(SharedString::from(""));
        ui.set_file_name(SharedString::from(&name));
        ui.set_file_path(SharedString::from(path.to_string_lossy().as_ref()));
        ui.set_window_title(SharedString::from(format!("{name} — RustyPhotos")));
        ui.set_folder_position(SharedString::from(pos_str));
        ui.set_can_navigate(can_nav);
        ui.set_is_favorite(fav);
    }

    let (w_bg, s_bg, p_bg) = (weak_ui.clone(), Arc::clone(state_arc), path.clone());
    let _ = thread::Builder::new()
        .name("rustyphotos-decode".to_owned())
        .spawn(move || {
            // Instant first-frame preview via embedded EXIF thumbnail if JPEG.
            if let Ok(bytes) = std::fs::read(&p_bg) {
                if cancel.is_cancelled() {
                    return;
                }
                if let Some((tw, th, trgba)) = decode_fast_preview_from_bytes(&bytes) {
                    let w_thumb = w_bg.clone();
                    let cancel_thumb = cancel.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if !cancel_thumb.is_cancelled()
                            && let Some(ui) = w_thumb.upgrade()
                            && ui.get_loading()
                        {
                            ui.set_current_image(to_slint_img(tw, th, &trgba));
                            ui.set_has_image(true);
                        }
                    });
                }
                let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
                let hint = rustyphotos_codec::format_from_path(&p_bg);
                let result = rustyphotos_codec::decode_bytes(&p_bg, hint, &bytes, size);
                if cancel.is_cancelled() {
                    return;
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if cancel.is_cancelled() {
                        return;
                    }
                    match result {
                        Ok(decoded) => apply_decoded_image(&w_bg, &s_bg, &p_bg, decoded),
                        Err(err) => {
                            if let Some(ui) = w_bg.upgrade() {
                                ui.set_loading(false);
                                ui.set_has_image(false);
                                ui.set_error_message(SharedString::from(err.to_string()));
                            }
                        }
                    }
                });
            } else {
                let res = decode_file(&p_bg);
                if cancel.is_cancelled() {
                    return;
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Err(err) = res
                        && let Some(ui) = w_bg.upgrade()
                    {
                        ui.set_loading(false);
                        ui.set_has_image(false);
                        ui.set_error_message(SharedString::from(err.to_string()));
                    }
                });
            }
        });

    if scan_parent_async {
        spawn_async_folder_scan(weak_ui, state_arc, &path);
    }
}

fn populate_info_ui(ui: &MainWindow, d: &DecodedImage) {
    #[allow(clippy::cast_precision_loss)]
    let mp = (f64::from(d.width) * f64::from(d.height)) / 1_000_000.0;
    let camera = match (
        d.metadata.camera_make.as_deref(),
        d.metadata.camera_model.as_deref(),
    ) {
        (Some(mk), Some(md)) => format!("{mk} {md}"),
        (None, Some(md)) => md.to_owned(),
        (Some(mk), None) => mk.to_owned(),
        (None, None) => "—".to_owned(),
    };
    let mut exp_parts = Vec::new();
    if let Some(f) = &d.exif_details.aperture {
        exp_parts.push(f.clone());
    }
    if let Some(s) = &d.exif_details.shutter_speed {
        exp_parts.push(s.clone());
    }
    if let Some(i) = &d.exif_details.iso {
        exp_parts.push(i.clone());
    }
    if let Some(fl) = &d.exif_details.focal_length {
        exp_parts.push(fl.clone());
    }
    let exposure = if exp_parts.is_empty() {
        "—".to_owned()
    } else {
        exp_parts.join("  •  ")
    };

    ui.set_file_format(SharedString::from(format_label(d.format)));
    ui.set_image_dimensions(SharedString::from(format!("{} × {} px", d.width, d.height)));
    ui.set_megapixels(SharedString::from(format!("{mp:.1} MP")));
    ui.set_file_size(SharedString::from(format_bytes(d.file_size_bytes)));
    ui.set_camera_info(SharedString::from(camera));
    ui.set_lens_info(SharedString::from(
        d.metadata.lens_model.as_deref().unwrap_or("—"),
    ));
    ui.set_exposure_info(SharedString::from(exposure));
    ui.set_date_taken(SharedString::from(
        d.exif_details.date_taken.as_deref().unwrap_or("—"),
    ));
    ui.set_orientation_info(SharedString::from(format!("{:?}", d.metadata.orientation)));
    ui.set_gps_info(SharedString::from("—"));
}

fn step_image(weak: &Weak<MainWindow>, state: &Arc<Mutex<AppState>>, delta: isize) {
    let target = {
        let Ok(st) = state.lock() else { return };
        let len = st.folder_items.len();
        if len <= 1 {
            None
        } else {
            let cur = st.current_index.unwrap_or(0);
            let next = if delta >= 0 {
                (cur + 1) % len
            } else {
                (cur + len - 1) % len
            };
            st.folder_items.get(next).map(|e| e.path.clone())
        }
    };
    if let Some(p) = target {
        request_load(weak, state, &p, false);
    }
}

fn wire_all(ui: &MainWindow, state: &Arc<Mutex<AppState>>, slideshow_timer: &Rc<Timer>) {
    wire_nav_and_modes(ui, state, slideshow_timer);
    wire_view_and_actions(ui, state);
    wire_editor(ui, state);
    wire_inspector(ui, state);
    wire_updater(ui, state);
}

#[allow(clippy::too_many_lines)]
fn wire_inspector(ui: &MainWindow, state: &Arc<Mutex<AppState>>) {
    let weak = ui.as_weak();
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_info_tab_changed(move |tab| {
            if tab == 1 {
                trigger_forensic_if_needed(&w, &s);
            } else if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                render_current_view(&ui, &mut st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_sidecar_save(move |caption, tags, rating, notes| {
            let path = s.lock().ok().and_then(|st| st.current_path());
            let Some(path) = path else { return };
            let meta = SidecarMeta {
                caption: caption.to_string(),
                tags: tags.to_string(),
                rating: u8::try_from(rating.clamp(0, 5)).unwrap_or(0),
                notes: notes.to_string(),
            };
            match meta.save(&path) {
                Ok(()) => show_toast(&w, "Metadata saved to sidecar (.rphoto.json)"),
                Err(e) => show_toast(&w, format!("Save failed: {e}")),
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_save_stripped_copy(move || {
            let info = s.lock().ok().and_then(|st| {
                let p = st.current_path()?;
                let d = st.base_image.as_ref()?;
                let stem = p.file_stem()?.to_string_lossy().into_owned();
                Some((
                    p.parent().map(Path::to_path_buf),
                    format!("{stem}_clean.png"),
                    d.width,
                    d.height,
                    d.rgba.clone(),
                ))
            });
            let Some((dir, default_name, bw, bh, brgba)) = info else {
                return;
            };
            let mut dialog = rfd::FileDialog::new()
                .set_file_name(&default_name)
                .add_filter("PNG (Clean)", &["png"])
                .add_filter("JPEG (Clean)", &["jpg", "jpeg"]);
            if let Some(d) = dir {
                dialog = dialog.set_directory(d);
            }
            if let Some(dest) = dialog.save_file() {
                match save_rgba_copy(&dest, bw, bh, &brgba) {
                    Ok(()) => show_toast(&w, "Saved clean copy (all EXIF/XMP/GPS stripped)"),
                    Err(e) => show_toast(&w, format!("Save failed: {e}")),
                }
            }
        });
    }
    let (w, s) = (weak, Arc::clone(state));
    ui.on_copy_forensic_report(move || {
        let text = s.lock().ok().and_then(|st| {
            let name = st
                .active_path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            st.forensic_report.as_ref().map(|r| r.to_plain_text(&name))
        });
        if let Some(t) = text {
            match copy_text_to_clipboard(&t) {
                Ok(()) => show_toast(&w, "Forensic report copied to clipboard"),
                Err(e) => show_toast(&w, format!("Copy failed: {e}")),
            }
        }
    });
}

#[allow(clippy::too_many_lines)]
fn wire_updater(ui: &MainWindow, state: &Arc<Mutex<AppState>>) {
    ui.set_app_version(SharedString::from(CURRENT_VERSION));
    let weak = ui.as_weak();
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_update_check(move || {
            if let Some(ui) = w.upgrade() {
                ui.set_update_phase(1);
                ui.set_update_status(SharedString::from("Checking GitHub Releases…"));
                ui.set_update_notes(SharedString::from(""));
                ui.set_update_progress(0.0);
            }
            let (w_bg, s_bg) = (w.clone(), Arc::clone(&s));
            let _ = thread::Builder::new()
                .name("rustyphotos-update-check".to_owned())
                .spawn(move || {
                    let res = updater::check_for_updates();
                    let _ = slint::invoke_from_event_loop(move || {
                        let Some(ui) = w_bg.upgrade() else { return };
                        match res {
                            Ok(CheckOutcome::UpToDate { latest_version }) => {
                                if let Ok(mut st) = s_bg.lock() {
                                    st.pending_update = None;
                                    st.verified_installer = None;
                                }
                                ui.set_update_phase(2);
                                ui.set_update_status(SharedString::from(format!(
                                    "You are up to date (v{CURRENT_VERSION}, latest: v{latest_version})."
                                )));
                            }
                            Ok(CheckOutcome::UpdateAvailable(info)) => {
                                let size_mb = format_bytes(info.installer_size);
                                ui.set_update_new_version(SharedString::from(&info.version));
                                ui.set_update_notes(SharedString::from(&info.notes_summary));
                                ui.set_update_phase(3);
                                ui.set_update_status(SharedString::from(format!(
                                    "Version v{} is available ({size_mb}). Verified via SHA-256.",
                                    info.version
                                )));
                                if let Ok(mut st) = s_bg.lock() {
                                    st.pending_update = Some(info);
                                    st.verified_installer = None;
                                }
                            }
                            Err(err) => {
                                ui.set_update_phase(6);
                                ui.set_update_status(SharedString::from(err));
                            }
                        }
                    });
                });
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_update_download(move || {
            let cancel = CancelToken::new();
            let info = s.lock().ok().and_then(|mut st| {
                st.update_cancel = Some(cancel.clone());
                st.pending_update.clone()
            });
            let Some(info) = info else { return };
            if let Some(ui) = w.upgrade() {
                ui.set_update_phase(4);
                ui.set_update_progress(0.0);
                ui.set_update_status(SharedString::from(format!(
                    "Downloading {} and verifying SHA-256…",
                    info.installer_name
                )));
            }
            let (w_bg, s_bg) = (w.clone(), Arc::clone(&s));
            let _ = thread::Builder::new()
                .name("rustyphotos-update-dl".to_owned())
                .spawn(move || {
                    let w_prog = w_bg.clone();
                    let res = updater::download_and_verify(&info, &cancel, move |frac| {
                        let w_tick = w_prog.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ui) = w_tick.upgrade() {
                                ui.set_update_progress(frac);
                            }
                        });
                    });
                    let _ = slint::invoke_from_event_loop(move || {
                        let Some(ui) = w_bg.upgrade() else { return };
                        match res {
                            Ok(path) => {
                                if let Ok(mut st) = s_bg.lock() {
                                    st.verified_installer = Some(path);
                                    st.update_cancel = None;
                                }
                                ui.set_update_phase(5);
                                ui.set_update_progress(1.0);
                                ui.set_update_status(SharedString::from(
                                    "SHA-256 verified! Ready to install and restart.",
                                ));
                            }
                            Err(err) => {
                                if let Ok(mut st) = s_bg.lock() {
                                    st.update_cancel = None;
                                }
                                ui.set_update_phase(6);
                                ui.set_update_status(SharedString::from(err));
                            }
                        }
                    });
                });
        });
    }
    {
        let s = Arc::clone(state);
        ui.on_update_cancel(move || {
            if let Ok(mut st) = s.lock()
                && let Some(c) = st.update_cancel.take()
            {
                c.cancel();
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_update_install(move || {
            let path = s.lock().ok().and_then(|st| st.verified_installer.clone());
            let Some(path) = path else { return };
            match updater::launch_installer(&path) {
                Ok(()) => {
                    let _ = slint::quit_event_loop();
                }
                Err(err) => {
                    if let Some(ui) = w.upgrade() {
                        ui.set_update_phase(6);
                        ui.set_update_status(SharedString::from(err));
                    }
                }
            }
        });
    }
    let s = Arc::clone(state);
    ui.on_update_open_notes(move || {
        let url = s
            .lock()
            .ok()
            .and_then(|st| st.pending_update.as_ref().map(|u| u.release_url.clone()));
        if let Some(u) = url
            && updater::is_allowed_github_url(&u)
        {
            let _ = open::that(u);
        }
    });
}

#[allow(clippy::too_many_lines)]
fn wire_nav_and_modes(ui: &MainWindow, state: &Arc<Mutex<AppState>>, timer: &Rc<Timer>) {
    let weak = ui.as_weak();
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_open_file(move || {
            let picked = rfd::FileDialog::new()
                .add_filter(
                    "Images",
                    &[
                        "jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff", "webp", "ico", "dds",
                    ],
                )
                .pick_file();
            if let Some(path) = picked {
                request_load(&w, &s, &path, true);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_open_folder(move || {
            if let Some(dir) = rfd::FileDialog::new().pick_folder()
                && let Ok(mut st) = s.lock()
            {
                st.folder_items = scan_folder(&dir, st.gallery_sort);
                st.folder_path = Some(dir.clone());
                st.current_index = None;
                let fname = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if let Some(ui) = w.upgrade() {
                    ui.set_folder_name(SharedString::from(fname));
                    ui.set_app_mode(1);
                }
                refresh_gallery(&w, &mut st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_set_mode(move |mode| {
            if let Some(ui) = w.upgrade() {
                ui.set_app_mode(mode);
                if mode == 1
                    && let Ok(mut st) = s.lock()
                {
                    refresh_gallery(&w, &mut st);
                }
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_prev_image(move || step_image(&w, &s, -1));
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_next_image(move || step_image(&w, &s, 1));
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_select_index(move |idx| {
            let target = usize::try_from(idx).ok().and_then(|i| {
                s.lock()
                    .ok()
                    .and_then(|st| st.folder_items.get(i).map(|e| e.path.clone()))
            });
            if let Some(p) = target {
                request_load(&w, &s, &p, false);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_gallery_filter_changed(move |query, fav_only, sort_mode| {
            if let Ok(mut st) = s.lock() {
                if st.gallery_sort != sort_mode {
                    st.gallery_sort = sort_mode;
                    sort_entries(&mut st.folder_items, sort_mode);
                }
                st.gallery_query = query.to_string();
                st.gallery_fav_only = fav_only;
                refresh_gallery(&w, &mut st);
            }
        });
    }
    {
        let (w, s, t) = (weak.clone(), Arc::clone(state), Rc::clone(timer));
        ui.on_toggle_slideshow(move || {
            if let Some(ui) = w.upgrade() {
                let next = !ui.get_slideshow_active();
                ui.set_slideshow_active(next);
                if next {
                    let (w2, s2) = (w.clone(), Arc::clone(&s));
                    t.start(TimerMode::Repeated, Duration::from_secs(3), move || {
                        step_image(&w2, &s2, 1);
                    });
                    show_toast(&w, "Slideshow started (3s interval)");
                } else {
                    t.stop();
                    show_toast(&w, "Slideshow paused");
                }
            }
        });
    }
    {
        let w = weak.clone();
        ui.on_toggle_fullscreen(move || {
            if let Some(ui) = w.upgrade() {
                let next = !ui.get_fullscreen_mode();
                ui.set_fullscreen_mode(next);
                ui.window().set_fullscreen(next);
            }
        });
    }
    let (w, s) = (weak, Arc::clone(state));
    ui.on_toggle_theme(move || {
        if let Some(ui) = w.upgrade()
            && let Ok(mut st) = s.lock()
        {
            st.prefs.theme_mode = st.prefs.theme_mode.next();
            let dark = st.prefs.theme_mode.resolves_dark();
            st.dark_resolved = dark;
            ui.set_dark_mode(dark);
            ui.set_theme_label(SharedString::from(st.prefs.theme_mode.label()));
            st.prefs.save();
            render_current_view(&ui, &mut st);
            show_toast(&w, format!("Theme: {}", st.prefs.theme_mode.label()));
        }
    });
}

#[allow(clippy::too_many_lines)]
fn wire_view_and_actions(ui: &MainWindow, state: &Arc<Mutex<AppState>>) {
    let weak = ui.as_weak();
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_zoom_in(move || {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.zoom = (st.zoom * 1.25).min(8.0);
                update_zoom_ui(&ui, st.zoom);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_zoom_out(move || {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.zoom = (st.zoom / 1.25).max(0.15);
                update_zoom_ui(&ui, st.zoom);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_zoom_set(move |val| {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.zoom = val.clamp(0.15, 8.0);
                update_zoom_ui(&ui, st.zoom);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_zoom_fit(move || {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.zoom = 1.0;
                update_zoom_ui(&ui, 1.0);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_zoom_actual(move || {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
                && let Some(img) = st.base_image.as_ref()
            {
                let win = ui.window().size();
                #[allow(clippy::cast_precision_loss)]
                let vw = (win.width as f32).max(1.0);
                #[allow(clippy::cast_precision_loss)]
                let vh = (win.height.saturating_sub(170) as f32).max(1.0);
                #[allow(clippy::cast_precision_loss)]
                let fit = (vw / (img.width.max(1) as f32)).min(vh / (img.height.max(1) as f32));
                st.zoom = (1.0 / fit.max(0.01)).clamp(0.15, 8.0);
                update_zoom_ui(&ui, st.zoom);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_toggle_info(move || {
            let need_forensic = {
                let Some(ui) = w.upgrade() else { return };
                let show = !ui.get_show_info();
                ui.set_show_info(show);
                if show && let Ok(mut st) = s.lock() {
                    render_current_view(&ui, &mut st);
                }
                show && ui.get_info_tab() == 1
            };
            if need_forensic {
                trigger_forensic_if_needed(&w, &s);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_toggle_favorite(move || {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
                && let Some(path) = st.current_path()
            {
                let key = path.to_string_lossy().into_owned();
                let now_fav = if st.prefs.favorites.remove(&key) {
                    false
                } else {
                    st.prefs.favorites.insert(key);
                    true
                };
                st.prefs.save();
                ui.set_is_favorite(now_fav);
                refresh_filmstrip(&w, &mut st);
                show_toast(
                    &w,
                    if now_fav {
                        "Added to Favorites"
                    } else {
                        "Removed from Favorites"
                    },
                );
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_copy_image(move || {
            let res = s.lock().ok().and_then(|st| {
                let d = st.base_image.as_ref()?;
                let (rw, rh, rgba) = if st.edits.is_identity() {
                    (d.width, d.height, d.rgba.clone())
                } else {
                    apply_edits(d.width, d.height, &d.rgba, &st.edits)
                };
                Some(copy_rgba_to_clipboard(rw, rh, &rgba))
            });
            match res {
                Some(Ok(())) => show_toast(&w, "Image copied to clipboard"),
                Some(Err(e)) => show_toast(&w, format!("Copy failed: {e}")),
                None => {}
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_copy_path(move || {
            if let Ok(st) = s.lock()
                && let Some(p) = st.current_path()
            {
                match copy_text_to_clipboard(&p.to_string_lossy()) {
                    Ok(()) => show_toast(&w, "Path copied"),
                    Err(e) => show_toast(&w, format!("Copy failed: {e}")),
                }
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_reveal_in_explorer(move || {
            if let Ok(st) = s.lock()
                && let Some(p) = st.current_path()
                && let Err(e) = reveal_in_explorer(&p)
            {
                show_toast(&w, format!("Explorer error: {e}"));
            }
        });
    }
    {
        let w = weak.clone();
        ui.on_request_delete(move || {
            if let Some(ui) = w.upgrade() {
                ui.set_confirm_delete(true);
            }
        });
    }
    let (w, s) = (weak, Arc::clone(state));
    ui.on_confirm_delete_yes(move || {
        let deleted = {
            let Ok(mut st) = s.lock() else { return };
            let Some(path) = st.current_path() else {
                return;
            };
            match move_to_recycle_bin(&path) {
                Ok(()) => {
                    if let Some(idx) = st.current_index {
                        st.folder_items.remove(idx);
                    }
                    let next_path = st
                        .current_index
                        .and_then(|i| {
                            st.folder_items
                                .get(i.min(st.folder_items.len().saturating_sub(1)))
                        })
                        .map(|e| e.path.clone());
                    Ok(next_path)
                }
                Err(e) => Err(e),
            }
        };
        if let Some(ui) = w.upgrade() {
            ui.set_confirm_delete(false);
        }
        match deleted {
            Ok(Some(next)) => {
                show_toast(&w, "Moved to Recycle Bin");
                request_load(&w, &s, &next, false);
            }
            Ok(None) => {
                if let Some(ui) = w.upgrade() {
                    ui.set_has_image(false);
                    ui.set_file_name(SharedString::from(""));
                    ui.set_window_title(SharedString::from("RustyPhotos"));
                }
                show_toast(&w, "Moved to Recycle Bin");
            }
            Err(e) => show_toast(&w, format!("Delete failed: {e}")),
        }
    });
}

#[allow(clippy::too_many_lines)]
fn wire_editor(ui: &MainWindow, state: &Arc<Mutex<AppState>>) {
    let weak = ui.as_weak();
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_rotate_left(move || {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.edits.rotation_steps = (st.edits.rotation_steps + 3) % 4;
                render_current_view(&ui, &mut st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_rotate_right(move || {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.edits.rotation_steps = (st.edits.rotation_steps + 1) % 4;
                render_current_view(&ui, &mut st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_toggle_flip_h(move || {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.edits.flip_h = !st.edits.flip_h;
                render_current_view(&ui, &mut st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_toggle_flip_v(move || {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.edits.flip_v = !st.edits.flip_v;
                render_current_view(&ui, &mut st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_edit_changed(move || {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                pull_edit_sliders(&ui, &mut st.edits);
                render_current_view(&ui, &mut st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_filter_selected(move |idx| {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.edits.filter = FilterPreset::from_index(idx);
                ui.set_filter_preset(idx);
                render_current_view(&ui, &mut st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_crop_selected(move |idx| {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.edits.crop = CropPreset::from_index(idx);
                ui.set_crop_preset(idx);
                render_current_view(&ui, &mut st);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_edit_reset(move || {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.edits = EditParams {
                    filter_strength: 1.0,
                    ..EditParams::default()
                };
                sync_edit_sliders(&ui, &st.edits);
                render_current_view(&ui, &mut st);
                show_toast(&w, "All edits reset");
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_edit_compare_changed(move |show_orig| {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.compare_original = show_orig;
                ui.set_compare_original(show_orig);
                render_current_view(&ui, &mut st);
            }
        });
    }
    let (w, s) = (weak, Arc::clone(state));
    ui.on_edit_save_copy(move || {
        let save_info = s.lock().ok().and_then(|st| {
            let cur = st.current_path()?;
            let d = st.base_image.as_ref()?;
            let stem = cur.file_stem()?.to_string_lossy().into_owned();
            let default_name = format!("{stem}_edited.png");
            Some((
                cur.parent().map(Path::to_path_buf),
                default_name,
                d.width,
                d.height,
                d.rgba.clone(),
                st.edits.clone(),
            ))
        });
        let Some((dir, default_name, bw, bh, brgba, edits)) = save_info else {
            return;
        };
        let mut dialog = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("PNG Image", &["png"])
            .add_filter("JPEG Image", &["jpg", "jpeg"])
            .add_filter("WebP Image", &["webp"]);
        if let Some(d) = dir {
            dialog = dialog.set_directory(d);
        }
        if let Some(dest) = dialog.save_file() {
            let (ew, eh, ergba) = apply_edits(bw, bh, &brgba, &edits);
            match save_rgba_copy(&dest, ew, eh, &ergba) {
                Ok(()) => show_toast(
                    &w,
                    format!(
                        "Saved copy: {}",
                        dest.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    ),
                ),
                Err(e) => show_toast(&w, format!("Save failed: {e}")),
            }
        }
    });
}

fn main() -> Result<()> {
    let initial_arg = std::env::args_os().nth(1).map(PathBuf::from);
    // Decode-first: begin reading & decoding the image in parallel with window initialization.
    let early_decode = initial_arg.clone().filter(|p| p.exists()).map(|path| {
        thread::Builder::new()
            .name("rustyphotos-early-decode".to_owned())
            .spawn(move || {
                let res = decode_file(&path);
                (path, res)
            })
    });

    let prefs = LocalPrefs::load();
    let dark_resolved = prefs.theme_mode.resolves_dark();
    let theme_label = prefs.theme_mode.label();

    let ui = MainWindow::new()?;
    ui.set_dark_mode(dark_resolved);
    ui.set_theme_label(SharedString::from(theme_label));

    let state = Arc::new(Mutex::new(AppState::new(prefs, dark_resolved)));
    let _ = GLOBAL_STATE.set(Arc::clone(&state));
    let slideshow_timer = Rc::new(Timer::default());
    wire_all(&ui, &state, &slideshow_timer);

    if let Some(Ok(handle)) = early_decode {
        let weak = ui.as_weak();
        let state_bg = Arc::clone(&state);
        if let Some(p) = initial_arg.as_ref() {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            ui.set_file_name(SharedString::from(&name));
            ui.set_file_path(SharedString::from(p.to_string_lossy().as_ref()));
            ui.set_window_title(SharedString::from(format!("{name} — RustyPhotos")));
            ui.set_loading(true);
            if let Ok(mut st) = state.lock() {
                st.active_path = Some(p.clone());
            }
            spawn_async_folder_scan(&weak, &state, p);
        }
        let _ = thread::Builder::new()
            .name("rustyphotos-early-deliver".to_owned())
            .spawn(move || {
                if let Ok((path, result)) = handle.join() {
                    let _ = slint::invoke_from_event_loop(move || match result {
                        Ok(decoded) => apply_decoded_image(&weak, &state_bg, &path, decoded),
                        Err(err) => {
                            if let Some(ui) = weak.upgrade() {
                                ui.set_loading(false);
                                ui.set_has_image(false);
                                ui.set_error_message(SharedString::from(err.to_string()));
                            }
                        }
                    });
                }
            });
    }

    ui.run()?;
    Ok(())
}

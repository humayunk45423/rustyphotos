//! `RustyPhotos` — blazing-fast, offline-first Windows photo viewer, gallery,
//! non-destructive editor, and forensic metadata inspector.
//!
//! Startup & open path are ultra-fast:
//! - Decode begins *before* `MainWindow::new()` with instant EXIF thumbnail first-frame.
//! - Display texture is downscaled in parallel on the worker thread (`<= 2560px`) so the
//!   UI thread never clones or uploads 48–96 MB RGBA buffers; full-res stays ready for
//!   `100%` zoom, clipboard copy, and `Save Copy`.
//! - Sibling thumbnail decodes yield 180 ms so the active image gets 100% I/O and CPU.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod ai_packs;
mod ai_runtime;
mod color_math;
mod create_studio;
mod memories;
mod privacy;
mod recap;
mod state;
mod theme_engine;
mod thumbs;
mod updater;
mod v180_handlers;
mod win32_dwm;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use actions::{
    FolderEntry, GalleryFilter, copy_rgba_to_clipboard, copy_text_to_clipboard, format_bytes,
    group_label, matches_filter, move_to_recycle_bin, rename_image_file, reveal_in_explorer,
    scan_folder, sort_entries,
};
use anyhow::Result;
use rustyphotos_codec::{
    CropPreset, DecodedImage, EditParams, FilterPreset, ForensicReport, SidecarMeta, analyze_file,
    apply_edits, decode_fast_preview_from_bytes, decode_file, fast_downscale_rgba, format_label,
    make_preview, render_histogram_rgba, save_rgba_copy,
};
use rustyphotos_contracts::CancelToken;
use slint::{
    ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode,
    VecModel, Weak,
};
use state::{LocalPrefs, ThemeMode, app_data_dir, resolve_chrome_colors};
use thumbs::{ThumbCache, clear_disk_cache};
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
use generated_ui::{GalleryGroup, MainWindow, ThumbItem};

const DISPLAY_MAX_EDGE: u32 = 2560;
const PREVIEW_MAX_EDGE: u32 = 1600;
const FILMSTRIP_RADIUS: usize = 5;
const GALLERY_MAX_ITEMS: usize = 160;
const THUMB_DELAY_AFTER_LOAD_MS: u64 = 180;

struct DisplayBitmap {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

#[allow(clippy::struct_excessive_bools)]
struct AppState {
    folder_path: Option<PathBuf>,
    folder_items: Vec<FolderEntry>,
    current_index: Option<usize>,
    active_path: Option<PathBuf>,
    base_image: Option<DecodedImage>,
    display_bitmap: Option<DisplayBitmap>,
    showing_full_res: bool,
    preview_w: u32,
    preview_h: u32,
    preview_rgba: Vec<u8>,
    edits: EditParams,
    compare_original: bool,
    zoom: f32,
    dark_resolved: bool,
    prefs: LocalPrefs,
    thumbs: ThumbCache,
    thumb_flush_pending: bool,
    active_cancel: Option<CancelToken>,
    scan_cancel: Option<CancelToken>,
    forensic_report: Option<ForensicReport>,
    forensic_for_path: Option<PathBuf>,
    filter: GalleryFilter,
    rename_target_path: Option<PathBuf>,
    delete_target_path: Option<PathBuf>,
    pending_update: Option<UpdateInfo>,
    verified_installer: Option<PathBuf>,
    update_cancel: Option<CancelToken>,
    layer_stack: Option<rustyphotos_codec::LayerStack>,
    editor_rt: v180_handlers::EditorRuntime,
    create_photos: Vec<(u32, u32, Vec<u8>)>,
    create_tpl_idx: usize,
    create_custom_tpl: Option<create_studio::CreateTemplate>,
    people_db: ai_packs::PeopleDb,
    memory_cards: Vec<memories::MemoryCard>,
    memories_hidden: memories::MemoriesHiddenStore,
    memories_cancel: Option<CancelToken>,
    recap_rt: v180_handlers::RecapRuntime,
    ai_lifecycle: ai_runtime::AiLifecycle,
}

impl AppState {
    fn new(prefs: LocalPrefs, dark_resolved: bool) -> Self {
        let cap = usize::try_from(prefs.cache_limit.max(64)).unwrap_or(500);
        Self {
            folder_path: None,
            folder_items: Vec::new(),
            current_index: None,
            active_path: None,
            base_image: None,
            display_bitmap: None,
            showing_full_res: false,
            preview_w: 0,
            preview_h: 0,
            preview_rgba: Vec::new(),
            edits: EditParams::default(),
            compare_original: false,
            zoom: 1.0,
            dark_resolved,
            prefs,
            thumbs: ThumbCache::new(cap),
            thumb_flush_pending: false,
            active_cancel: None,
            scan_cancel: None,
            forensic_report: None,
            forensic_for_path: None,
            filter: GalleryFilter::default(),
            rename_target_path: None,
            delete_target_path: None,
            pending_update: None,
            verified_installer: None,
            update_cancel: None,
            layer_stack: None,
            editor_rt: v180_handlers::EditorRuntime::default(),
            create_photos: Vec::new(),
            create_tpl_idx: 0,
            create_custom_tpl: None,
            people_db: ai_packs::PeopleDb::load(),
            memory_cards: Vec::new(),
            memories_hidden: memories::MemoriesHiddenStore::load(),
            memories_cancel: None,
            recap_rt: v180_handlers::RecapRuntime::default(),
            ai_lifecycle: ai_runtime::AiLifecycle::default(),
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

thread_local! {
    /// UI-thread-only zero-copy `slint::Image` cache (never re-copies 921 KB RGBA buffers on Gallery/Filmstrip refresh!).
    static UI_THUMB_IMAGES: std::cell::RefCell<std::collections::HashMap<PathBuf, Image>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static UI_THUMB_ORDER: std::cell::RefCell<std::collections::VecDeque<PathBuf>> =
        const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
    static UI_DISPLAY_CACHE: std::cell::RefCell<Option<(PathBuf, Image)>> =
        const { std::cell::RefCell::new(None) };
    static UI_FULL_CACHE: std::cell::RefCell<Option<(PathBuf, Image)>> =
        const { std::cell::RefCell::new(None) };
}

fn ui_get_or_build_thumb(path: &PathBuf, thumb: &thumbs::CachedThumb, cap: usize) -> Image {
    if let Some(hit) = UI_THUMB_IMAGES.with(|c| c.borrow().get(path).cloned()) {
        return hit;
    }
    let img = thumb.to_slint_image();
    UI_THUMB_IMAGES.with(|c| {
        let mut map = c.borrow_mut();
        UI_THUMB_ORDER.with(|o| {
            let mut order = o.borrow_mut();
            while map.len() >= cap.max(64) {
                if let Some(old) = order.pop_front() {
                    map.remove(&old);
                } else {
                    break;
                }
            }
            order.push_back(path.clone());
        });
        map.insert(path.clone(), img.clone());
    });
    img
}

fn ui_clear_thumb_images() {
    UI_THUMB_IMAGES.with(|c| c.borrow_mut().clear());
    UI_THUMB_ORDER.with(|o| o.borrow_mut().clear());
}

fn ui_cached_display_image(path: &Path, disp: &DisplayBitmap) -> Image {
    if let Some(hit) = UI_DISPLAY_CACHE.with(|c| {
        c.borrow()
            .as_ref()
            .filter(|(p, _)| p == path)
            .map(|(_, i)| i.clone())
    }) {
        return hit;
    }
    let img = to_slint_img(disp.width, disp.height, &disp.rgba);
    UI_DISPLAY_CACHE.with(|c| *c.borrow_mut() = Some((path.to_path_buf(), img.clone())));
    img
}

fn ui_cached_full_image(path: &Path, base: &DecodedImage) -> Image {
    if let Some(hit) = UI_FULL_CACHE.with(|c| {
        c.borrow()
            .as_ref()
            .filter(|(p, _)| p == path)
            .map(|(_, i)| i.clone())
    }) {
        return hit;
    }
    let img = to_slint_img(base.width, base.height, &base.rgba);
    UI_FULL_CACHE.with(|c| *c.borrow_mut() = Some((path.to_path_buf(), img.clone())));
    img
}

fn to_slint_img(w: u32, h: u32, rgba: &[u8]) -> Image {
    let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba, w, h);
    Image::from_rgba8(buf)
}

/// Inserts zero-width spaces after `\` and `_` so long Windows paths wrap cleanly
/// inside the Inspector drawer without altering the raw clipboard path.
fn format_display_path(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 24);
    for ch in raw.chars() {
        out.push(ch);
        if matches!(ch, '\\' | '/' | '_') {
            out.push('\u{200B}');
        }
    }
    out
}

/// Shows a quiet inline status message in the bottom bar (never a jarring black overlay).
fn set_status(weak: &Weak<MainWindow>, message: impl Into<String>) {
    let msg = message.into();
    if let Some(ui) = weak.upgrade() {
        ui.set_status_message(SharedString::from(&msg));
    }
    let weak_clear = weak.clone();
    Timer::single_shot(Duration::from_millis(2400), move || {
        if let Some(ui) = weak_clear.upgrade()
            && ui.get_status_message().as_str() == msg.as_str()
        {
            ui.set_status_message(SharedString::from(""));
        }
    });
}

fn sync_settings_to_ui(ui: &MainWindow, prefs: &LocalPrefs, dark_resolved: bool) {
    let (eff_dark, cap_rgb, txt_rgb) = resolve_chrome_colors(prefs, dark_resolved);
    let custom_active = prefs.accent_follow_windows || !prefs.accent_hex.trim().is_empty();
    let accent_rgb = theme_engine::resolve_accent_rgb(
        prefs.accent_preset,
        prefs.accent_follow_windows,
        &prefs.accent_hex,
        eff_dark,
    );
    #[allow(clippy::cast_possible_truncation)]
    let accent_col = slint::Color::from_rgb_u8(
        ((accent_rgb >> 16) & 0xFF) as u8,
        ((accent_rgb >> 8) & 0xFF) as u8,
        (accent_rgb & 0xFF) as u8,
    );
    ui.set_dark_mode(dark_resolved);
    ui.set_theme_label(SharedString::from(prefs.theme_mode.label()));
    ui.set_theme_mode_index(prefs.theme_mode.to_index());
    ui.set_theme_preset(prefs.theme_preset.clamp(-1, 11));
    ui.set_accent_preset(prefs.accent_preset.clamp(0, 7));
    ui.set_accent_follow_windows(prefs.accent_follow_windows);
    ui.set_accent_hex(SharedString::from(&prefs.accent_hex));
    ui.set_use_custom_accent(custom_active);
    ui.set_custom_accent(accent_col);
    ui.set_accent_on_tabs(prefs.accent_on_tabs);
    ui.set_accent_on_toolbar(prefs.accent_on_toolbar);
    ui.set_accent_on_chrome(prefs.accent_on_chrome);
    ui.set_glass_mode(prefs.glass_mode.clamp(0, 3));
    ui.set_glass_opacity(prefs.glass_opacity.clamp(0.55, 1.0));
    ui.set_glass_tint(prefs.glass_tint.clamp(0.0, 1.0));
    ui.set_border_strength(prefs.border_strength.clamp(0.5, 1.6));
    ui.set_corner_radius(prefs.corner_radius.clamp(0, 16));
    ui.set_toolbar_density(prefs.toolbar_density.clamp(0, 2));
    ui.set_font_scale(prefs.font_scale.clamp(0.85, 1.2));
    ui.set_animations_enabled(prefs.animations_enabled);
    ui.set_compact_inspector(prefs.compact_inspector);
    ui.set_gallery_card_size(prefs.gallery_card_size.clamp(0, 2));
    ui.set_show_filmstrip(prefs.show_filmstrip);
    ui.set_wheel_mode(prefs.wheel_mode.clamp(0, 1));
    ui.set_slideshow_secs(prefs.slideshow_secs.max(2));
    ui.set_loop_folder(prefs.loop_folder);
    ui.set_confirm_delete_enabled(prefs.confirm_delete);
    ui.set_cache_limit(prefs.cache_limit.max(64));
    ui.set_offline_lock(prefs.offline_lock);
    ui.set_high_contrast(prefs.high_contrast);
    ui.set_ai_enabled(prefs.ai_enabled);
    ui.set_people_enabled(prefs.people_enabled);
    ui.set_autosave_enabled(prefs.autosave_enabled);
    if let Some(pal) = theme_engine::load_custom_theme(&prefs.custom_theme_name, eff_dark) {
        ui.set_has_custom_toml(true);
        let to_col = |rgb: u32| {
            #[allow(clippy::cast_possible_truncation)]
            slint::Color::from_rgb_u8(
                ((rgb >> 16) & 0xFF) as u8,
                ((rgb >> 8) & 0xFF) as u8,
                (rgb & 0xFF) as u8,
            )
        };
        if let Some(c) = pal.canvas_bg {
            ui.set_toml_canvas(to_col(c));
        }
        if let Some(c) = pal.surface_bg {
            ui.set_toml_surface(to_col(c));
        }
        if let Some(c) = pal.card_bg {
            ui.set_toml_card(to_col(c));
        }
        if let Some(c) = pal.text {
            ui.set_toml_text(to_col(c));
        }
    } else {
        ui.set_has_custom_toml(false);
    }
    win32_dwm::apply_window_chrome(
        eff_dark,
        cap_rgb,
        txt_rgb,
        prefs.glass_mode,
        prefs.corner_radius,
    );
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
    if let Some(d) = st.display_bitmap.as_ref() {
        let (pw, ph, prgba) = make_preview(d.width, d.height, &d.rgba, PREVIEW_MAX_EDGE);
        st.preview_w = pw;
        st.preview_h = ph;
        st.preview_rgba = prgba;
    } else if let Some(d) = st.base_image.as_ref() {
        let (pw, ph, prgba) = make_preview(d.width, d.height, &d.rgba, PREVIEW_MAX_EDGE);
        st.preview_w = pw;
        st.preview_h = ph;
        st.preview_rgba = prgba;
    }
}

fn refresh_histogram_only(ui: &MainWindow, st: &AppState) {
    if !ui.get_show_info() || ui.get_info_tab() != 0 {
        return;
    }
    let src = if !st.compare_original && !st.edits.is_identity() && !st.preview_rgba.is_empty() {
        Some(st.preview_rgba.as_slice())
    } else {
        st.display_bitmap
            .as_ref()
            .map(|d| d.rgba.as_slice())
            .or_else(|| st.base_image.as_ref().map(|b| b.rgba.as_slice()))
    };
    if let Some(rgba) = src {
        let (hw, hh, hrgba) = render_histogram_rgba(rgba, st.dark_resolved);
        ui.set_histogram_image(to_slint_img(hw, hh, &hrgba));
        ui.set_has_histogram(true);
    }
}

fn render_current_view(ui: &MainWindow, st: &mut AppState) {
    // CRITICAL: Never overwrite an active Edit-mode LayerStack/cropped canvas with Viewer's
    // uncropped `display_bitmap` when zooming or scrolling (fixes Alt+Scroll crop restore bug!).
    if ui.get_app_mode() == 2 && st.layer_stack.is_some() {
        refresh_histogram_only(ui, st);
        return;
    }
    let Some(base) = st.base_image.as_ref() else {
        return;
    };
    let identity = st.compare_original || st.edits.is_identity();
    let active_p = st.active_path.as_deref();
    if identity {
        let want_full = st.zoom > 1.5;
        if want_full && !st.showing_full_res {
            let img = active_p.map_or_else(
                || to_slint_img(base.width, base.height, &base.rgba),
                |p| ui_cached_full_image(p, base),
            );
            ui.set_current_image(img);
            st.showing_full_res = true;
        } else if !want_full {
            if let Some(disp) = st.display_bitmap.as_ref() {
                let img = active_p.map_or_else(
                    || to_slint_img(disp.width, disp.height, &disp.rgba),
                    |p| ui_cached_display_image(p, disp),
                );
                ui.set_current_image(img);
            } else {
                let img = active_p.map_or_else(
                    || to_slint_img(base.width, base.height, &base.rgba),
                    |p| ui_cached_full_image(p, base),
                );
                ui.set_current_image(img);
            }
            st.showing_full_res = false;
        }
        ui.set_has_edits(!st.edits.is_identity());
        refresh_histogram_only(ui, st);
    } else {
        ensure_preview_ready(st);
        let (w, h, rgba) = apply_edits(st.preview_w, st.preview_h, &st.preview_rgba, &st.edits);
        ui.set_current_image(to_slint_img(w, h, &rgba));
        st.showing_full_res = false;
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
    #[allow(clippy::cast_possible_truncation)]
    let ent_ratio = (r.shannon_entropy / 8.0).clamp(0.0, 1.0) as f32;
    ui.set_forensic_entropy_ratio(ent_ratio);
    ui.set_forensic_trailing_clean(r.trailing_bytes == 0);
    let trailing = if r.trailing_bytes > 0 {
        format!("{} bytes appended", r.trailing_bytes)
    } else {
        "Clean · 0 bytes".to_owned()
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
    let (cancel, sort_by, sort_desc, active_path) = {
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
        (
            c,
            st.filter.sort_by,
            st.filter.sort_desc,
            path.to_path_buf(),
        )
    };

    let (w_bg, s_bg) = (weak.clone(), Arc::clone(state));
    let _ = thread::Builder::new()
        .name("rustyphotos-scan".to_owned())
        .spawn(move || {
            let items = scan_folder(&parent_buf, sort_by, sort_desc);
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
                        refresh_gallery(&w_bg, &mut st, 0);
                    } else {
                        refresh_filmstrip(&w_bg, &mut st, THUMB_DELAY_AFTER_LOAD_MS);
                    }
                }
            });
        });
}

fn refresh_filmstrip(weak: &Weak<MainWindow>, st: &mut AppState, delay_ms: u64) {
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

    let cap = usize::try_from(st.prefs.cache_limit.max(64)).unwrap_or(500);
    for idx in start..end {
        if let Some(entry) = st.folder_items.get(idx) {
            let (has_thumb, thumb) = if let Some(t) = st.thumbs.get(&entry.path) {
                (true, ui_get_or_build_thumb(&entry.path, t, cap))
            } else {
                missing.push(entry.path.clone());
                (false, Image::default())
            };
            model_items.push(ThumbItem {
                index: i32::try_from(idx).unwrap_or(0),
                name: SharedString::from(&entry.name),
                meta: SharedString::from(format!(
                    "{} • {}",
                    entry.ext_label,
                    format_bytes(entry.size_bytes)
                )),
                has_thumb,
                thumb,
                is_current: idx == cur,
                is_favorite: st.is_fav(&entry.path),
            });
        }
    }
    ui.set_filmstrip_items(ModelRc::from(Rc::new(VecModel::from(model_items))));
    schedule_thumbs(weak, st, missing, 12, delay_ms);
}

fn refresh_gallery(weak: &Weak<MainWindow>, st: &mut AppState, delay_ms: u64) {
    let Some(ui) = weak.upgrade() else { return };
    let cur = st.current_index;
    let mut matched = Vec::new();
    let mut missing = Vec::new();

    for (idx, entry) in st.folder_items.iter().enumerate() {
        if matches_filter(entry, &st.filter, &st.prefs.favorites) {
            matched.push(idx);
        }
    }

    let total_matched = matched.len();
    let shown = total_matched.min(GALLERY_MAX_ITEMS);
    let mut groups_vec: Vec<(String, Vec<ThumbItem>)> = Vec::new();

    let cap = usize::try_from(st.prefs.cache_limit.max(64)).unwrap_or(500);
    for &idx in matched.iter().take(shown) {
        let Some(entry) = st.folder_items.get(idx) else {
            continue;
        };
        let is_fav = st.is_fav(&entry.path);
        let (has_thumb, thumb) = if let Some(t) = st.thumbs.get(&entry.path) {
            (true, ui_get_or_build_thumb(&entry.path, t, cap))
        } else {
            missing.push(entry.path.clone());
            (false, Image::default())
        };
        let item = ThumbItem {
            index: i32::try_from(idx).unwrap_or(0),
            name: SharedString::from(&entry.name),
            meta: SharedString::from(format!(
                "{} • {}",
                entry.ext_label,
                format_bytes(entry.size_bytes)
            )),
            has_thumb,
            thumb,
            is_current: cur == Some(idx),
            is_favorite: is_fav,
        };
        let header = group_label(entry, st.filter.group_by, is_fav);
        if let Some((_, list)) = groups_vec.iter_mut().find(|(h, _)| h == &header) {
            list.push(item);
        } else {
            groups_vec.push((header, vec![item]));
        }
    }

    let model_groups: Vec<GalleryGroup> = groups_vec
        .into_iter()
        .map(|(header, items)| {
            let count = i32::try_from(items.len()).unwrap_or(0);
            GalleryGroup {
                header: SharedString::from(header),
                count,
                items: ModelRc::from(Rc::new(VecModel::from(items))),
            }
        })
        .collect();

    let summary = if total_matched > shown {
        format!("{shown} / {total_matched}")
    } else if total_matched == 0 {
        String::new()
    } else {
        format!("{total_matched} photos")
    };
    ui.set_gallery_total_shown(i32::try_from(shown).unwrap_or(0));
    ui.set_gallery_summary(SharedString::from(summary));
    ui.set_gallery_groups(ModelRc::from(Rc::new(VecModel::from(model_groups))));
    schedule_thumbs(weak, st, missing, 24, delay_ms);
}

fn schedule_thumbs(
    weak: &Weak<MainWindow>,
    st: &mut AppState,
    missing: Vec<PathBuf>,
    max: usize,
    delay_ms: u64,
) {
    if missing.is_empty() {
        return;
    }
    let weak_cb = weak.clone();
    if let Some(state_arc) = GLOBAL_STATE.get().cloned() {
        st.thumbs
            .request_batch(missing, max, delay_ms, move |batch_gen, path, thumb| {
                let state_arc = Arc::clone(&state_arc);
                let weak_cb = weak_cb.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    let should_schedule_flush = if let Ok(mut st) = state_arc.lock() {
                        let applied = if let Some(t) = thumb {
                            st.thumbs.insert_if_gen(batch_gen, path, t)
                        } else {
                            st.thumbs.mark_failed_if_gen(batch_gen, &path);
                            false
                        };
                        if !applied || st.thumb_flush_pending {
                            false
                        } else {
                            st.thumb_flush_pending = true;
                            true
                        }
                    } else {
                        false
                    };
                    // Coalesce burst thumbnail arrivals into ONE smooth UI refresh per 45 ms!
                    if should_schedule_flush {
                        let w_flush = weak_cb.clone();
                        let s_flush = Arc::clone(&state_arc);
                        Timer::single_shot(Duration::from_millis(45), move || {
                            if let Ok(mut st) = s_flush.lock() {
                                st.thumb_flush_pending = false;
                                if let Some(ui) = w_flush.upgrade() {
                                    if ui.get_app_mode() == 1 {
                                        refresh_gallery(&w_flush, &mut st, 0);
                                    } else {
                                        refresh_filmstrip(&w_flush, &mut st, 0);
                                    }
                                }
                            }
                        });
                    }
                });
            });
    }
}

fn build_display_bitmap(decoded: &DecodedImage) -> DisplayBitmap {
    let (w, h, rgba) = fast_downscale_rgba(
        decoded.width,
        decoded.height,
        &decoded.rgba,
        DISPLAY_MAX_EDGE,
    );
    DisplayBitmap {
        width: w,
        height: h,
        rgba,
    }
}

fn apply_decoded_image(
    weak: &Weak<MainWindow>,
    state: &Arc<Mutex<AppState>>,
    path: &Path,
    decoded: DecodedImage,
    display: DisplayBitmap,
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
        st.showing_full_res = false;
        st.preview_rgba.clear();
        st.preview_w = 0;
        st.preview_h = 0;
        st.forensic_report = None;
        st.forensic_for_path = None;
        st.display_bitmap = Some(display);
        st.base_image = Some(decoded);
        UI_DISPLAY_CACHE.with(|c| *c.borrow_mut() = None);
        UI_FULL_CACHE.with(|c| *c.borrow_mut() = None);
        sync_edit_sliders(&ui, &st.edits);
        update_zoom_ui(&ui, 1.0);
        render_current_view(&ui, &mut st);
        refresh_filmstrip(weak, &mut st, THUMB_DELAY_AFTER_LOAD_MS);
    }

    if ui.get_show_info() && ui.get_info_tab() == 1 {
        trigger_forensic_if_needed(weak, state);
    }
}

fn spawn_fast_decode_worker(
    weak: Weak<MainWindow>,
    state: Arc<Mutex<AppState>>,
    path: PathBuf,
    cancel: CancelToken,
) {
    let _ = thread::Builder::new()
        .name("rustyphotos-decode".to_owned())
        .spawn(move || {
            if let Ok(bytes) = std::fs::read(&path) {
                if cancel.is_cancelled() {
                    return;
                }
                // Instant first-frame preview via embedded EXIF JPEG thumbnail if present.
                if let Some((tw, th, trgba)) = decode_fast_preview_from_bytes(&bytes) {
                    let w_thumb = weak.clone();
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
                let hint = rustyphotos_codec::format_from_path(&path);
                let result = rustyphotos_codec::decode_bytes(&path, hint, &bytes, size);
                if cancel.is_cancelled() {
                    return;
                }
                match result {
                    Ok(decoded) => {
                        let display = build_display_bitmap(&decoded);
                        if cancel.is_cancelled() {
                            return;
                        }
                        let _ = slint::invoke_from_event_loop(move || {
                            if !cancel.is_cancelled() {
                                apply_decoded_image(&weak, &state, &path, decoded, display);
                            }
                        });
                    }
                    Err(err) => {
                        let _ = slint::invoke_from_event_loop(move || {
                            if !cancel.is_cancelled()
                                && let Some(ui) = weak.upgrade()
                            {
                                ui.set_loading(false);
                                ui.set_has_image(false);
                                ui.set_error_message(SharedString::from(err.to_string()));
                            }
                        });
                    }
                }
            } else {
                let res = decode_file(&path);
                if cancel.is_cancelled() {
                    return;
                }
                match res {
                    Ok(decoded) => {
                        let display = build_display_bitmap(&decoded);
                        if cancel.is_cancelled() {
                            return;
                        }
                        let _ = slint::invoke_from_event_loop(move || {
                            if !cancel.is_cancelled() {
                                apply_decoded_image(&weak, &state, &path, decoded, display);
                            }
                        });
                    }
                    Err(err) => {
                        let _ = slint::invoke_from_event_loop(move || {
                            if !cancel.is_cancelled()
                                && let Some(ui) = weak.upgrade()
                            {
                                ui.set_loading(false);
                                ui.set_has_image(false);
                                ui.set_error_message(SharedString::from(err.to_string()));
                            }
                        });
                    }
                }
            }
        });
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
        st.thumbs.bump_generation();
        st.active_path = Some(path.clone());
        st.layer_stack = None;
        st.editor_rt = v180_handlers::EditorRuntime::default();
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
        let path_str = path.to_string_lossy();
        ui.set_file_name(SharedString::from(&name));
        ui.set_file_path(SharedString::from(path_str.as_ref()));
        ui.set_file_path_display(SharedString::from(format_display_path(path_str.as_ref())));
        ui.set_window_title(SharedString::from(format!("{name} — RustyPhotos")));
        ui.set_folder_position(SharedString::from(pos_str));
        ui.set_can_navigate(can_nav);
        ui.set_is_favorite(fav);
        ui.set_editor_can_undo(false);
        ui.set_editor_can_redo(false);
        ui.set_editor_layer_rows(ModelRc::default());
        ui.set_editor_history_steps(ModelRc::default());
        ui.set_layer_summary(SharedString::from("1 layer(s)"));
        ui.set_history_summary(SharedString::from("0 edit step(s)"));
        ui.set_editor_ai_used(false);
    }

    if privacy::is_cloud_placeholder(&path) {
        if let Some(ui) = weak_ui.upgrade() {
            ui.set_loading(false);
            ui.set_has_image(false);
            ui.set_error_message(SharedString::from(
                "Skipped online-only cloud placeholder (OneDrive) to preserve zero automatic network access. Make file available locally first.",
            ));
        }
        return;
    }
    spawn_fast_decode_worker(weak_ui.clone(), Arc::clone(state_arc), path.clone(), cancel);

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
                if cur + 1 < len {
                    cur + 1
                } else if st.prefs.loop_folder {
                    0
                } else {
                    return;
                }
            } else if cur > 0 {
                cur - 1
            } else if st.prefs.loop_folder {
                len - 1
            } else {
                return;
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
    wire_settings(ui, state, slideshow_timer);
    wire_updater(ui, state);
    v180_handlers::wire_v180(ui, state);
}

#[allow(clippy::too_many_lines)]
fn wire_settings(ui: &MainWindow, state: &Arc<Mutex<AppState>>, slideshow_timer: &Rc<Timer>) {
    let weak = ui.as_weak();
    {
        let (w, s, timer) = (weak.clone(), Arc::clone(state), Rc::clone(slideshow_timer));
        ui.on_settings_changed(move || {
            let Some(ui) = w.upgrade() else { return };
            let Ok(mut st) = s.lock() else { return };
            st.prefs.theme_mode = ThemeMode::from_index(ui.get_theme_mode_index());
            st.prefs.theme_preset = ui.get_theme_preset().clamp(-1, 11);
            st.prefs.accent_preset = ui.get_accent_preset().clamp(0, 7);
            st.prefs.accent_follow_windows = ui.get_accent_follow_windows();
            st.prefs.accent_hex = ui.get_accent_hex().to_string();
            st.prefs.accent_on_tabs = ui.get_accent_on_tabs();
            st.prefs.accent_on_toolbar = ui.get_accent_on_toolbar();
            st.prefs.accent_on_chrome = ui.get_accent_on_chrome();
            st.prefs.glass_mode = ui.get_glass_mode().clamp(0, 3);
            st.prefs.glass_opacity = ui.get_glass_opacity().clamp(0.55, 1.0);
            st.prefs.glass_tint = ui.get_glass_tint().clamp(0.0, 1.0);
            st.prefs.border_strength = ui.get_border_strength().clamp(0.5, 1.6);
            st.prefs.corner_radius = ui.get_corner_radius().clamp(0, 16);
            st.prefs.toolbar_density = ui.get_toolbar_density().clamp(0, 2);
            st.prefs.toolbar_large = st.prefs.toolbar_density == 2;
            st.prefs.font_scale = ui.get_font_scale().clamp(0.85, 1.2);
            st.prefs.animations_enabled = ui.get_animations_enabled();
            st.prefs.compact_inspector = ui.get_compact_inspector();
            st.prefs.gallery_card_size = ui.get_gallery_card_size().clamp(0, 2);
            st.prefs.show_filmstrip = ui.get_show_filmstrip();
            st.prefs.wheel_mode = ui.get_wheel_mode().clamp(0, 1);
            st.prefs.slideshow_secs = ui.get_slideshow_secs().max(2);
            st.prefs.loop_folder = ui.get_loop_folder();
            st.prefs.confirm_delete = ui.get_confirm_delete_enabled();
            st.prefs.cache_limit = ui.get_cache_limit().max(64);
            st.prefs.offline_lock = ui.get_offline_lock();
            st.prefs.high_contrast = ui.get_high_contrast();
            st.prefs.ai_enabled = ui.get_ai_enabled();
            st.prefs.people_enabled = ui.get_people_enabled();
            st.prefs.autosave_enabled = ui.get_autosave_enabled();
            let dark = st.prefs.theme_mode.resolves_dark();
            let (eff_dark, _, _) = resolve_chrome_colors(&st.prefs, dark);
            st.dark_resolved = eff_dark;
            let cache_cap = usize::try_from(st.prefs.cache_limit).unwrap_or(500);
            st.thumbs.set_capacity(cache_cap);
            sync_settings_to_ui(&ui, &st.prefs, dark);
            st.prefs.save();
            refresh_histogram_only(&ui, &st);
            if ui.get_slideshow_active() {
                let secs = u64::try_from(st.prefs.slideshow_secs.max(2)).unwrap_or(3);
                let (w2, s2) = (w.clone(), Arc::clone(&s));
                timer.start(TimerMode::Repeated, Duration::from_secs(secs), move || {
                    step_image(&w2, &s2, 1);
                });
            }
            set_status(&w, "Settings saved");
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_clear_cache(move || {
            let removed = clear_disk_cache();
            if let Ok(mut st) = s.lock() {
                st.thumbs.clear_ram();
            }
            ui_clear_thumb_images();
            set_status(&w, format!("Cleared thumbnail cache ({removed} files)"));
        });
    }
    {
        let w = weak.clone();
        ui.on_open_data_folder(move || {
            if let Some(dir) = app_data_dir() {
                let _ = std::fs::create_dir_all(&dir);
                if let Err(e) = open::that(&dir) {
                    set_status(&w, format!("Could not open folder: {e}"));
                }
            }
        });
    }
    let w = weak;
    ui.on_open_themes_folder(move || {
        if let Some(dir) = theme_engine::ensure_themes_dir_with_example()
            && let Err(e) = open::that(&dir)
        {
            set_status(&w, format!("Could not open themes folder: {e}"));
        }
    });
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
                && let Ok(st) = s.lock()
            {
                refresh_histogram_only(&ui, &st);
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
                Ok(()) => set_status(&w, "Saved metadata sidecar (.rphoto.json)"),
                Err(e) => set_status(&w, format!("Save failed: {e}")),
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
                    Ok(()) => set_status(&w, "Saved clean copy (EXIF/XMP/GPS stripped)"),
                    Err(e) => set_status(&w, format!("Save failed: {e}")),
                }
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_copy_sha256(move || {
            let hash = s
                .lock()
                .ok()
                .and_then(|st| st.forensic_report.as_ref().map(|r| r.sha256.clone()));
            if let Some(h) = hash {
                match copy_text_to_clipboard(&h) {
                    Ok(()) => set_status(&w, "SHA-256 copied"),
                    Err(e) => set_status(&w, format!("Copy failed: {e}")),
                }
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_copy_blake3(move || {
            let hash = s
                .lock()
                .ok()
                .and_then(|st| st.forensic_report.as_ref().map(|r| r.blake3.clone()));
            if let Some(h) = hash {
                match copy_text_to_clipboard(&h) {
                    Ok(()) => set_status(&w, "BLAKE3 copied"),
                    Err(e) => set_status(&w, format!("Copy failed: {e}")),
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
                Ok(()) => set_status(&w, "Forensic report copied"),
                Err(e) => set_status(&w, format!("Copy failed: {e}")),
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
            let offline = s.lock().is_ok_and(|st| st.prefs.offline_lock);
            if let Err(msg) = privacy::check_network_allowed(offline, "Check for Updates") {
                if let Some(ui) = w.upgrade() {
                    ui.set_update_phase(6);
                    ui.set_update_status(SharedString::from(msg));
                }
                return;
            }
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
                                ui.set_update_new_version(SharedString::from(&info.version));
                                ui.set_update_notes(SharedString::from(&info.notes_summary));
                                ui.set_update_phase(3);
                                let msg = if info.installer_size > 0 {
                                    format!(
                                        "Version v{} is available ({}). Verified via SHA-256.",
                                        info.version,
                                        format_bytes(info.installer_size)
                                    )
                                } else {
                                    format!(
                                        "Version v{} is available. Verified via SHA-256.",
                                        info.version
                                    )
                                };
                                ui.set_update_status(SharedString::from(msg));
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
        let (offline, url) = s.lock().ok().map_or((true, None), |st| {
            (
                st.prefs.offline_lock,
                st.pending_update.as_ref().map(|u| u.release_url.clone()),
            )
        });
        if offline {
            return;
        }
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
                if let Some(prev) = st.scan_cancel.take() {
                    prev.cancel();
                }
                st.thumbs.bump_generation();
                st.folder_items = scan_folder(&dir, st.filter.sort_by, st.filter.sort_desc);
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
                refresh_gallery(&w, &mut st, 0);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_set_mode(move |mode| {
            if let Some(ui) = w.upgrade() {
                let prev = ui.get_app_mode();
                ui.set_app_mode(mode);
                if let Ok(mut st) = s.lock() {
                    if prev == 2 && mode != 2 {
                        // Leaving Edit mode: clear ALL transient tool overlays (Lasso, Pen, Crop, Marquee)
                        // and restore the pristine untouched Viewer image (zero leaked edit marks!).
                        st.editor_rt.dragging = false;
                        st.editor_rt.lasso_pts.clear();
                        st.editor_rt.pen_pts.clear();
                        st.editor_rt.drag_rect = None;
                        st.editor_rt.drag_line = None;
                        st.editor_rt.crop_frame = None;
                        st.editor_rt.brush_cursor = None;
                        ui.set_editor_flyout_open(false);
                        render_current_view(&ui, &mut st);
                    }
                    if mode == 1 {
                        refresh_gallery(&w, &mut st, 0);
                    } else if mode == 2 {
                        // Refresh Edit-mode composite cleanly (keeps existing LayerStack if resuming).
                        v180_handlers::ensure_layer_stack(&mut st);
                        v180_handlers::push_active_layer_view(&w, &st);
                    }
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
        ui.on_gallery_filter_changed(move || {
            let Some(ui) = w.upgrade() else { return };
            if let Ok(mut st) = s.lock() {
                let sort_by = ui.get_gallery_sort();
                let sort_desc = ui.get_gallery_sort_desc();
                if st.filter.sort_by != sort_by || st.filter.sort_desc != sort_desc {
                    st.filter.sort_by = sort_by;
                    st.filter.sort_desc = sort_desc;
                    sort_entries(&mut st.folder_items, sort_by, sort_desc);
                    let cur = st.active_path.clone();
                    st.current_index = cur
                        .as_ref()
                        .and_then(|cp| st.folder_items.iter().position(|e| &e.path == cp));
                }
                st.filter.query = ui.get_gallery_search().to_string();
                st.filter.favorites_only = ui.get_gallery_favorites_only();
                st.filter.group_by = ui.get_gallery_group_by();
                st.filter.format_filter = ui.get_gallery_format_filter();
                st.filter.size_filter = ui.get_gallery_size_filter();
                st.filter.custom_exts = ui.get_custom_filter_exts().to_string();
                st.filter.min_kb = ui
                    .get_custom_filter_min_kb()
                    .trim()
                    .parse::<u64>()
                    .unwrap_or(0);
                st.filter.max_kb = ui
                    .get_custom_filter_max_kb()
                    .trim()
                    .parse::<u64>()
                    .unwrap_or(0);
                refresh_gallery(&w, &mut st, 0);
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_gallery_clear_filters(move || {
            let Some(ui) = w.upgrade() else { return };
            ui.set_gallery_search(SharedString::from(""));
            ui.set_gallery_favorites_only(false);
            ui.set_gallery_format_filter(0);
            ui.set_gallery_size_filter(0);
            ui.set_gallery_group_by(0);
            ui.set_custom_filter_exts(SharedString::from(""));
            ui.set_custom_filter_min_kb(SharedString::from(""));
            ui.set_custom_filter_max_kb(SharedString::from(""));
            if let Ok(mut st) = s.lock() {
                st.filter.query.clear();
                st.filter.favorites_only = false;
                st.filter.format_filter = 0;
                st.filter.size_filter = 0;
                st.filter.group_by = 0;
                st.filter.custom_exts.clear();
                st.filter.min_kb = 0;
                st.filter.max_kb = 0;
                refresh_gallery(&w, &mut st, 0);
            }
        });
    }
    {
        let (w, s, t) = (weak.clone(), Arc::clone(state), Rc::clone(timer));
        ui.on_toggle_slideshow(move || {
            if let Some(ui) = w.upgrade() {
                let next = !ui.get_slideshow_active();
                ui.set_slideshow_active(next);
                let secs = s.lock().ok().map_or(3_u64, |st| {
                    u64::try_from(st.prefs.slideshow_secs.max(2)).unwrap_or(3)
                });
                if next {
                    let (w2, s2) = (w.clone(), Arc::clone(&s));
                    t.start(TimerMode::Repeated, Duration::from_secs(secs), move || {
                        step_image(&w2, &s2, 1);
                    });
                    set_status(&w, format!("Slideshow running ({secs}s)"));
                } else {
                    t.stop();
                    set_status(&w, "Slideshow paused");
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
            st.prefs.theme_preset = -1;
            st.prefs.theme_mode = st.prefs.theme_mode.next();
            let dark = st.prefs.theme_mode.resolves_dark();
            st.dark_resolved = dark;
            sync_settings_to_ui(&ui, &st.prefs, dark);
            st.prefs.save();
            refresh_histogram_only(&ui, &st);
            set_status(&w, format!("Theme: {}", st.prefs.theme_mode.label()));
        }
    });
}

#[allow(clippy::too_many_lines)]
fn wire_view_and_actions(ui: &MainWindow, state: &Arc<Mutex<AppState>>) {
    let weak = ui.as_weak();
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_canvas_wheel(move |dir| {
            let Some(ui) = w.upgrade() else { return };
            // Never zoom/scroll background image while any modal dialog is open!
            if ui.get_show_settings()
                || ui.get_show_color_picker()
                || ui.get_show_custom_filter()
                || ui.get_show_rename()
                || ui.get_show_recap()
            {
                return;
            }
            let in_edit = ui.get_app_mode() == 2;
            let wheel_mode = s.lock().ok().map_or(0, |st| st.prefs.wheel_mode);
            if !in_edit && wheel_mode == 1 {
                step_image(&w, &s, if dir > 0 { -1 } else { 1 });
            } else if let Ok(mut st) = s.lock() {
                st.zoom = if dir > 0 {
                    (st.zoom * 1.25).min(8.0)
                } else {
                    (st.zoom / 1.25).max(0.15)
                };
                update_zoom_ui(&ui, st.zoom);
                if !in_edit {
                    render_current_view(&ui, &mut st);
                }
            }
        });
    }
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_zoom_in(move || {
            if let Some(ui) = w.upgrade()
                && let Ok(mut st) = s.lock()
            {
                st.zoom = (st.zoom * 1.25).min(8.0);
                update_zoom_ui(&ui, st.zoom);
                render_current_view(&ui, &mut st);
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
                render_current_view(&ui, &mut st);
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
                render_current_view(&ui, &mut st);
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
                render_current_view(&ui, &mut st);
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
                render_current_view(&ui, &mut st);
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
                if show && let Ok(st) = s.lock() {
                    refresh_histogram_only(&ui, &st);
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
                refresh_filmstrip(&w, &mut st, 0);
                if ui.get_app_mode() == 1 {
                    refresh_gallery(&w, &mut st, 0);
                }
                set_status(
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
                Some(Ok(())) => set_status(&w, "Image copied to clipboard"),
                Some(Err(e)) => set_status(&w, format!("Copy failed: {e}")),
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
                    Ok(()) => set_status(&w, "Path copied"),
                    Err(e) => set_status(&w, format!("Copy failed: {e}")),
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
                set_status(&w, format!("Explorer error: {e}"));
            }
        });
    }
    // Safe rename modal open
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_request_rename(move |idx| {
            let target = {
                let Ok(mut st) = s.lock() else { return };
                let path = if idx >= 0 {
                    usize::try_from(idx)
                        .ok()
                        .and_then(|i| st.folder_items.get(i).map(|e| e.path.clone()))
                } else {
                    st.current_path()
                };
                st.rename_target_path.clone_from(&path);
                path
            };
            if let Some(p) = target
                && let Some(ui) = w.upgrade()
            {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                ui.set_rename_draft(SharedString::from(name));
                ui.set_rename_error(SharedString::from(""));
                ui.set_rename_target_index(idx);
                ui.set_show_rename(true);
            }
        });
    }
    // Safe rename modal confirm
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_confirm_rename(move |new_name| {
            let Some(ui) = w.upgrade() else { return };
            let target = s.lock().ok().and_then(|st| st.rename_target_path.clone());
            let Some(old_path) = target else { return };
            match rename_image_file(&old_path, new_name.as_str()) {
                Ok(new_path) => {
                    let display_name = new_path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if let Ok(mut st) = s.lock() {
                        // Preserve favorite flag across rename.
                        let old_key = old_path.to_string_lossy().into_owned();
                        if st.prefs.favorites.remove(&old_key) {
                            st.prefs
                                .favorites
                                .insert(new_path.to_string_lossy().into_owned());
                            st.prefs.save();
                        }
                        if let Some(entry) = st.folder_items.iter_mut().find(|e| e.path == old_path)
                        {
                            entry.path.clone_from(&new_path);
                            entry.name.clone_from(&display_name);
                            entry.name_lower = display_name.to_ascii_lowercase();
                            if let Some(ext) = new_path.extension().and_then(|x| x.to_str()) {
                                let up = ext.to_ascii_uppercase();
                                entry.ext_label = match up.as_str() {
                                    "JPG" | "JPEG" | "JPE" | "JFIF" => "JPEG".to_owned(),
                                    "TIF" | "TIFF" => "TIFF".to_owned(),
                                    other => other.to_owned(),
                                };
                            }
                        }
                        st.thumbs.remove(&old_path);
                        UI_THUMB_IMAGES.with(|c| {
                            c.borrow_mut().remove(&old_path);
                        });
                        UI_THUMB_ORDER.with(|o| o.borrow_mut().retain(|p| p != &old_path));
                        UI_DISPLAY_CACHE.with(|c| {
                            if c.borrow().as_ref().is_some_and(|(p, _)| p == &old_path) {
                                *c.borrow_mut() = None;
                            }
                        });
                        UI_FULL_CACHE.with(|c| {
                            if c.borrow().as_ref().is_some_and(|(p, _)| p == &old_path) {
                                *c.borrow_mut() = None;
                            }
                        });
                        let (sb, sd) = (st.filter.sort_by, st.filter.sort_desc);
                        sort_entries(&mut st.folder_items, sb, sd);
                        if st.active_path.as_ref() == Some(&old_path) {
                            st.active_path = Some(new_path.clone());
                            st.current_index =
                                st.folder_items.iter().position(|e| e.path == new_path);
                            st.forensic_for_path = None;
                            let np_str = new_path.to_string_lossy();
                            ui.set_file_name(SharedString::from(&display_name));
                            ui.set_file_path(SharedString::from(np_str.as_ref()));
                            ui.set_file_path_display(SharedString::from(format_display_path(
                                np_str.as_ref(),
                            )));
                            ui.set_window_title(SharedString::from(format!(
                                "{display_name} — RustyPhotos"
                            )));
                        }
                        st.rename_target_path = None;
                        if ui.get_app_mode() == 1 {
                            refresh_gallery(&w, &mut st, 0);
                        } else {
                            refresh_filmstrip(&w, &mut st, 0);
                        }
                    }
                    ui.set_show_rename(false);
                    set_status(&w, format!("Renamed to {display_name}"));
                }
                Err(err) => {
                    ui.set_rename_error(SharedString::from(err));
                }
            }
        });
    }
    // Delete (respects Settings confirm_delete toggle!)
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_request_delete(move || {
            let ask = s.lock().ok().is_none_or(|st| st.prefs.confirm_delete);
            if let Ok(mut st) = s.lock() {
                st.delete_target_path = st.current_path();
            }
            if let Some(ui) = w.upgrade() {
                if ask {
                    ui.set_confirm_delete(true);
                } else {
                    perform_delete(&w, &s);
                }
            }
        });
    }
    // Synchronous Gallery/Viewer right-click menu dispatcher (always targets right-clicked idx!)
    {
        let (w, s) = (weak.clone(), Arc::clone(state));
        ui.on_image_menu_action(move |action, idx| {
            let target_path = {
                let Ok(st) = s.lock() else { return };
                if idx >= 0 {
                    usize::try_from(idx)
                        .ok()
                        .and_then(|i| st.folder_items.get(i).map(|e| e.path.clone()))
                } else {
                    st.current_path()
                }
            };
            let Some(path) = target_path else { return };
            match action.as_str() {
                "edit" => {
                    let same = s
                        .lock()
                        .is_ok_and(|st| st.active_path.as_ref() == Some(&path));
                    if !same {
                        request_load(&w, &s, &path, false);
                    }
                    if let Some(ui) = w.upgrade() {
                        ui.invoke_set_mode(2);
                    }
                }
                "fav" => {
                    let now_fav = if let Ok(mut st) = s.lock() {
                        let key = path.to_string_lossy().into_owned();
                        let res = if st.prefs.favorites.remove(&key) {
                            false
                        } else {
                            st.prefs.favorites.insert(key);
                            true
                        };
                        st.prefs.save();
                        if st.active_path.as_ref() == Some(&path)
                            && let Some(ui) = w.upgrade()
                        {
                            ui.set_is_favorite(res);
                        }
                        if let Some(ui) = w.upgrade() {
                            if ui.get_app_mode() == 1 {
                                refresh_gallery(&w, &mut st, 0);
                            } else {
                                refresh_filmstrip(&w, &mut st, 0);
                            }
                        }
                        Some(res)
                    } else {
                        None
                    };
                    if let Some(f) = now_fav {
                        set_status(
                            &w,
                            if f {
                                "Added to Favorites"
                            } else {
                                "Removed from Favorites"
                            },
                        );
                    }
                }
                "rotate" => {
                    let same = s
                        .lock()
                        .is_ok_and(|st| st.active_path.as_ref() == Some(&path));
                    if !same {
                        request_load(&w, &s, &path, false);
                    }
                    if let Some(ui) = w.upgrade() {
                        ui.invoke_rotate_right();
                    }
                }
                "copy_image" => {
                    let same = s
                        .lock()
                        .is_ok_and(|st| st.active_path.as_ref() == Some(&path));
                    if same {
                        if let Some(ui) = w.upgrade() {
                            ui.invoke_copy_image();
                        }
                    } else if !privacy::is_cloud_placeholder(&path)
                        && let Ok(d) = decode_file(&path)
                    {
                        match copy_rgba_to_clipboard(d.width, d.height, &d.rgba) {
                            Ok(()) => set_status(&w, "Image copied to clipboard"),
                            Err(e) => set_status(&w, format!("Copy failed: {e}")),
                        }
                    }
                }
                "copy_path" => match copy_text_to_clipboard(&path.to_string_lossy()) {
                    Ok(()) => set_status(&w, "Path copied"),
                    Err(e) => set_status(&w, format!("Copy failed: {e}")),
                },
                "reveal" => {
                    if let Err(e) = reveal_in_explorer(&path) {
                        set_status(&w, format!("Explorer error: {e}"));
                    }
                }
                "info" => {
                    let same = s
                        .lock()
                        .is_ok_and(|st| st.active_path.as_ref() == Some(&path));
                    if !same {
                        request_load(&w, &s, &path, false);
                    }
                    if let Some(ui) = w.upgrade() {
                        ui.set_show_info(true);
                        if ui.get_info_tab() == 1 {
                            trigger_forensic_if_needed(&w, &s);
                        }
                    }
                }
                "delete" => {
                    let ask = s.lock().ok().is_none_or(|st| st.prefs.confirm_delete);
                    if let Ok(mut st) = s.lock() {
                        st.delete_target_path = Some(path);
                    }
                    if let Some(ui) = w.upgrade() {
                        if ask {
                            ui.set_confirm_delete(true);
                        } else {
                            perform_delete(&w, &s);
                        }
                    }
                }
                _ => {}
            }
        });
    }
    let (w, s) = (weak, Arc::clone(state));
    ui.on_confirm_delete_yes(move || perform_delete(&w, &s));
}

#[allow(clippy::too_many_lines)]
fn perform_delete(w: &Weak<MainWindow>, s: &Arc<Mutex<AppState>>) {
    let deleted = {
        let Ok(mut st) = s.lock() else { return };
        let Some(path) = st.delete_target_path.take().or_else(|| st.current_path()) else {
            return;
        };
        let was_active = st.active_path.as_ref() == Some(&path);
        match move_to_recycle_bin(&path) {
            Ok(()) => {
                let removed_idx = st.folder_items.iter().position(|e| e.path == path);
                if let Some(idx) = removed_idx {
                    st.folder_items.remove(idx);
                }
                st.thumbs.remove(&path);
                UI_THUMB_IMAGES.with(|c| {
                    c.borrow_mut().remove(&path);
                });
                UI_THUMB_ORDER.with(|o| o.borrow_mut().retain(|p| p != &path));
                let next_path = if was_active {
                    if let Some(idx) = removed_idx {
                        st.folder_items
                            .get(idx.min(st.folder_items.len().saturating_sub(1)))
                            .map(|e| e.path.clone())
                    } else {
                        st.folder_items.first().map(|e| e.path.clone())
                    }
                } else {
                    st.current_index = st
                        .active_path
                        .as_ref()
                        .and_then(|ap| st.folder_items.iter().position(|e| &e.path == ap));
                    st.active_path.clone()
                };
                if was_active && next_path.is_none() {
                    st.active_path = None;
                    st.base_image = None;
                    st.display_bitmap = None;
                    st.layer_stack = None;
                    st.current_index = None;
                    st.preview_rgba.clear();
                    st.preview_w = 0;
                    st.preview_h = 0;
                    st.forensic_report = None;
                    st.forensic_for_path = None;
                    UI_DISPLAY_CACHE.with(|c| *c.borrow_mut() = None);
                    UI_FULL_CACHE.with(|c| *c.borrow_mut() = None);
                }
                Ok((was_active, next_path))
            }
            Err(e) => Err(e),
        }
    };
    if let Some(ui) = w.upgrade() {
        ui.set_confirm_delete(false);
    }
    match deleted {
        Ok((true, Some(next))) => {
            set_status(w, "Moved to Recycle Bin");
            request_load(w, s, &next, false);
        }
        Ok((true, None)) => {
            if let Some(ui) = w.upgrade() {
                ui.set_has_image(false);
                ui.set_is_favorite(false);
                ui.set_file_name(SharedString::from(""));
                ui.set_file_path(SharedString::from(""));
                ui.set_file_path_display(SharedString::from(""));
                ui.set_window_title(SharedString::from("RustyPhotos"));
                ui.set_folder_position(SharedString::from(""));
                ui.set_can_navigate(false);
                ui.set_editor_can_undo(false);
                ui.set_editor_can_redo(false);
                ui.set_editor_layer_rows(ModelRc::default());
                ui.set_editor_history_steps(ModelRc::default());
            }
            if let Ok(mut st) = s.lock() {
                if w.upgrade().is_some_and(|u| u.get_app_mode() == 1) {
                    refresh_gallery(w, &mut st, 0);
                } else {
                    refresh_filmstrip(w, &mut st, 0);
                }
            }
            set_status(w, "Moved to Recycle Bin");
        }
        Ok((false, _)) => {
            if let Ok(mut st) = s.lock()
                && let Some(ui) = w.upgrade()
            {
                let len = st.folder_items.len();
                let pos = st
                    .current_index
                    .map_or_else(String::new, |i| format!("{} / {len}", i + 1));
                ui.set_folder_position(SharedString::from(pos));
                ui.set_can_navigate(len > 1);
                if ui.get_app_mode() == 1 {
                    refresh_gallery(w, &mut st, 0);
                } else {
                    refresh_filmstrip(w, &mut st, 0);
                }
            }
            set_status(w, "Moved to Recycle Bin");
        }
        Err(e) => set_status(w, format!("Delete failed: {e}")),
    }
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
                if ui.get_app_mode() == 2 && st.layer_stack.is_some() {
                    v180_handlers::push_active_layer_view(&w, &st);
                } else {
                    render_current_view(&ui, &mut st);
                }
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
                if ui.get_app_mode() == 2 && st.layer_stack.is_some() {
                    v180_handlers::push_active_layer_view(&w, &st);
                } else {
                    render_current_view(&ui, &mut st);
                }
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
                if ui.get_app_mode() == 2 && st.layer_stack.is_some() {
                    v180_handlers::push_active_layer_view(&w, &st);
                } else {
                    render_current_view(&ui, &mut st);
                }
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
                if ui.get_app_mode() == 2 && st.layer_stack.is_some() {
                    v180_handlers::push_active_layer_view(&w, &st);
                } else {
                    render_current_view(&ui, &mut st);
                }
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
                if ui.get_app_mode() == 2 && st.layer_stack.is_some() {
                    v180_handlers::push_active_layer_view(&w, &st);
                } else {
                    render_current_view(&ui, &mut st);
                }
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
                if ui.get_app_mode() == 2 && st.layer_stack.is_some() {
                    v180_handlers::push_active_layer_view(&w, &st);
                } else {
                    render_current_view(&ui, &mut st);
                }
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
                if ui.get_app_mode() == 2 && st.layer_stack.is_some() {
                    v180_handlers::push_active_layer_view(&w, &st);
                } else {
                    render_current_view(&ui, &mut st);
                }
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
                if ui.get_app_mode() == 2 && st.layer_stack.is_some() {
                    v180_handlers::push_active_layer_view(&w, &st);
                } else {
                    render_current_view(&ui, &mut st);
                }
                set_status(&w, "All edits reset");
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
                if ui.get_app_mode() == 2 && st.layer_stack.is_some() {
                    v180_handlers::push_active_layer_view(&w, &st);
                } else {
                    render_current_view(&ui, &mut st);
                }
            }
        });
    }
    let (w, s) = (weak, Arc::clone(state));
    ui.on_edit_save_copy(move || {
        let save_info = s.lock().ok().and_then(|st| {
            let cur = st.current_path()?;
            let (bw, bh, brgba) = if let Some(ls) = &st.layer_stack {
                (ls.width, ls.height, ls.composite_rgba())
            } else {
                let d = st.base_image.as_ref()?;
                (d.width, d.height, d.rgba.clone())
            };
            let stem = cur.file_stem()?.to_string_lossy().into_owned();
            let orig_ext = cur
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .filter(|e| {
                    matches!(
                        e.as_str(),
                        "png" | "jpg" | "jpeg" | "webp" | "tif" | "tiff" | "bmp"
                    )
                })
                .unwrap_or_else(|| "png".to_owned());
            let default_name = format!("{stem}_edited.{orig_ext}");
            Some((
                cur.parent().map(Path::to_path_buf),
                default_name,
                bw,
                bh,
                brgba,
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
            .add_filter("WebP Image", &["webp"])
            .add_filter("TIFF Image", &["tif", "tiff"])
            .add_filter("BMP Image", &["bmp"]);
        if let Some(d) = dir {
            dialog = dialog.set_directory(d);
        }
        if let Some(dest) = dialog.save_file() {
            let (ew, eh, ergba) = apply_edits(bw, bh, &brgba, &edits);
            match save_rgba_copy(&dest, ew, eh, &ergba) {
                Ok(()) => set_status(
                    &w,
                    format!(
                        "Saved copy: {}",
                        dest.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    ),
                ),
                Err(e) => set_status(&w, format!("Save failed: {e}")),
            }
        }
    });

    // Save edited photo in its ORIGINAL format after user confirmation, keeping a .bak backup!
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_edit_save_original(move || {
        let save_info = s.lock().ok().and_then(|st| {
            let cur = st.current_path()?;
            let (bw, bh, brgba) = if let Some(ls) = &st.layer_stack {
                (ls.width, ls.height, ls.composite_rgba())
            } else {
                let d = st.base_image.as_ref()?;
                (d.width, d.height, d.rgba.clone())
            };
            Some((cur.clone(), bw, bh, brgba, st.edits.clone()))
        });
        let Some((orig_path, bw, bh, brgba, edits)) = save_info else {
            return;
        };
        let ext = orig_path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let writable = matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "tif" | "tiff" | "bmp"
        );
        let target_path = if writable {
            orig_path.clone()
        } else {
            orig_path.with_extension("png")
        };
        let (ew, eh, ergba) = apply_edits(bw, bh, &brgba, &edits);
        if writable {
            // Keep a backup next to the original before overwriting.
            let mut backup_os = orig_path.as_os_str().to_os_string();
            backup_os.push(".bak");
            let backup_path = PathBuf::from(backup_os);
            if !backup_path.exists()
                && let Err(e) = std::fs::copy(&orig_path, &backup_path)
            {
                set_status(&w, format!("Backup failed (original untouched): {e}"));
                return;
            }
            let tmp_name = format!(
                ".{}.rustyphotos-tmp.{ext}",
                orig_path
                    .file_stem()
                    .map_or_else(|| "image".to_owned(), |n| n.to_string_lossy().into_owned())
            );
            let tmp_path = orig_path.with_file_name(tmp_name);
            if let Err(e) = save_rgba_copy(&tmp_path, ew, eh, &ergba) {
                let _ = std::fs::remove_file(&tmp_path);
                set_status(&w, format!("Save failed (original untouched): {e}"));
                return;
            }
            if let Err(e) = std::fs::rename(&tmp_path, &orig_path) {
                let _ = std::fs::remove_file(&tmp_path);
                set_status(&w, format!("Replace failed (original untouched): {e}"));
                return;
            }
            let name = orig_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            set_status(&w, format!("Saved {name} (backup kept as {name}.bak)"));
        } else {
            match save_rgba_copy(&target_path, ew, eh, &ergba) {
                Ok(()) => set_status(
                    &w,
                    format!(
                        "Read-only format (.{ext}) — saved as {}",
                        target_path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    ),
                ),
                Err(e) => set_status(&w, format!("Save failed: {e}")),
            }
        }
    });
}

#[allow(clippy::too_many_lines)]
fn main() -> Result<()> {
    let initial_arg = std::env::args_os().nth(1).map(PathBuf::from);
    // Decode-first: begin reading & decoding (plus fast display downscale) before MainWindow::new().
    let early_cancel = CancelToken::new();
    let early_decode = initial_arg
        .clone()
        .filter(|p| p.exists() && !privacy::is_cloud_placeholder(p))
        .map(|path| {
            let cancel_worker = early_cancel.clone();
            thread::Builder::new()
                .name("rustyphotos-early-decode".to_owned())
                .spawn(move || {
                    let bytes = std::fs::read(&path);
                    let thumb = bytes
                        .as_ref()
                        .ok()
                        .and_then(|b| decode_fast_preview_from_bytes(b));
                    if cancel_worker.is_cancelled() {
                        return (
                            path.clone(),
                            None,
                            Err(rustyphotos_codec::CodecError::Io {
                                path,
                                source: std::io::Error::new(
                                    std::io::ErrorKind::Interrupted,
                                    "cancelled",
                                ),
                            }),
                        );
                    }
                    let res = match bytes {
                        Ok(b) => {
                            let size = u64::try_from(b.len()).unwrap_or(u64::MAX);
                            let hint = rustyphotos_codec::format_from_path(&path);
                            rustyphotos_codec::decode_bytes(&path, hint, &b, size).map(|d| {
                                let disp = build_display_bitmap(&d);
                                (d, disp)
                            })
                        }
                        Err(e) => Err(rustyphotos_codec::CodecError::Io {
                            path: path.clone(),
                            source: e,
                        }),
                    };
                    (path, thumb, res)
                })
        });

    let prefs = LocalPrefs::load();
    let dark_resolved = prefs.theme_mode.resolves_dark();
    let (eff_dark, _, _) = resolve_chrome_colors(&prefs, dark_resolved);

    // Instant-launch default (~109 ms cold start vs ~1.4 s DX12/wgpu shader/dGPU wake-up).
    // Respects explicit SLINT_BACKEND override if user requests GPU rendering.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        let _ = slint::BackendSelector::new()
            .backend_name("winit".to_owned())
            .renderer_name("software".to_owned())
            .select();
    }

    let ui = MainWindow::new()?;
    sync_settings_to_ui(&ui, &prefs, dark_resolved);
    ui.set_dark_mode(eff_dark);

    let state = Arc::new(Mutex::new(AppState::new(prefs, eff_dark)));
    if let Ok(st) = state.lock() {
        ui.set_gallery_sort(st.filter.sort_by);
        ui.set_gallery_sort_desc(st.filter.sort_desc);
    }
    let _ = GLOBAL_STATE.set(Arc::clone(&state));
    let slideshow_timer = Rc::new(Timer::default());
    wire_all(&ui, &state, &slideshow_timer);

    if let Some(Ok(handle)) = early_decode {
        let weak = ui.as_weak();
        let state_bg = Arc::clone(&state);
        let early_t0 = std::time::Instant::now();
        if let Some(p) = initial_arg.as_ref() {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let p_str = p.to_string_lossy();
            ui.set_file_name(SharedString::from(&name));
            ui.set_file_path(SharedString::from(p_str.as_ref()));
            ui.set_file_path_display(SharedString::from(format_display_path(p_str.as_ref())));
            ui.set_window_title(SharedString::from(format!("{name} — RustyPhotos")));
            ui.set_loading(true);
            if let Ok(mut st) = state.lock() {
                st.active_path = Some(p.clone());
                st.active_cancel = Some(early_cancel.clone());
            }
            spawn_async_folder_scan(&weak, &state, p);
        }
        let deliver_cancel = early_cancel;
        let _ = thread::Builder::new()
            .name("rustyphotos-early-deliver".to_owned())
            .spawn(move || {
                if let Ok((path, thumb, result)) = handle.join() {
                    if deliver_cancel.is_cancelled() {
                        return;
                    }
                    if let Some((tw, th, trgba)) = thumb {
                        let w_thumb = weak.clone();
                        let s_thumb = Arc::clone(&state_bg);
                        let p_thumb = path.clone();
                        let c_thumb = deliver_cancel.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if !c_thumb.is_cancelled()
                                && s_thumb
                                    .lock()
                                    .is_ok_and(|st| st.active_path.as_ref() == Some(&p_thumb))
                                && let Some(ui) = w_thumb.upgrade()
                                && ui.get_loading()
                            {
                                ui.set_current_image(to_slint_img(tw, th, &trgba));
                                ui.set_has_image(true);
                            }
                        });
                    }
                    let _ = slint::invoke_from_event_loop(move || {
                        if deliver_cancel.is_cancelled()
                            || state_bg
                                .lock()
                                .ok()
                                .is_none_or(|st| st.active_path.as_ref() != Some(&path))
                        {
                            return;
                        }
                        match result {
                            Ok((decoded, display)) => {
                                apply_decoded_image(&weak, &state_bg, &path, decoded, display);
                                if let Ok(log_p) = std::env::var("RUSTYPHOTOS_BENCH_LOG") {
                                    let _ = std::fs::write(
                                        log_p,
                                        format!(
                                            "FIRST_PIXEL_MS={}\n",
                                            early_t0.elapsed().as_millis()
                                        ),
                                    );
                                }
                            }
                            Err(err) => {
                                if let Some(ui) = weak.upgrade() {
                                    ui.set_loading(false);
                                    ui.set_has_image(false);
                                    ui.set_error_message(SharedString::from(err.to_string()));
                                }
                            }
                        }
                    });
                }
            });
    } else if let Some(p) = initial_arg.as_ref()
        && privacy::is_cloud_placeholder(p)
    {
        ui.set_error_message(SharedString::from(
            "Skipped online-only cloud placeholder (OneDrive) to preserve zero automatic network access. Make file available locally first.",
        ));
    }

    // Sync native Windows 11 DWM titlebar color, corners & Mica/Acrylic once HWND is mapped.
    for delay in [120_u64, 450, 950] {
        let s_chrome = Arc::clone(&state);
        Timer::single_shot(Duration::from_millis(delay), move || {
            if let Ok(st) = s_chrome.lock() {
                let (eff_dark, cap_rgb, txt_rgb) =
                    resolve_chrome_colors(&st.prefs, st.dark_resolved);
                win32_dwm::apply_window_chrome(
                    eff_dark,
                    cap_rgb,
                    txt_rgb,
                    st.prefs.glass_mode,
                    st.prefs.corner_radius,
                );
            }
        });
    }

    ui.run()?;
    Ok(())
}

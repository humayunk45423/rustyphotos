//! `RustyPhotos` desktop viewer entry point (Phase 1 v0.1).
//!
//! Offline-first, non-destructive: all decoding happens on a background thread
//! so the UI thread never blocks (`AGENTS.md` rule #4).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::Result;
use rustyphotos_codec::{DecodedImage, decode_file, format_label, is_supported_extension};
use rustyphotos_contracts::CancelToken;
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, SharedString, Weak};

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
use generated_ui::MainWindow;

struct ViewerState {
    folder_items: Vec<PathBuf>,
    current_index: Option<usize>,
    base_image: Option<DecodedImage>,
    zoom: f32,
    rotation_steps: u8, // 0, 1, 2, 3 (x90 deg CW)
    flip_h: bool,
    active_cancel: Option<CancelToken>,
}

impl Default for ViewerState {
    fn default() -> Self {
        Self {
            folder_items: Vec::new(),
            current_index: None,
            base_image: None,
            zoom: 1.0,
            rotation_steps: 0,
            flip_h: false,
            active_cancel: None,
        }
    }
}

fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    #[allow(clippy::cast_precision_loss)]
    let b = bytes as f64;
    if b >= MIB {
        format!("{:.2} MB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

fn list_sibling_images(path: &Path) -> Vec<PathBuf> {
    let Some(parent) = path.parent() else {
        return vec![path.to_path_buf()];
    };
    let Ok(entries) = fs::read_dir(parent) else {
        return vec![path.to_path_buf()];
    };
    let mut items: Vec<PathBuf> = entries
        .filter_map(core::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_supported_extension(p))
        .collect();
    items.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    });
    if items.is_empty() {
        items.push(path.to_path_buf());
    }
    items
}

fn transform_rgba(img: &DecodedImage, rotation_steps: u8, flip_h: bool) -> (u32, u32, Vec<u8>) {
    let sw = img.width as usize;
    let sh = img.height as usize;
    if rotation_steps == 0 && !flip_h {
        return (img.width, img.height, img.rgba.clone());
    }

    let (dw, dh) = if rotation_steps % 2 == 1 {
        (sh, sw)
    } else {
        (sw, sh)
    };
    let mut out = vec![0_u8; dw * dh * 4];

    for sy in 0..sh {
        for sx in 0..sw {
            let fx = if flip_h { sw - 1 - sx } else { sx };
            let (dx, dy) = match rotation_steps % 4 {
                1 => (sh - 1 - sy, fx),
                2 => (sw - 1 - fx, sh - 1 - sy),
                3 => (sy, sw - 1 - fx),
                _ => (fx, sy),
            };
            let src_idx = (sy * sw + sx) * 4;
            let dst_idx = (dy * dw + dx) * 4;
            if let (Some(src), Some(dst)) = (
                img.rgba.get(src_idx..src_idx + 4),
                out.get_mut(dst_idx..dst_idx + 4),
            ) {
                dst.copy_from_slice(src);
            }
        }
    }

    let out_w = u32::try_from(dw).unwrap_or(img.width);
    let out_h = u32::try_from(dh).unwrap_or(img.height);
    (out_w, out_h, out)
}

fn apply_transformed_image(ui: &MainWindow, state: &ViewerState) {
    let Some(decoded) = state.base_image.as_ref() else {
        return;
    };
    let (w, h, rgba) = transform_rgba(decoded, state.rotation_steps, state.flip_h);
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, w, h);
    ui.set_current_image(Image::from_rgba8(buffer));
    ui.set_image_dimensions(SharedString::from(format!("{w} × {h} px")));
    ui.set_flip_h(state.flip_h);
    ui.set_rotation_deg(i32::from(state.rotation_steps) * 90);
}

fn update_zoom_ui(ui: &MainWindow, zoom: f32) {
    ui.set_zoom_factor(zoom);
    let pct = (zoom * 100.0).round();
    if (zoom - 1.0).abs() < 0.01 {
        ui.set_zoom_label(SharedString::from("Fit"));
    } else {
        ui.set_zoom_label(SharedString::from(format!("{pct:.0}%")));
    }
}

fn request_load(
    weak_ui: &Weak<MainWindow>,
    state_arc: &Arc<Mutex<ViewerState>>,
    path: PathBuf,
    refresh_folder: bool,
) {
    let cancel = CancelToken::new();
    let (folder_pos, can_nav) = {
        let Ok(mut st) = state_arc.lock() else {
            return;
        };
        if let Some(prev) = st.active_cancel.take() {
            prev.cancel();
        }
        if refresh_folder {
            st.folder_items = list_sibling_images(&path);
        }
        st.current_index = st.folder_items.iter().position(|p| p == &path);
        st.active_cancel = Some(cancel.clone());
        let len = st.folder_items.len();
        let pos = st
            .current_index
            .map_or_else(String::new, |idx| format!("{} / {len}", idx + 1));
        (pos, len > 1)
    };

    if let Some(ui) = weak_ui.upgrade() {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        ui.set_loading(true);
        ui.set_error_message(SharedString::from(""));
        ui.set_file_name(SharedString::from(&name));
        ui.set_file_path(SharedString::from(path.to_string_lossy().as_ref()));
        ui.set_window_title(SharedString::from(format!("{name} — RustyPhotos")));
        ui.set_folder_position(SharedString::from(folder_pos));
        ui.set_can_navigate(can_nav);
    }

    let weak_for_thread = weak_ui.clone();
    let state_for_main = Arc::clone(state_arc);
    let _ = thread::Builder::new()
        .name("rustyphotos-decode".to_owned())
        .spawn(move || {
            let result = decode_file(&path);
            if cancel.is_cancelled() {
                return;
            }
            let _ = slint::invoke_from_event_loop(move || {
                if cancel.is_cancelled() {
                    return;
                }
                let Some(ui) = weak_for_thread.upgrade() else {
                    return;
                };
                ui.set_loading(false);
                match result {
                    Ok(decoded) => {
                        let camera = match (
                            decoded.metadata.camera_make.as_deref(),
                            decoded.metadata.camera_model.as_deref(),
                        ) {
                            (Some(mk), Some(md)) => format!("{mk} {md}"),
                            (None, Some(md)) => md.to_owned(),
                            (Some(mk), None) => mk.to_owned(),
                            (None, None) => "—".to_owned(),
                        };
                        ui.set_file_format(SharedString::from(format_label(decoded.format)));
                        ui.set_file_size(SharedString::from(format_bytes(decoded.file_size_bytes)));
                        ui.set_camera_info(SharedString::from(camera));
                        ui.set_orientation_info(SharedString::from(format!(
                            "{:?}",
                            decoded.metadata.orientation
                        )));
                        ui.set_has_image(true);

                        if let Ok(mut st) = state_for_main.lock() {
                            st.rotation_steps = 0;
                            st.flip_h = false;
                            st.zoom = 1.0;
                            st.base_image = Some(decoded);
                            update_zoom_ui(&ui, 1.0);
                            apply_transformed_image(&ui, &st);
                        }
                    }
                    Err(err) => {
                        ui.set_has_image(false);
                        ui.set_error_message(SharedString::from(err.to_string()));
                    }
                }
            });
        });
}

fn step_image(weak_ui: &Weak<MainWindow>, state_arc: &Arc<Mutex<ViewerState>>, delta: isize) {
    let target = {
        let Ok(st) = state_arc.lock() else {
            return;
        };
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
            st.folder_items.get(next).cloned()
        }
    };
    if let Some(path) = target {
        request_load(weak_ui, state_arc, path, false);
    }
}

fn wire_callbacks(ui: &MainWindow, state: &Arc<Mutex<ViewerState>>) {
    wire_navigation_callbacks(ui, state);
    wire_view_callbacks(ui, state);
}

fn wire_navigation_callbacks(ui: &MainWindow, state: &Arc<Mutex<ViewerState>>) {
    let weak = ui.as_weak();

    {
        let weak = weak.clone();
        let state = Arc::clone(state);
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
                request_load(&weak, &state, path, true);
            }
        });
    }
    {
        let weak = weak.clone();
        let state = Arc::clone(state);
        ui.on_prev_image(move || step_image(&weak, &state, -1));
    }
    {
        let weak = weak.clone();
        let state = Arc::clone(state);
        ui.on_next_image(move || step_image(&weak, &state, 1));
    }
    {
        let weak = weak.clone();
        ui.on_toggle_info(move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_show_info(!ui.get_show_info());
            }
        });
    }
    ui.on_toggle_theme(move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_dark_mode(!ui.get_dark_mode());
        }
    });
}

fn wire_view_callbacks(ui: &MainWindow, state: &Arc<Mutex<ViewerState>>) {
    let weak = ui.as_weak();

    {
        let weak = weak.clone();
        let state = Arc::clone(state);
        ui.on_zoom_in(move || {
            if let Some(ui) = weak.upgrade()
                && let Ok(mut st) = state.lock()
            {
                st.zoom = (st.zoom * 1.25).min(8.0);
                update_zoom_ui(&ui, st.zoom);
            }
        });
    }
    {
        let weak = weak.clone();
        let state = Arc::clone(state);
        ui.on_zoom_out(move || {
            if let Some(ui) = weak.upgrade()
                && let Ok(mut st) = state.lock()
            {
                st.zoom = (st.zoom / 1.25).max(0.1);
                update_zoom_ui(&ui, st.zoom);
            }
        });
    }
    {
        let weak = weak.clone();
        let state = Arc::clone(state);
        ui.on_zoom_fit(move || {
            if let Some(ui) = weak.upgrade()
                && let Ok(mut st) = state.lock()
            {
                st.zoom = 1.0;
                update_zoom_ui(&ui, st.zoom);
            }
        });
    }
    {
        let weak = weak.clone();
        let state = Arc::clone(state);
        ui.on_zoom_actual(move || {
            if let Some(ui) = weak.upgrade()
                && let Ok(mut st) = state.lock()
                && let Some(img) = st.base_image.as_ref()
            {
                let win = ui.window().size();
                #[allow(clippy::cast_precision_loss)]
                let vw = (win.width as f32).max(1.0);
                #[allow(clippy::cast_precision_loss)]
                let vh = (win.height.saturating_sub(80) as f32).max(1.0);
                let (iw, ih) = if st.rotation_steps % 2 == 1 {
                    #[allow(clippy::cast_precision_loss)]
                    (img.height as f32, img.width as f32)
                } else {
                    #[allow(clippy::cast_precision_loss)]
                    (img.width as f32, img.height as f32)
                };
                let fit_scale = (vw / iw.max(1.0)).min(vh / ih.max(1.0));
                st.zoom = (1.0 / fit_scale.max(0.01)).clamp(0.1, 16.0);
                update_zoom_ui(&ui, st.zoom);
            }
        });
    }
    {
        let weak = weak.clone();
        let state = Arc::clone(state);
        ui.on_rotate_left(move || {
            if let Some(ui) = weak.upgrade()
                && let Ok(mut st) = state.lock()
            {
                st.rotation_steps = (st.rotation_steps + 3) % 4;
                apply_transformed_image(&ui, &st);
            }
        });
    }
    {
        let weak = weak.clone();
        let state = Arc::clone(state);
        ui.on_rotate_right(move || {
            if let Some(ui) = weak.upgrade()
                && let Ok(mut st) = state.lock()
            {
                st.rotation_steps = (st.rotation_steps + 1) % 4;
                apply_transformed_image(&ui, &st);
            }
        });
    }
    let state = Arc::clone(state);
    ui.on_toggle_flip_h(move || {
        if let Some(ui) = weak.upgrade()
            && let Ok(mut st) = state.lock()
        {
            st.flip_h = !st.flip_h;
            apply_transformed_image(&ui, &st);
        }
    });
}

fn main() -> Result<()> {
    let ui = MainWindow::new()?;
    let state = Arc::new(Mutex::new(ViewerState::default()));
    wire_callbacks(&ui, &state);

    if let Some(arg) = std::env::args_os().nth(1) {
        let path = PathBuf::from(arg);
        if path.exists() {
            request_load(&ui.as_weak(), &state, path, true);
        }
    }

    ui.run()?;
    Ok(())
}

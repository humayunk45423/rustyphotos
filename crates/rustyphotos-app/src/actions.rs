//! Desktop shell actions: folder listing, clipboard copy, Explorer reveal, and Recycle Bin delete.

use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use rustyphotos_codec::is_decodable_now;

/// Metadata cached per folder entry for fast gallery filtering and sorting.
#[derive(Debug, Clone)]
pub struct FolderEntry {
    /// Absolute path to the image file.
    pub path: PathBuf,
    /// Display file name.
    pub name: String,
    /// Lowercased file name for fast search matching.
    pub name_lower: String,
    /// File size in bytes.
    pub size_bytes: u64,
    /// File modification timestamp.
    pub modified: SystemTime,
}

/// Lists supported image files in `dir`, sorted by `sort_mode` (`0` Name, `1` Size, `2` Date).
pub fn scan_folder(dir: &Path, sort_mode: i32) -> Vec<FolderEntry> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items: Vec<FolderEntry> = entries
        .filter_map(core::result::Result::ok)
        .filter_map(|e| {
            let path = e.path();
            if !path.is_file() || !is_decodable_now(&path) {
                return None;
            }
            let meta = e.metadata().ok()?;
            let name = path.file_name()?.to_string_lossy().into_owned();
            let name_lower = name.to_ascii_lowercase();
            Some(FolderEntry {
                path,
                name,
                name_lower,
                size_bytes: meta.len(),
                modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            })
        })
        .collect();
    sort_entries(&mut items, sort_mode);
    items
}

/// Re-sorts folder entries in place (`0` Name, `1` Size desc, `2` Date desc).
pub fn sort_entries(items: &mut [FolderEntry], sort_mode: i32) {
    match sort_mode {
        1 => items.sort_by(|a, b| {
            b.size_bytes
                .cmp(&a.size_bytes)
                .then_with(|| a.name_lower.cmp(&b.name_lower))
        }),
        2 => items.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.name_lower.cmp(&b.name_lower))
        }),
        _ => items.sort_by(|a, b| a.name_lower.cmp(&b.name_lower)),
    }
}

/// Copies an RGBA8 image bitmap to the Windows clipboard.
pub fn copy_rgba_to_clipboard(width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    let img = arboard::ImageData {
        width: width as usize,
        height: height as usize,
        bytes: Cow::Borrowed(rgba),
    };
    cb.set_image(img).map_err(|e| e.to_string())
}

/// Copies plain text (such as a file path) to the Windows clipboard.
pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text.to_owned()).map_err(|e| e.to_string())
}

/// Opens Windows File Explorer with the specified file selected.
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg("/select,")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let target = path.parent().unwrap_or(path);
        open::that(target).map_err(|e| e.to_string())
    }
}

/// Moves a file safely to the Windows Recycle Bin (never permanent delete).
pub fn move_to_recycle_bin(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| e.to_string())
}

/// Formats bytes into a concise human-readable label.
pub fn format_bytes(bytes: u64) -> String {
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

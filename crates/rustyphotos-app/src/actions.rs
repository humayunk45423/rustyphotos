//! Desktop shell actions: Windows Explorer sort/group/filter, safe rename,
//! clipboard copy, Explorer reveal, and Recycle Bin delete.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use rustyphotos_codec::{SidecarMeta, is_decodable_now};

/// Metadata cached per folder entry for fast Explorer-grade gallery sort/group/filter.
#[derive(Debug, Clone)]
pub struct FolderEntry {
    /// Absolute path to the image file.
    pub path: PathBuf,
    /// Display file name.
    pub name: String,
    /// Lowercased file name for fast search matching.
    pub name_lower: String,
    /// Uppercased file extension (e.g., `"JPEG"`, `"PNG"`).
    pub ext_label: String,
    /// File size in bytes.
    pub size_bytes: u64,
    /// File modification timestamp.
    pub modified: SystemTime,
    /// File creation timestamp.
    pub created: SystemTime,
}

/// Advanced Gallery filter parameters.
#[derive(Debug, Clone)]
pub struct GalleryFilter {
    /// Substring filename match (case-insensitive).
    pub query: String,
    /// Only favorited files.
    pub favorites_only: bool,
    /// Format filter (`0=All`, `1=JPEG`, `2=PNG`, `3=WebP`, `4=GIF`, `5=BMP/TIFF`).
    pub format_filter: i32,
    /// Size bucket filter (`0=Any`, `1=<1MB`, `2=1–5MB`, `3=>5MB`).
    pub size_filter: i32,
    /// Optional comma-separated custom extension filter (e.g. `"png, webp"`).
    pub custom_exts: String,
    /// Optional minimum file size in KB (`0` = no limit).
    pub min_kb: u64,
    /// Optional maximum file size in KB (`0` = no limit).
    pub max_kb: u64,
    /// Explorer Sort By (`0=Name`, `1=Date Modified`, `2=Date Created`, `3=Size`, `4=Type`).
    pub sort_by: i32,
    /// Sort direction (`false=Ascending`, `true=Descending`).
    pub sort_desc: bool,
    /// Explorer Group By (`0=None`, `1=Date (Month)`, `2=File Type`, `3=Size Bucket`, `4=Favorites`).
    pub group_by: i32,
}

impl Default for GalleryFilter {
    fn default() -> Self {
        Self {
            query: String::new(),
            favorites_only: false,
            format_filter: 0,
            size_filter: 0,
            custom_exts: String::new(),
            min_kb: 0,
            max_kb: 0,
            // Default: Date Created, latest on top.
            sort_by: 2,
            sort_desc: true,
            group_by: 0,
        }
    }
}

/// Lists decodable image files in `dir`, sorted by `sort_by`/`sort_desc`.
pub fn scan_folder(dir: &Path, sort_by: i32, sort_desc: bool) -> Vec<FolderEntry> {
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
            let ext_raw = path
                .extension()
                .and_then(|x| x.to_str())
                .map(str::to_ascii_uppercase)
                .unwrap_or_default();
            let ext_label = match ext_raw.as_str() {
                "JPG" | "JPEG" | "JPE" | "JFIF" => "JPEG".to_owned(),
                "TIF" | "TIFF" => "TIFF".to_owned(),
                other => other.to_owned(),
            };
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let created = meta.created().unwrap_or(modified);
            Some(FolderEntry {
                path,
                name,
                name_lower,
                ext_label,
                size_bytes: meta.len(),
                modified,
                created,
            })
        })
        .collect();
    sort_entries(&mut items, sort_by, sort_desc);
    items
}

/// Sorts folder entries using Windows Explorer sort options.
pub fn sort_entries(items: &mut [FolderEntry], sort_by: i32, desc: bool) {
    items.sort_by(|a, b| {
        let ord = match sort_by {
            1 => a
                .modified
                .cmp(&b.modified)
                .then_with(|| a.name_lower.cmp(&b.name_lower)),
            2 => a
                .created
                .cmp(&b.created)
                .then_with(|| a.name_lower.cmp(&b.name_lower)),
            3 => a
                .size_bytes
                .cmp(&b.size_bytes)
                .then_with(|| a.name_lower.cmp(&b.name_lower)),
            4 => a
                .ext_label
                .cmp(&b.ext_label)
                .then_with(|| a.name_lower.cmp(&b.name_lower)),
            _ => a.name_lower.cmp(&b.name_lower),
        };
        if desc { ord.reverse() } else { ord }
    });
}

/// Returns `true` when `entry` passes the active [`GalleryFilter`].
pub fn matches_filter(
    entry: &FolderEntry,
    filter: &GalleryFilter,
    favorites: &HashSet<String>,
) -> bool {
    const MB: u64 = 1024 * 1024;
    if filter.favorites_only && !favorites.contains(&entry.path.to_string_lossy().into_owned()) {
        return false;
    }
    if !filter.query.is_empty()
        && !entry
            .name_lower
            .contains(&filter.query.to_ascii_lowercase())
    {
        return false;
    }
    match filter.format_filter {
        1 if entry.ext_label != "JPEG" => return false,
        2 if entry.ext_label != "PNG" => return false,
        3 if entry.ext_label != "WEBP" => return false,
        4 if entry.ext_label != "GIF" => return false,
        5 if entry.ext_label != "BMP" && entry.ext_label != "TIFF" => return false,
        _ => {}
    }
    match filter.size_filter {
        1 if entry.size_bytes >= MB => return false,
        2 if entry.size_bytes < MB || entry.size_bytes > 5 * MB => return false,
        3 if entry.size_bytes <= 5 * MB => return false,
        _ => {}
    }
    if !filter.custom_exts.trim().is_empty() {
        let allowed: Vec<String> = filter
            .custom_exts
            .split([',', ';', ' '])
            .map(|s| s.trim().trim_start_matches('.').to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .map(|s| match s.as_str() {
                "JPG" | "JPE" | "JFIF" => "JPEG".to_owned(),
                "TIF" => "TIFF".to_owned(),
                _ => s,
            })
            .collect();
        if !allowed.is_empty() && !allowed.iter().any(|x| x == &entry.ext_label) {
            return false;
        }
    }
    if filter.min_kb > 0 && entry.size_bytes < filter.min_kb.saturating_mul(1024) {
        return false;
    }
    if filter.max_kb > 0 && entry.size_bytes > filter.max_kb.saturating_mul(1024) {
        return false;
    }
    true
}

/// Computes the Explorer-style group header label for `entry`.
pub fn group_label(entry: &FolderEntry, group_by: i32, is_fav: bool) -> String {
    const MB: u64 = 1024 * 1024;
    match group_by {
        1 => format_year_month(entry.modified),
        2 => entry.ext_label.clone(),
        3 => {
            if entry.size_bytes < MB {
                "Small (< 1 MB)".to_owned()
            } else if entry.size_bytes <= 5 * MB {
                "Medium (1–5 MB)".to_owned()
            } else {
                "Large (> 5 MB)".to_owned()
            }
        }
        4 => if is_fav { "Favorites" } else { "Other Photos" }.to_owned(),
        _ => String::new(),
    }
}

fn format_year_month(t: SystemTime) -> String {
    let secs = t
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0_i64, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let days = secs.div_euclid(86_400);
    // Howard Hinnant civil-from-days algorithm (exact Gregorian year & month).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    let month_name = match m {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        _ => "December",
    };
    format!("{month_name} {year}")
}

/// Safely renames an image file (and its `.rphoto.json` sidecar if present).
/// Rejects invalid Windows filename chars and prevents overwriting existing files.
///
/// # Errors
/// Returns a user-facing error message if the name is invalid or renaming fails.
pub fn rename_image_file(old_path: &Path, new_name_raw: &str) -> Result<PathBuf, String> {
    let trimmed = new_name_raw.trim();
    if trimmed.is_empty() {
        return Err("File name cannot be empty.".to_owned());
    }
    if trimmed
        .chars()
        .any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
    {
        return Err("File name contains invalid Windows characters.".to_owned());
    }
    let parent = old_path
        .parent()
        .ok_or_else(|| "Cannot determine parent directory.".to_owned())?;

    let stem_upper = Path::new(trimmed)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_uppercase)
        .unwrap_or_default();
    if trimmed.ends_with(['.', ' '])
        || matches!(
            stem_upper.as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
    {
        return Err("Reserved or invalid Windows file name.".to_owned());
    }

    let mut final_name = trimmed.to_owned();
    if Path::new(&final_name).extension().is_none()
        && let Some(ext) = old_path.extension().and_then(|e| e.to_str())
    {
        final_name.push('.');
        final_name.push_str(ext);
    }

    let new_path = parent.join(&final_name);
    if new_path == old_path {
        return Ok(new_path);
    }
    let is_case_only = new_path
        .to_string_lossy()
        .eq_ignore_ascii_case(&old_path.to_string_lossy());
    if !is_case_only && new_path.exists() {
        return Err(format!("A file named \"{final_name}\" already exists."));
    }

    fs::rename(old_path, &new_path).map_err(|e| format!("Rename failed: {e}"))?;

    let old_sc = SidecarMeta::sidecar_path(old_path);
    if old_sc.exists() {
        let new_sc = SidecarMeta::sidecar_path(&new_path);
        let _ = fs::rename(old_sc, new_sc);
    }
    Ok(new_path)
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

/// Copies plain text (such as a file path or hash) to the Windows clipboard.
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn entry(name: &str, ext: &str, size: u64, secs: u64) -> FolderEntry {
        FolderEntry {
            path: PathBuf::from(format!(r"C:\test\{name}")),
            name: name.to_owned(),
            name_lower: name.to_ascii_lowercase(),
            ext_label: ext.to_owned(),
            size_bytes: size,
            modified: SystemTime::UNIX_EPOCH + Duration::from_secs(secs),
            created: SystemTime::UNIX_EPOCH + Duration::from_secs(secs),
        }
    }

    #[test]
    fn sort_and_group_cover_explorer_modes() {
        let mut items = vec![
            entry("zeta.png", "PNG", 6 * 1024 * 1024, 1_700_000_000),
            entry("alpha.jpg", "JPEG", 500_000, 1_710_000_000),
            entry("beta.webp", "WEBP", 2 * 1024 * 1024, 1_705_000_000),
        ];
        sort_entries(&mut items, 0, false);
        assert_eq!(items[0].name, "alpha.jpg");
        sort_entries(&mut items, 3, true);
        assert_eq!(items[0].name, "zeta.png");
        sort_entries(&mut items, 4, false);
        assert_eq!(items[0].ext_label, "JPEG");

        assert_eq!(group_label(&items[0], 2, false), "JPEG");
        assert_eq!(group_label(&items[0], 3, false), "Small (< 1 MB)");
        assert_eq!(group_label(&items[0], 4, true), "Favorites");
        assert_eq!(group_label(&items[0], 1, false), "March 2024");
    }

    #[test]
    fn custom_filter_matches_extensions_and_kb_bounds() {
        let png = entry("shot.png", "PNG", 250 * 1024, 1_700_000_000);
        let jpg = entry("big.jpg", "JPEG", 4 * 1024 * 1024, 1_700_000_000);
        let f = GalleryFilter {
            custom_exts: "png, webp".to_owned(),
            min_kb: 100,
            max_kb: 500,
            ..GalleryFilter::default()
        };
        let favs = HashSet::new();
        assert!(matches_filter(&png, &f, &favs));
        assert!(!matches_filter(&jpg, &f, &favs));
    }

    #[test]
    fn filter_matches_format_size_and_favorites() {
        let e = entry("shot.jpg", "JPEG", 2 * 1024 * 1024, 1_700_000_000);
        let mut favs = HashSet::new();
        favs.insert(e.path.to_string_lossy().into_owned());

        let f = GalleryFilter {
            query: "shot".to_owned(),
            favorites_only: true,
            format_filter: 1, // JPEG
            size_filter: 2,   // 1-5MB
            ..GalleryFilter::default()
        };
        assert!(matches_filter(&e, &f, &favs));

        let wrong_fmt = GalleryFilter {
            format_filter: 2, // PNG
            ..f
        };
        assert!(!matches_filter(&e, &wrong_fmt, &favs));
    }

    #[test]
    fn rename_rejects_invalid_windows_chars() {
        let res = rename_image_file(Path::new(r"C:\test\a.jpg"), "bad:name.jpg");
        assert!(res.is_err());
        let empty = rename_image_file(Path::new(r"C:\test\a.jpg"), "   ");
        assert!(empty.is_err());
        assert!(rename_image_file(Path::new(r"C:\test\a.jpg"), "CON.jpg").is_err());
        assert!(rename_image_file(Path::new(r"C:\test\a.jpg"), "nul").is_err());
        assert!(rename_image_file(Path::new(r"C:\test\a.jpg"), "photo.jpg ").is_err());
        assert!(rename_image_file(Path::new(r"C:\test\a.jpg"), "photo.jpg.").is_err());
    }

    #[test]
    fn rename_allows_case_only_change_on_real_file() {
        let dir = std::env::temp_dir().join("rustyphotos_case_rename_test");
        let _ = fs::remove_dir_all(&dir);
        assert!(fs::create_dir_all(&dir).is_ok());
        let old = dir.join("photo.jpg");
        assert!(fs::write(&old, b"x").is_ok());
        let renamed = rename_image_file(&old, "Photo.jpg");
        assert_eq!(
            renamed
                .as_ref()
                .ok()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str()),
            Some("Photo.jpg")
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

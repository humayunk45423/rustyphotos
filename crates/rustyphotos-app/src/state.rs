//! Local offline persistence for full app Settings, theme/accent presets, and Favorites.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Theme preference: `Auto` follows Windows dark/light mode by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    /// Automatically follow Windows `AppsUseLightTheme`.
    #[default]
    Auto,
    /// Force Light theme regardless of Windows setting.
    Light,
    /// Force Dark theme regardless of Windows setting.
    Dark,
}

impl ThemeMode {
    /// Cycles `Auto -> Light -> Dark -> Auto`.
    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::Auto,
        }
    }

    /// Concise display label shown on the toolbar button.
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    /// Integer index for Settings UI (`0=Auto`, `1=Light`, `2=Dark`).
    pub fn to_index(self) -> i32 {
        match self {
            Self::Auto => 0,
            Self::Light => 1,
            Self::Dark => 2,
        }
    }

    /// Maps Settings UI index to [`ThemeMode`].
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Light,
            2 => Self::Dark,
            _ => Self::Auto,
        }
    }

    /// Resolves to `true` when Dark mode should be rendered.
    pub fn resolves_dark(self) -> bool {
        match self {
            Self::Dark => true,
            Self::Light => false,
            Self::Auto => detect_windows_dark_mode(),
        }
    }
}

/// Detects Windows system app theme (`AppsUseLightTheme == 0` means Dark mode).
pub fn detect_windows_dark_mode() -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Ok(output) = out {
            let text = String::from_utf8_lossy(&output.stdout);
            if text.contains("0x1") {
                return false;
            }
            if text.contains("0x0") {
                return true;
            }
        }
        true
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

/// Complete user-configurable settings saved strictly offline in `%LOCALAPPDATA%\RustyPhotos\state.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalPrefs {
    /// Theme mode (`Auto` synced with Windows by default).
    pub theme_mode: ThemeMode,
    /// Accent preset index (`0=Rust Orange`, `1=Windows Blue`, `2=Emerald`, `3=Violet`, `4=Graphite`).
    pub accent_preset: i32,
    /// Gallery card size preset (`0=Compact`, `1=Medium`, `2=Large`).
    pub gallery_card_size: i32,
    /// Show thumbnail filmstrip at bottom of Viewer mode.
    pub show_filmstrip: bool,
    /// Mouse wheel action in Viewer (`0=Zoom`, `1=Next/Prev Photo`).
    pub wheel_mode: i32,
    /// Slideshow interval in seconds (`2`, `3`, `5`, `10`).
    pub slideshow_secs: i32,
    /// Loop folder when reaching first/last image.
    pub loop_folder: bool,
    /// Show confirmation bar before moving a file to Recycle Bin.
    pub confirm_delete: bool,
    /// Max in-memory thumbnails (`200`, `500`, `1000`).
    pub cache_limit: i32,
    /// Favorited absolute file paths.
    pub favorites: HashSet<String>,
}

impl Default for LocalPrefs {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::Auto,
            accent_preset: 0, // Rust Orange matching the logo!
            gallery_card_size: 1,
            show_filmstrip: true,
            wheel_mode: 0,
            slideshow_secs: 3,
            loop_folder: true,
            confirm_delete: true,
            cache_limit: 500,
            favorites: HashSet::new(),
        }
    }
}

/// Returns the base local data directory (`%LOCALAPPDATA%\RustyPhotos`).
pub fn app_data_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("RustyPhotos"))
}

fn prefs_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("state.json"))
}

impl LocalPrefs {
    /// Loads local preferences from disk, falling back to modern defaults.
    pub fn load() -> Self {
        let Some(path) = prefs_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let clean = raw.trim_start_matches('\u{feff}');
        serde_json::from_str(clean).unwrap_or_default()
    }

    /// Saves local preferences cleanly to disk.
    pub fn save(&self) {
        let Some(path) = prefs_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_mode_defaults_to_auto_and_cycles() {
        assert_eq!(ThemeMode::default(), ThemeMode::Auto);
        assert_eq!(ThemeMode::Auto.next(), ThemeMode::Light);
        assert_eq!(ThemeMode::Light.next(), ThemeMode::Dark);
        assert_eq!(ThemeMode::Dark.next(), ThemeMode::Auto);
        assert_eq!(LocalPrefs::default().accent_preset, 0);
    }
}

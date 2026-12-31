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
#[allow(clippy::struct_excessive_bools)]
pub struct LocalPrefs {
    /// Theme mode (`Auto` synced with Windows by default).
    pub theme_mode: ThemeMode,
    /// Curated theme preset (`-1=Auto`, `0..=11` built-in palettes).
    pub theme_preset: i32,
    /// Accent preset index (`0=Rust`, `1=Blue`, `2=Emerald`, `3=Violet`, `4=Rose`, `5=Amber`, `6=Teal`, `7=Graphite`).
    pub accent_preset: i32,
    /// Follow the live Windows DWM accent color (like rustyfiles).
    pub accent_follow_windows: bool,
    /// Optional custom `#RRGGBB` accent hex override.
    pub accent_hex: String,
    /// Accent placement toggles (like rustyfiles `accent_active_tab`, `toolbar_accent_icons`, `accent_commandbar`).
    pub accent_on_tabs: bool,
    pub accent_on_toolbar: bool,
    pub accent_on_chrome: bool,
    /// Glass / translucency mode (`0=Solid`, `1=Mica`, `2=Acrylic`, `3=Glass Wash`).
    pub glass_mode: i32,
    /// Surface opacity percentage (`0.55..=1.0`).
    pub glass_opacity: f32,
    /// Subtle accent tint wash on chrome (`0.0..=1.0`).
    pub glass_tint: f32,
    /// Border contrast multiplier (`0.5..=1.6`).
    pub border_strength: f32,
    /// Control corner radius (`0`, `4`, `8`, `12`, `16`).
    pub corner_radius: i32,
    /// Toolbar density (`0=Compact 36px`, `1=Standard 40px`, `2=Large 44px`).
    pub toolbar_density: i32,
    /// Global UI font scale (`0.85..=1.20`).
    pub font_scale: f32,
    /// Smooth UI transitions enabled.
    pub animations_enabled: bool,
    /// Compact inspector spacing.
    pub compact_inspector: bool,
    /// Legacy alias kept for serde backwards compatibility.
    pub toolbar_large: bool,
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
    /// Hard offline lock (`Settings → Privacy → Offline lock`): disables even manual update checks.
    pub offline_lock: bool,
    /// Enable optional offline AI features (off by default).
    pub ai_enabled: bool,
    /// Enable local People face clustering database (off by default).
    pub people_enabled: bool,
    /// Automatically save editor drafts locally to `%LOCALAPPDATA%\RustyPhotos\autosave\`.
    pub autosave_enabled: bool,
    /// Enable High Contrast accessibility palette override.
    pub high_contrast: bool,
    /// Saved height (px) of the top Adjustments/FX/Crop pane in Edit mode's split dock.
    pub editor_split_top_h: f32,
    /// Saved width (px) of the Edit mode right dock (resizable via left edge).
    pub editor_dock_w: f32,
    /// Active custom user theme folder name (loaded from `themes\<name>\theme.toml`).
    pub custom_theme_name: String,
    /// Favorited absolute file paths.
    pub favorites: HashSet<String>,
}

impl Default for LocalPrefs {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::Auto,
            theme_preset: -1, // Follow Auto Windows mode by default
            accent_preset: 0, // Rust Orange matching the logo!
            accent_follow_windows: false,
            accent_hex: String::new(),
            accent_on_tabs: true,
            accent_on_toolbar: false,
            accent_on_chrome: false,
            glass_mode: 1, // Subtle Mica feel
            glass_opacity: 0.94,
            glass_tint: 0.08,
            border_strength: 1.0,
            corner_radius: 4,
            toolbar_density: 0,
            font_scale: 1.0,
            animations_enabled: true,
            compact_inspector: false,
            toolbar_large: false,
            gallery_card_size: 1,
            show_filmstrip: true,
            wheel_mode: 0,
            slideshow_secs: 3,
            loop_folder: true,
            confirm_delete: true,
            cache_limit: 500,
            offline_lock: false,
            ai_enabled: false,
            people_enabled: false,
            autosave_enabled: true,
            high_contrast: false,
            editor_split_top_h: 340.0,
            editor_dock_w: 356.0,
            custom_theme_name: String::new(),
            favorites: HashSet::new(),
        }
    }
}

/// Returns `(dark, caption_rgb, text_rgb)` matching the active preset/mode for Windows 11 DWM chrome.
pub fn resolve_chrome_colors(prefs: &LocalPrefs, dark_resolved: bool) -> (bool, u32, u32) {
    crate::theme_engine::chrome_colors_for_preset(prefs.theme_preset, dark_resolved)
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
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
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

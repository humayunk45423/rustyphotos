//! Local offline persistence for favorites and theme preferences (`Auto` synced with Windows).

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

/// Persisted user preferences and favorites (strictly local, zero network).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LocalPrefs {
    /// Theme mode (`Auto` by default).
    #[serde(default)]
    pub theme_mode: ThemeMode,
    /// Favorited absolute file paths.
    #[serde(default)]
    pub favorites: HashSet<String>,
}

fn prefs_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("RustyPhotos").join("state.json"))
}

impl LocalPrefs {
    /// Loads local preferences from disk, falling back to `Auto` theme defaults.
    pub fn load() -> Self {
        let Some(path) = prefs_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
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
    }
}

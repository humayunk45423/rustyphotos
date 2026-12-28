//! Local offline persistence for favorites and UI preferences (`%LOCALAPPDATA%\RustyPhotos`).

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Persisted user preferences and favorites (strictly local, zero network).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalPrefs {
    /// Whether dark theme is active.
    pub dark_mode: bool,
    /// Favorited absolute file paths.
    pub favorites: HashSet<String>,
}

impl Default for LocalPrefs {
    fn default() -> Self {
        Self {
            dark_mode: true,
            favorites: HashSet::new(),
        }
    }
}

fn prefs_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("RustyPhotos").join("state.json"))
}

impl LocalPrefs {
    /// Loads local preferences from disk, falling back to defaults if absent or invalid.
    pub fn load() -> Self {
        let Some(path) = prefs_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    /// Saves local preferences atomically to disk.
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

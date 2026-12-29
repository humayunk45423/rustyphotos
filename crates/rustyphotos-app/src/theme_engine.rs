//! Theme engine inspired by `gelenmedya/rustyfiles` (MIT — original implementation).
//!
//! Provides:
//! - Reading the user's live Windows accent color from the registry (zero extra crates).
//! - WCAG 2.0 `readable_accent` contrast clamping so dark accents remain legible on dark surfaces.
//! - Parsing `#RRGGBB` / `RRGGBB` custom hex accents.
//! - Safe loading of offline user theme folders (`%LOCALAPPDATA%\RustyPhotos\themes\<name>\theme.toml`).
//! - 12 curated built-in theme palettes synced with Windows 11 DWM titlebar chrome.

use std::fs;
use std::path::PathBuf;

/// Mixes `base` toward `target` by `factor` (`0.0..=1.0`), channel by channel (`0xRRGGBB`).
fn mix_rgb(base: u32, target: u32, factor: f32) -> u32 {
    let ch = |shift: u32| {
        #[allow(clippy::cast_precision_loss)]
        let start = ((base >> shift) & 0xFF) as f32;
        #[allow(clippy::cast_precision_loss)]
        let end = ((target >> shift) & 0xFF) as f32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let mixed = (start + (end - start) * factor).round().clamp(0.0, 255.0) as u32;
        mixed << shift
    };
    ch(16) | ch(8) | ch(0)
}

/// WCAG 2.0 contrast ratio (`1.0..=21.0`) between two `0xRRGGBB` colors.
pub fn contrast_ratio(a: u32, b: u32) -> f32 {
    let lum = |c: u32| {
        let lin = |shift: u32| {
            #[allow(clippy::cast_precision_loss)]
            let v = ((c >> shift) & 0xFF) as f32 / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(16) + 0.7152 * lin(8) + 0.0722 * lin(0)
    };
    let (la, lb) = (lum(a), lum(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Adjusts `accent` toward white (dark mode) or black (light mode) just enough to meet
/// readable WCAG contrast against the active theme surface (4.5:1 dark, 3.0:1 light).
pub fn readable_accent(accent: u32, dark: bool) -> u32 {
    let (surface, target, floor) = if dark {
        (0x002C_2C2C, 0x00FF_FFFF, 4.5)
    } else {
        (0x00FF_FFFF, 0x0000_0000, 3.0)
    };
    for step in 0..=20 {
        #[allow(clippy::cast_precision_loss)]
        let candidate = mix_rgb(accent, target, step as f32 / 20.0);
        if contrast_ratio(candidate, surface) >= floor {
            return candidate;
        }
    }
    target
}

/// Parses `#RRGGBB` or `RRGGBB` into a `0xRRGGBB` integer.
pub fn parse_hex_rgb(input: &str) -> Option<u32> {
    let s = input.trim().trim_start_matches('#');
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(s, 16).ok()
}

/// Formats `0xRRGGBB` as `#rrggbb`.
#[cfg(test)]
pub fn format_hex_rgb(rgb: u32) -> String {
    format!("#{:06x}", rgb & 0x00FF_FFFF)
}

/// Reads the user's live Windows accent color from `HKCU\Software\Microsoft\Windows\DWM\AccentColor`.
pub fn detect_windows_accent() -> Option<u32> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\DWM",
                "/v",
                "AccentColor",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        for tok in text.split_whitespace() {
            if let Some(hex) = tok.strip_prefix("0x")
                && let Ok(abgr) = u32::from_str_radix(hex, 16)
            {
                // Windows stores DWM AccentColor as 0xAABBGGRR.
                let r = abgr & 0xFF;
                let g = (abgr >> 8) & 0xFF;
                let b = (abgr >> 16) & 0xFF;
                return Some((r << 16) | (g << 8) | b);
            }
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Returns `%LOCALAPPDATA%\RustyPhotos\themes`.
pub fn themes_dir() -> Option<PathBuf> {
    crate::state::app_data_dir().map(|d| d.join("themes"))
}

/// Parsed color overrides loaded safely from `%LOCALAPPDATA%\RustyPhotos\themes\<name>\theme.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomThemePalette {
    /// Theme folder name.
    pub name: String,
    /// Optional accent RGB override (`0xRRGGBB`).
    pub accent: Option<u32>,
    /// Optional canvas background RGB override.
    pub canvas_bg: Option<u32>,
    /// Optional surface background RGB override.
    pub surface_bg: Option<u32>,
    /// Optional card background RGB override.
    pub card_bg: Option<u32>,
    /// Optional primary text RGB override.
    pub text: Option<u32>,
}

fn strip_toml_comment(raw: &str) -> &str {
    let mut in_quotes = false;
    let mut quote_char = '"';
    for (idx, ch) in raw.char_indices() {
        if (ch == '"' || ch == '\'') && !in_quotes {
            in_quotes = true;
            quote_char = ch;
        } else if in_quotes && ch == quote_char {
            in_quotes = false;
        } else if ch == '#' && !in_quotes {
            return raw[..idx].trim();
        }
    }
    raw.trim()
}

/// Parses a minimal safe `theme.toml` string for either `[dark]` or `[light]` section
/// (zero external TOML crate required; ignores unknown keys and invalid hex colors).
pub fn parse_theme_toml(name: &str, content: &str, dark: bool) -> CustomThemePalette {
    let target_section = if dark { "[dark]" } else { "[light]" };
    let mut active = false;
    let mut pal = CustomThemePalette {
        name: name.to_owned(),
        ..CustomThemePalette::default()
    };
    for raw_line in content.lines() {
        let line = strip_toml_comment(raw_line);
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            active = line.eq_ignore_ascii_case(target_section);
            continue;
        }
        if !active {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches('"').trim_matches('\'');
        let Some(rgb) = parse_hex_rgb(val) else {
            continue;
        };
        match key {
            "accent" => pal.accent = Some(rgb),
            "canvas_bg" => pal.canvas_bg = Some(rgb),
            "surface_bg" => pal.surface_bg = Some(rgb),
            "card_bg" => pal.card_bg = Some(rgb),
            "text" => pal.text = Some(rgb),
            _ => {}
        }
    }
    pal
}

/// Loads a user theme safely from `%LOCALAPPDATA%\RustyPhotos\themes\<name>\theme.toml`.
/// Rejects path traversal attempts (`..`, `/`, `\`, `:`).
pub fn load_custom_theme(name: &str, dark: bool) -> Option<CustomThemePalette> {
    if name.is_empty()
        || name.contains("..")
        || name.contains(['/', '\\', ':'])
        || name.starts_with('.')
    {
        return None;
    }
    let path = themes_dir()?.join(name).join("theme.toml");
    let raw = fs::read_to_string(path).ok()?;
    Some(parse_theme_toml(name, &raw, dark))
}

/// Lists valid user theme folder names sorted alphabetically (no traversal).
#[allow(dead_code)]
pub fn list_theme_folders() -> Vec<String> {
    let Some(dir) = themes_dir() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(core::result::Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.') && !n.contains(['/', '\\', ':']))
        .collect();
    names.sort_by_key(|n| n.to_ascii_lowercase());
    names
}

/// Ensures `%LOCALAPPDATA%\RustyPhotos\themes` exists and drops a starter README example
/// so power users can write custom `theme.toml` files matching rustyfiles' format.
pub fn ensure_themes_dir_with_example() -> Option<PathBuf> {
    let dir = themes_dir()?;
    let _ = fs::create_dir_all(&dir);
    let readme = dir.join("README-themes.txt");
    if !readme.exists() {
        let sample = "\
RustyPhotos Custom Themes Folder\r\n\
Create a subfolder (e.g. my-theme\\theme.toml) with:\r\n\
\r\n\
[dark]\r\n\
accent = \"#ff7a18\"\r\n\
canvas_bg = \"#121214\"\r\n\
surface_bg = \"#18181b\"\r\n\
card_bg = \"#222226\"\r\n\
text = \"#f4f4f5\"\r\n\
\r\n\
[light]\r\n\
accent = \"#c2410c\"\r\n\
";
        let _ = fs::write(readme, sample);
    }
    Some(dir)
}

/// Returns `(dark, caption_rgb, text_rgb)` for the 12 built-in theme presets (`0..=11`) or system default.
pub fn chrome_colors_for_preset(preset: i32, dark_resolved: bool) -> (bool, u32, u32) {
    match preset {
        0 => (true, 0x0018_181B, 0x00F4_F4F5),  // Fluent Dark
        1 => (false, 0x00FA_FAFA, 0x0018_181B), // Fluent Light
        2 => (true, 0x0000_0000, 0x00FF_FFFF),  // Pure OLED Black
        3 => (true, 0x0018_1825, 0x00CD_D6F4),  // Catppuccin Mocha
        4 => (true, 0x0024_2933, 0x00EC_EFF4),  // Nordic Frost
        5 => (true, 0x000E_1613, 0x00E6_F4ED),  // Forest Canopy
        6 => (false, 0x00F4_EDE1, 0x002B_2118), // Warm Paper
        7 => (true, 0x0017_1211, 0x00FA_ECE6),  // Sunset Studio
        8 => (true, 0x0021_222C, 0x00F8_F8F2),  // Dracula
        9 => (true, 0x001A_1B26, 0x00C0_CAF5),  // Tokyo Night
        10 => (true, 0x0019_1724, 0x00E0_DEF4), // Rose Pine
        11 => (true, 0x0028_2828, 0x00EB_DBB2), // Gruvbox Dark
        _ => {
            if dark_resolved {
                (true, 0x0018_181B, 0x00F4_F4F5)
            } else {
                (false, 0x00FA_FAFA, 0x0018_181B)
            }
        }
    }
}

/// Resolves the effective `0xRRGGBB` accent color from preset, optional Windows accent,
/// or custom hex string, clamped with [`readable_accent`].
pub fn resolve_accent_rgb(
    accent_preset: i32,
    follow_windows: bool,
    custom_hex: &str,
    dark: bool,
) -> u32 {
    let raw = if let Some(custom) = parse_hex_rgb(custom_hex) {
        custom
    } else if follow_windows && let Some(win) = detect_windows_accent() {
        win
    } else {
        match accent_preset {
            1 => {
                if dark {
                    0x004C_C2FF
                } else {
                    0x0000_67C0
                }
            }
            2 => {
                if dark {
                    0x0034_D399
                } else {
                    0x000F_766E
                }
            }
            3 => {
                if dark {
                    0x00CB_A6F7
                } else {
                    0x006D_28D9
                }
            }
            4 => {
                if dark {
                    0x00FB_7185
                } else {
                    0x00BE_123C
                }
            }
            5 => {
                if dark {
                    0x00FB_BF24
                } else {
                    0x00B4_5309
                }
            }
            6 => {
                if dark {
                    0x002D_D4BF
                } else {
                    0x000E_7490
                }
            }
            7 => {
                if dark {
                    0x00D4_D4D8
                } else {
                    0x003F_3F46
                }
            }
            _ => {
                if dark {
                    0x00F6_6018
                } else {
                    0x00C2_410C
                }
            }
        }
    };
    readable_accent(raw, dark)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parser_handles_hash_and_rejects_bad_values() {
        assert_eq!(parse_hex_rgb("#ff6600"), Some(0x00FF_6600));
        assert_eq!(parse_hex_rgb("38bdf8"), Some(0x0038_BDF8));
        assert_eq!(parse_hex_rgb("#fff"), None);
        assert_eq!(parse_hex_rgb("zzzzzz"), None);
        assert_eq!(format_hex_rgb(0x00CB_A6F7), "#cba6f7");
    }

    #[test]
    fn readable_accent_brightens_dark_colors_on_dark_surface() {
        let fixed = readable_accent(0x0010_1015, true);
        assert!(contrast_ratio(fixed, 0x002C_2C2C) >= 4.5);
        let light_fixed = readable_accent(0x00EE_EEFF, false);
        assert!(contrast_ratio(light_fixed, 0x00FF_FFFF) >= 3.0);
    }

    #[test]
    fn chrome_colors_cover_all_twelve_presets() {
        for p in 0..=11 {
            let (_dark, cap, txt) = chrome_colors_for_preset(p, true);
            assert_ne!(cap, txt);
        }
    }

    #[test]
    fn parses_theme_toml_preserving_quoted_hex() {
        let toml = r##"
[dark]
# comment line
accent = "#f26b21" # trailing comment
canvas_bg = "#121214"
text = "#f4f4f5"

[light]
accent = "#b7410e"
"##;
        let dark_pal = parse_theme_toml("my-rust", toml, true);
        assert_eq!(dark_pal.accent, Some(0x00F2_6B21));
        assert_eq!(dark_pal.canvas_bg, Some(0x0012_1214));
        assert_eq!(dark_pal.text, Some(0x00F4_F4F5));
        let light_pal = parse_theme_toml("my-rust", toml, false);
        assert_eq!(light_pal.accent, Some(0x00B7_410E));
        assert!(load_custom_theme("../escape", true).is_none());
    }
}

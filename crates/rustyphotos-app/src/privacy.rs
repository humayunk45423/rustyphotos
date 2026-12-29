//! Privacy enforcement helpers (`PRIVACY.md`).
//!
//! Zero unsafe code: detects Windows OneDrive / cloud-only placeholder files via
//! `std::os::windows::fs::MetadataExt::file_attributes()` before any read so
//! RustyPhotos never silently triggers a cloud download.

use std::path::Path;

/// Windows attribute flags marking cloud/offline placeholder files.
#[cfg(target_os = "windows")]
const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
#[cfg(target_os = "windows")]
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
#[cfg(target_os = "windows")]
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

/// Returns `true` when `path` is flagged by Windows as an online-only / cloud placeholder
/// that would trigger a network download if opened without user consent.
pub fn is_cloud_placeholder(path: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return false;
        };
        let attrs = meta.file_attributes();
        (attrs
            & (FILE_ATTRIBUTE_OFFLINE
                | FILE_ATTRIBUTE_RECALL_ON_OPEN
                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS))
            != 0
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        false
    }
}

/// Checks whether a network action is permitted under the active Offline Lock setting.
pub fn check_network_allowed(offline_lock: bool, action: &str) -> Result<(), String> {
    if offline_lock {
        Err(format!(
            "Blocked '{action}': Offline lock is enabled in Settings → Privacy."
        ))
    } else {
        Ok(())
    }
}

/// Exact URLs shown to the user before confirming an update check.
pub fn updater_endpoints_preview(repo: &str) -> String {
    format!(
        "1. https://api.github.com/repos/{repo}/releases/latest\n\
         2. https://github.com/{repo}/releases/latest (fallback redirect)\n\
         Downloads only verified assets from github.com / release-assets.githubusercontent.com."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_lock_blocks_network_actions() {
        assert!(check_network_allowed(true, "Check Updates").is_err());
        assert!(check_network_allowed(false, "Check Updates").is_ok());
    }

    #[test]
    fn url_preview_lists_exact_endpoints() {
        let txt = updater_endpoints_preview("humayunk45423/rustyphotos");
        assert!(txt.contains("api.github.com/repos/humayunk45423/rustyphotos/releases/latest"));
        assert!(txt.contains("github.com/humayunk45423/rustyphotos/releases/latest"));
    }

    #[test]
    fn regular_temp_file_is_not_cloud_placeholder() {
        let p = std::env::temp_dir().join("rustyphotos_privacy_test.txt");
        let _ = std::fs::write(&p, b"ok");
        assert!(!is_cloud_placeholder(&p));
        let _ = std::fs::remove_file(&p);
    }
}

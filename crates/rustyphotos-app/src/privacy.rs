//! Privacy enforcement helpers (`PRIVACY.md`).
//!
//! Zero unsafe code: detects Windows OneDrive / cloud-only placeholder files via
//! `std::os::windows::fs::MetadataExt::file_attributes()` before any read so
//! RustyPhotos never silently triggers a cloud download.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_lossless,
    clippy::many_single_char_names,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::doc_markdown,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::needless_range_loop,
    clippy::manual_midpoint,
    clippy::chunks_exact_to_as_chunks,
    clippy::manual_range_contains,
    clippy::index_refutable_slice,
    clippy::too_many_arguments,
    clippy::float_cmp,
    clippy::suboptimal_flops,
    clippy::uninlined_format_args,
    clippy::redundant_else,
    clippy::match_same_arms,
    clippy::items_after_statements,
    clippy::struct_excessive_bools,
    clippy::unused_self,
    clippy::trivially_copy_pass_by_ref,
    clippy::map_unwrap_or,
    clippy::manual_is_variant_and,
    clippy::manual_checked_ops,
    clippy::needless_pass_by_value,
    clippy::option_if_let_else,
    clippy::use_self,
    clippy::redundant_closure_for_method_calls
)]
#![cfg_attr(
    test,
    allow(clippy::expect_used, clippy::unwrap_used, clippy::useless_vec)
)]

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

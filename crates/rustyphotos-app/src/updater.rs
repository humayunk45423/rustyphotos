//! Manual-by-default GitHub Releases self-updater for `RustyPhotos`.
//!
//! Constitution compliance (`AGENTS.md` #1):
//! - Zero background or startup network calls; runs ONLY after an explicit user click.
//! - HTTPS-only with strict GitHub host allowlist and Windows native TLS.
//! - Mandatory SHA-256 verification against `SHA256SUMS.txt` before launching any installer.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use rustyphotos_contracts::CancelToken;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::tls::{TlsConfig, TlsProvider};

/// GitHub repository slug queried on explicit update check.
pub const GITHUB_REPO: &str = "humayunk45423/rustyphotos";
/// Latest release API endpoint.
pub const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/humayunk45423/rustyphotos/releases/latest";
/// Public web redirect endpoint (no REST API 60/hr rate limit!).
pub const LATEST_REDIRECT_URL: &str =
    "https://github.com/humayunk45423/rustyphotos/releases/latest";
/// Current compiled application version.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Hard safety cap on downloaded installer size (128 MiB).
const MAX_INSTALLER_BYTES: u64 = 128 * 1024 * 1024;
/// Hard safety cap on `SHA256SUMS.txt` size (64 KiB).
const MAX_CHECKSUM_BYTES: u64 = 64 * 1024;

/// Information about a newer release discovered on GitHub.
#[derive(Debug, Clone)]
pub struct UpdateInfo {
    /// Release tag without leading `v` (e.g., `"1.2.0"`).
    pub version: String,
    /// Release webpage URL.
    pub release_url: String,
    /// Release notes summary (truncated for UI display).
    pub notes_summary: String,
    /// Installer asset file name (e.g., `"RustyPhotos-Setup-1.2.0-x64.exe"`).
    pub installer_name: String,
    /// Direct HTTPS download URL for the installer asset.
    pub installer_url: String,
    /// Expected installer size in bytes.
    pub installer_size: u64,
    /// Direct HTTPS download URL for `SHA256SUMS.txt`.
    pub checksums_url: String,
}

/// Outcome of an explicit update check.
#[derive(Debug, Clone)]
pub enum CheckOutcome {
    /// Installed version is already up to date (or newer than latest release).
    UpToDate {
        /// Latest version tag reported by GitHub.
        latest_version: String,
    },
    /// A verified newer release with matching installer and checksums exists.
    UpdateAvailable(UpdateInfo),
}

#[derive(Debug, Deserialize)]
struct ReleasePayload {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// Parses a `vX.Y.Z` or `X.Y.Z` `SemVer` triple strictly.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Returns `true` when `candidate` is strictly newer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(c), Some(n)) => n > c,
        _ => false,
    }
}

/// Validates that a download URL uses HTTPS and belongs to GitHub's official domains.
pub fn is_allowed_github_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // Reject embedded credentials (`user@host`) or explicit non-default ports (`host:port`).
    if authority.contains('@') || authority.contains(':') {
        return false;
    }
    matches!(
        authority,
        "github.com"
            | "api.github.com"
            | "release-assets.githubusercontent.com"
            | "objects.githubusercontent.com"
    )
}

/// Extracts the expected lowercase SHA-256 hex digest for `target_file` from `SHA256SUMS.txt`.
pub fn parse_checksum_for_file(manifest: &str, target_file: &str) -> Option<String> {
    for line in manifest.lines() {
        let mut tokens = line.split_whitespace();
        let Some(hash) = tokens.next() else {
            continue;
        };
        let Some(name_raw) = tokens.next() else {
            continue;
        };
        let name = name_raw.trim_start_matches('*');
        if name.eq_ignore_ascii_case(target_file)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn build_agent(timeout_secs: u64) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .build(),
        )
        .build();
    ureq::Agent::new_with_config(config)
}

/// Extracts the tag segment from a `https://github.com/{GITHUB_REPO}/releases/tag/vX.Y.Z` URL.
pub fn parse_tag_from_release_url(url: &str) -> Option<String> {
    if !is_allowed_github_url(url) {
        return None;
    }
    let expected_prefix = format!("https://github.com/{GITHUB_REPO}/releases/tag/");
    let after = url.strip_prefix(&expected_prefix)?;
    let tag = after.split(['?', '#', '/']).next()?.trim();
    let _ = parse_semver(tag)?;
    Some(tag.to_owned())
}

fn check_via_redirect(user_agent: &str) -> Result<CheckOutcome, String> {
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .build(),
        )
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let response = agent
        .get(LATEST_REDIRECT_URL)
        .header("User-Agent", user_agent)
        .call()
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;

    let status = response.status().as_u16();
    if !(300..400).contains(&status) {
        return Err(format!("GitHub returned unexpected status: {status}"));
    }
    let location = response
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| "GitHub redirect missing Location header.".to_owned())?;

    let tag_name = parse_tag_from_release_url(location)
        .ok_or_else(|| format!("Could not parse release tag from: {location}"))?;
    let latest_clean = tag_name.strip_prefix('v').unwrap_or(&tag_name).to_owned();

    if !is_newer_version(CURRENT_VERSION, &tag_name) {
        return Ok(CheckOutcome::UpToDate {
            latest_version: latest_clean,
        });
    }

    let installer_name = format!("RustyPhotos-Setup-{latest_clean}-x64.exe");
    let installer_url =
        format!("https://github.com/{GITHUB_REPO}/releases/download/{tag_name}/{installer_name}");
    let checksums_url =
        format!("https://github.com/{GITHUB_REPO}/releases/download/{tag_name}/SHA256SUMS.txt");

    if !is_allowed_github_url(&installer_url) || !is_allowed_github_url(&checksums_url) {
        return Err("Refused update URL outside official GitHub domains.".to_owned());
    }

    Ok(CheckOutcome::UpdateAvailable(UpdateInfo {
        version: latest_clean.clone(),
        release_url: location.to_owned(),
        notes_summary: format!(
            "Release v{latest_clean} found via GitHub web redirect (SHA-256 verified before install)."
        ),
        installer_name,
        installer_url,
        installer_size: 0,
        checksums_url,
    }))
}

/// Queries GitHub Releases for the latest stable version (blocking; call off UI thread).
///
/// Tries the REST API first for rich release notes, then automatically falls back to the
/// un-rate-limited `github.com/.../releases/latest` redirect on HTTP 403 or API errors.
///
/// # Errors
/// Returns a user-facing message on network, TLS, or parsing failure.
pub fn check_for_updates() -> Result<CheckOutcome, String> {
    let agent = build_agent(20);
    let user_agent = format!("RustyPhotos/{CURRENT_VERSION} (+https://github.com/{GITHUB_REPO})");
    let api_result = agent
        .get(LATEST_RELEASE_URL)
        .header("User-Agent", &user_agent)
        .header("Accept", "application/vnd.github+json")
        .call();

    let Ok(mut response) = api_result else {
        return check_via_redirect(&user_agent);
    };

    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("Failed reading update info: {e}"))?;
    let payload: ReleasePayload =
        serde_json::from_str(&body).map_err(|e| format!("Invalid GitHub release JSON: {e}"))?;

    if payload.draft || payload.prerelease {
        return Ok(CheckOutcome::UpToDate {
            latest_version: CURRENT_VERSION.to_owned(),
        });
    }

    let latest_clean = payload
        .tag_name
        .trim()
        .strip_prefix('v')
        .unwrap_or(payload.tag_name.trim())
        .to_owned();

    if !is_newer_version(CURRENT_VERSION, &payload.tag_name) {
        return Ok(CheckOutcome::UpToDate {
            latest_version: latest_clean,
        });
    }

    let installer = payload
        .assets
        .iter()
        .find(|a| {
            let low = a.name.to_ascii_lowercase();
            !a.name.contains(['/', '\\', ':', '\0'])
                && !a.name.contains("..")
                && low.starts_with("rustyphotos-setup-")
                && low.ends_with("-x64.exe")
        })
        .ok_or_else(|| {
            "New release found, but no Windows x64 installer asset is attached.".to_owned()
        })?;

    let checksums = payload
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .ok_or_else(|| {
            "New release is missing SHA256SUMS.txt — refusing unverified download.".to_owned()
        })?;

    if !is_allowed_github_url(&installer.browser_download_url)
        || !is_allowed_github_url(&checksums.browser_download_url)
        || !is_allowed_github_url(&payload.html_url)
    {
        return Err("Refused update URL outside official GitHub domains.".to_owned());
    }

    if installer.size == 0 || installer.size > MAX_INSTALLER_BYTES {
        return Err("Installer size is outside safe limits.".to_owned());
    }

    let notes_summary = clean_markdown_notes(payload.body.as_deref().unwrap_or(""));

    Ok(CheckOutcome::UpdateAvailable(UpdateInfo {
        version: latest_clean,
        release_url: payload.html_url,
        notes_summary,
        installer_name: installer.name.clone(),
        installer_url: installer.browser_download_url.clone(),
        installer_size: installer.size,
        checksums_url: checksums.browser_download_url.clone(),
    }))
}

/// Strips raw Markdown tokens (`##`, `**`, backticks) so inline Settings release notes stay clean.
pub fn clean_markdown_notes(raw: &str) -> String {
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("---"))
        .map(|line| {
            let stripped = line.trim_start_matches('#').trim();
            let cleaned = stripped.replace("**", "").replace('`', "");
            if let Some(rest) = cleaned.strip_prefix("- ") {
                format!("• {rest}")
            } else {
                cleaned
            }
        })
        .take(10)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Downloads the installer and verifies its exact SHA-256 against `SHA256SUMS.txt`.
///
/// Deletes the temporary file immediately if verification fails or is cancelled.
///
/// # Errors
/// Returns a user-facing message on network error, cancellation, or checksum mismatch.
pub fn download_and_verify<F>(
    info: &UpdateInfo,
    cancel: &CancelToken,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(f32),
{
    if !is_allowed_github_url(&info.installer_url) || !is_allowed_github_url(&info.checksums_url) {
        return Err("Blocked non-GitHub download URL.".to_owned());
    }

    let agent = build_agent(120);
    let user_agent = format!("RustyPhotos/{CURRENT_VERSION} (+https://github.com/{GITHUB_REPO})");

    // Step 1: Fetch SHA256SUMS.txt first.
    let mut sum_resp = agent
        .get(&info.checksums_url)
        .header("User-Agent", &user_agent)
        .call()
        .map_err(|e| format!("Failed downloading checksums: {e}"))?;
    let mut sum_bytes = Vec::new();
    sum_resp
        .body_mut()
        .as_reader()
        .take(MAX_CHECKSUM_BYTES)
        .read_to_end(&mut sum_bytes)
        .map_err(|e| format!("Failed reading checksums: {e}"))?;
    let sum_text = String::from_utf8(sum_bytes)
        .map_err(|_| "SHA256SUMS.txt is not valid UTF-8.".to_owned())?;
    let expected_hash = parse_checksum_for_file(&sum_text, &info.installer_name)
        .ok_or_else(|| format!("No SHA-256 entry found for {}.", info.installer_name))?;

    // Step 2: Stream installer to private per-user AppData folder while hashing.
    let update_dir = crate::state::app_data_dir().map_or_else(
        || std::env::temp_dir().join("RustyPhotos-Update"),
        |d| d.join("update"),
    );
    fs::create_dir_all(&update_dir).map_err(|e| format!("Update dir error: {e}"))?;
    if info.installer_name.contains(['/', '\\', ':']) || info.installer_name.contains("..") {
        return Err("Rejected unsafe installer filename.".to_owned());
    }
    let dest_path = update_dir.join(&info.installer_name);

    let mut inst_resp = agent
        .get(&info.installer_url)
        .header("User-Agent", &user_agent)
        .call()
        .map_err(|e| format!("Failed downloading installer: {e}"))?;
    let total_size = if info.installer_size > 0 {
        info.installer_size
    } else {
        inst_resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0)
    };
    let mut reader = inst_resp.body_mut().as_reader();
    let mut file = File::create(&dest_path).map_err(|e| format!("Cannot create file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; 32 * 1024];
    let mut downloaded: u64 = 0;

    loop {
        if cancel.is_cancelled() {
            drop(file);
            let _ = fs::remove_file(&dest_path);
            return Err("Update download cancelled.".to_owned());
        }
        let read_n = reader
            .read(&mut buf)
            .map_err(|e| format!("Download interrupted: {e}"))?;
        if read_n == 0 {
            break;
        }
        let chunk = &buf[..read_n];
        downloaded = downloaded.saturating_add(u64::try_from(read_n).unwrap_or(0));
        if downloaded > MAX_INSTALLER_BYTES {
            drop(file);
            let _ = fs::remove_file(&dest_path);
            return Err("Downloaded file exceeded maximum allowed size.".to_owned());
        }
        file.write_all(chunk)
            .map_err(|e| format!("Disk write failed: {e}"))?;
        hasher.update(chunk);

        if total_size > 0 {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let frac = (downloaded as f64 / total_size as f64).clamp(0.0, 1.0) as f32;
            on_progress(frac);
        }
    }
    drop(file);

    // Step 3: Verify exact expected byte size (when advertised) and SHA-256 match.
    if info.installer_size > 0 && downloaded != info.installer_size {
        let _ = fs::remove_file(&dest_path);
        return Err(format!(
            "Downloaded size mismatch ({downloaded} != {} bytes).",
            info.installer_size
        ));
    }
    let actual_hash = bytes_to_hex_lower(&hasher.finalize());
    if actual_hash != expected_hash {
        let _ = fs::remove_file(&dest_path);
        return Err(
            "SHA-256 verification failed! The downloaded file was deleted for safety.".to_owned(),
        );
    }

    on_progress(1.0);
    Ok(dest_path)
}

/// Launches the verified Inno Setup installer silently and restarts `RustyPhotos` after update.
///
/// # Errors
/// Returns a user-facing error if the installer file is missing or cannot start.
pub fn launch_installer(installer_path: &Path) -> Result<(), String> {
    if !installer_path.exists() {
        return Err("Verified installer file is no longer present.".to_owned());
    }
    Command::new(installer_path)
        .args(["/SILENT", "/CLOSEAPPLICATIONS", "/RESTARTAPPLICATIONS"])
        .spawn()
        .map_err(|e| format!("Failed to start installer: {e}"))?;
    Ok(())
}

fn bytes_to_hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_multi_digit_components() {
        assert!(is_newer_version("1.0.0", "v1.1.0"));
        assert!(is_newer_version("1.9.0", "v1.10.0"));
        assert!(!is_newer_version("1.2.0", "v1.2.0"));
        assert!(!is_newer_version("1.2.0", "v1.1.9"));
        assert!(!is_newer_version("1.2.0", "not-a-version"));
        assert_eq!(parse_semver("v1.2.3-rc.1"), Some((1, 2, 3)));
    }

    #[test]
    fn checksum_parser_matches_exact_filename() {
        let hash = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
        let manifest = format!(
            "{hash}  RustyPhotos-Setup-1.2.0-x64.exe\n\
             deadbeef  other.exe\n"
        );
        assert_eq!(
            parse_checksum_for_file(&manifest, "RustyPhotos-Setup-1.2.0-x64.exe").as_deref(),
            Some(hash)
        );
        assert_eq!(parse_checksum_for_file(&manifest, "missing.exe"), None);
    }

    #[test]
    fn url_allowlist_blocks_http_and_third_party_hosts() {
        assert!(is_allowed_github_url(
            "https://github.com/humayunk45423/rustyphotos/releases/tag/v1.2.0"
        ));
        assert!(is_allowed_github_url(
            "https://objects.githubusercontent.com/some/asset.exe"
        ));
        assert!(!is_allowed_github_url(
            "http://github.com/humayunk45423/rustyphotos"
        ));
        assert!(!is_allowed_github_url("https://evil.example.com/setup.exe"));
    }

    #[test]
    fn cleans_markdown_notes_for_inline_display() {
        let raw = "## v1.6.1\n\n- **Big icons:** `20px` crisp strokes\n---\n### More\nPlain line";
        assert_eq!(
            clean_markdown_notes(raw),
            "v1.6.1\n• Big icons: 20px crisp strokes\nMore\nPlain line"
        );
    }

    #[test]
    fn parses_release_tag_from_redirect_location() {
        assert_eq!(
            parse_tag_from_release_url(
                "https://github.com/humayunk45423/rustyphotos/releases/tag/v1.5.0"
            )
            .as_deref(),
            Some("v1.5.0")
        );
        assert_eq!(
            parse_tag_from_release_url("https://evil.example.com/releases/tag/v9.9.9"),
            None
        );
        assert_eq!(
            parse_tag_from_release_url(
                "https://github.com/humayunk45423/rustyphotos/releases/tag/not-semver"
            ),
            None
        );
    }
}

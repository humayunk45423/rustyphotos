//! Local offline AI model-pack verifier and People store (off by default).
//!
//! Constitution & `PRIVACY.md` guarantees:
//! - **Zero** in-app model downloads.
//! - Rejects non-commercial / banned model IDs & licenses (RMBG-1.4, InsightFace, NC, ND).
//! - Verifies exact SHA-256 of any locally imported model file.
//! - People clustering database stays strictly on local disk and offers one-click wipe.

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

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Explicitly permitted open licenses for user-imported offline model packs.
const ALLOWED_LICENSES: &[&str] = &[
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "CC0-1.0",
];

/// Explicitly banned model families / tags (non-commercial or unclear weight licenses).
const BANNED_TOKENS: &[&str] = &[
    "rmbg-1.4",
    "rmbg-2.0",
    "insightface",
    "nc",
    "non-commercial",
    "nd",
    "research-only",
];

/// Metadata manifest shipped inside a user-imported local model pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelPackManifest {
    /// Model identifier (e.g., `"yunet-face-detect"`).
    pub id: String,
    /// Task name (`face_detection`, `background_removal`, `upscale`, etc.).
    pub task: String,
    /// Exact license identifier (must match `ALLOWED_LICENSES`).
    pub license: String,
    /// Lowercase SHA-256 hex digest of the `.onnx` model file.
    pub sha256: String,
    /// Relative path to the model weights file.
    pub weights_file: String,
}

/// Validates a local model pack manifest and verifies SHA-256 of the weights file.
pub fn verify_local_model_pack(pack_dir: &Path) -> Result<ModelPackManifest, String> {
    let manifest_path = pack_dir.join("manifest.json");
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Cannot read manifest.json: {e}"))?;
    let manifest: ModelPackManifest =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid manifest JSON: {e}"))?;

    let id_low = manifest.id.to_ascii_lowercase();
    let lic_low = manifest.license.to_ascii_lowercase();
    let id_tokens: Vec<&str> = id_low.split(['-', '_', '.', ' ']).collect();
    let lic_tokens: Vec<&str> = lic_low.split(['-', '_', '.', ' ']).collect();
    for bad in BANNED_TOKENS {
        let matched = if bad.len() <= 2 {
            // Short tags ("nc", "nd") must match whole token boundaries so "enhance"/"encoder" pass.
            id_tokens.contains(bad) || lic_tokens.contains(bad)
        } else {
            id_low.contains(bad) || lic_low == *bad
        };
        if matched {
            return Err(format!(
                "Rejected model '{}': banned license or non-commercial model ({bad}).",
                manifest.id
            ));
        }
    }
    if !ALLOWED_LICENSES
        .iter()
        .any(|a| a.eq_ignore_ascii_case(manifest.license.trim()))
    {
        return Err(format!(
            "Rejected model '{}': license '{}' is not on the permissive allowlist.",
            manifest.id, manifest.license
        ));
    }
    if manifest.weights_file.contains("..")
        || manifest.weights_file.contains(['/', '\\', ':', '\0'])
    {
        return Err("Rejected model pack: unsafe weights_file path.".to_owned());
    }
    let weights_path = pack_dir.join(&manifest.weights_file);
    let meta = fs::metadata(&weights_path)
        .map_err(|e| format!("Cannot stat weights '{}': {e}", manifest.weights_file))?;
    if meta.len() > 2 * 1024 * 1024 * 1024 {
        return Err("Rejected model pack: weights file exceeds 2 GiB safety limit.".to_owned());
    }
    let mut f = fs::File::open(&weights_path)
        .map_err(|e| format!("Cannot read weights '{}': {e}", manifest.weights_file))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; 64 * 1024].into_boxed_slice();
    loop {
        use std::io::Read as _;
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("Error hashing weights '{}': {e}", manifest.weights_file))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let mut actual = String::with_capacity(64);
    for b in hasher.finalize() {
        let _ = write!(actual, "{b:02x}");
    }
    if actual != manifest.sha256.trim().to_ascii_lowercase() {
        return Err("SHA-256 verification failed for offline model pack.".to_owned());
    }
    Ok(manifest)
}

/// Local People cluster record (off by default, stored only under `%LOCALAPPDATA%\RustyPhotos\people\`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonCluster {
    /// Stable local ID.
    pub id: u64,
    /// User-assigned display name.
    pub name: String,
    /// Hidden from main People view.
    pub hidden: bool,
    /// Associated local photo paths.
    pub photo_paths: Vec<String>,
}

/// Local People database persisted as JSON.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PeopleDb {
    pub people: Vec<PersonCluster>,
}

fn people_db_path() -> Option<PathBuf> {
    crate::state::app_data_dir().map(|d| d.join("people").join("people_db.json"))
}

impl PeopleDb {
    pub fn load() -> Self {
        let Some(p) = people_db_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(p) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    #[allow(dead_code)]
    pub fn save(&self) {
        let Some(p) = people_db_path() else {
            return;
        };
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let tmp = p.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &p);
            }
        }
    }

    /// Permanently deletes all local face/people records from memory and disk.
    pub fn delete_all_face_data(&mut self) -> Result<(), String> {
        self.people.clear();
        if let Some(p) = people_db_path()
            && p.exists()
        {
            fs::remove_file(p).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// AI disclosure metadata written into export reports when generative/inpaint tools ran.
#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiDisclosure {
    pub used_generative_or_inpaint: bool,
    pub tool_note: String,
    pub app_version: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_banned_rmbg_and_insightface_and_bad_sha() {
        let dir = std::env::temp_dir().join("rustyphotos_ai_pack_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(dir.join("model.onnx"), b"fake-weights").expect("w");

        let bad = ModelPackManifest {
            id: "bria-rmbg-1.4".to_owned(),
            task: "bg_remove".to_owned(),
            license: "MIT".to_owned(),
            sha256: "00".repeat(32),
            weights_file: "model.onnx".to_owned(),
        };
        fs::write(
            dir.join("manifest.json"),
            serde_json::to_string(&bad).expect("j"),
        )
        .expect("wm");
        assert!(verify_local_model_pack(&dir).is_err());

        let mut ok_hash = String::new();
        for b in Sha256::digest(b"fake-weights") {
            let _ = write!(ok_hash, "{b:02x}");
        }
        let good = ModelPackManifest {
            id: "yunet-face-detect".to_owned(),
            task: "face_detection".to_owned(),
            license: "MIT".to_owned(),
            sha256: ok_hash,
            weights_file: "model.onnx".to_owned(),
        };
        fs::write(
            dir.join("manifest.json"),
            serde_json::to_string(&good).expect("j"),
        )
        .expect("wm");
        assert!(verify_local_model_pack(&dir).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn encoder_name_is_not_falsely_blocked_by_nc_token() {
        let dir = std::env::temp_dir().join("rustyphotos_ai_pack_nc_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(dir.join("model.onnx"), b"ok-weights").expect("w");
        let mut ok_hash = String::new();
        for b in Sha256::digest(b"ok-weights") {
            let _ = write!(ok_hash, "{b:02x}");
        }
        let good = ModelPackManifest {
            id: "image-encoder-v1".to_owned(),
            task: "embedding".to_owned(),
            license: "Apache-2.0".to_owned(),
            sha256: ok_hash,
            weights_file: "model.onnx".to_owned(),
        };
        fs::write(
            dir.join("manifest.json"),
            serde_json::to_string(&good).expect("j"),
        )
        .expect("wm");
        assert!(verify_local_model_pack(&dir).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn people_wipe_clears_all_records() {
        let mut db = PeopleDb {
            people: vec![PersonCluster {
                id: 1,
                name: "Test".to_owned(),
                hidden: false,
                photo_paths: vec!["a.jpg".to_owned()],
            }],
        };
        db.delete_all_face_data().expect("wipe");
        assert!(db.people.is_empty());
    }
}

//! Strictly lazy offline **Local AI Runtime & Vector Engine** (Part C).
//!
//! Guarantees:
//! - **0 ms startup cost & 0 MB RAM loaded at boot** — Viewer and Gallery opening NEVER load
//!   any AI DLL or model weight file.
//! - **GNU/MinGW-safe** — inspects optional user-placed `onnxruntime.dll` / `DirectML.dll`
//!   without breaking `x86_64-pc-windows-gnu` compilation or introducing network downloads.
//! - Complete pure-Rust **Semantic Vector Search** (`SemanticIndex`) and **Face Embedding
//!   Clusterer** (`cluster_embeddings`) ready for verified `SigLIP 2` / `SFace` outputs.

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

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::ai_packs::{ModelPackManifest, verify_local_model_pack};
use crate::state::app_data_dir;

/// Honest runtime inspection status shown in Settings → AI & Models.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct AiRuntimeStatus {
    pub onnxruntime_dll_found: bool,
    pub directml_dll_found: bool,
    pub installed_packs: Vec<ModelPackManifest>,
    pub loaded_in_ram: bool,
    pub summary: String,
}

fn models_dir() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("models"))
}

#[allow(dead_code)]
fn semantic_index_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("search_index.json"))
}

/// Checks whether optional `onnxruntime.dll` / `DirectML.dll` sit next to the exe or in
/// `%LOCALAPPDATA%\RustyPhotos\models\`, and lists verified installed packs.
pub fn inspect_runtime_status() -> AiRuntimeStatus {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let mdir = models_dir();
    let check_dll = |name: &str| {
        exe_dir.as_ref().is_some_and(|d| d.join(name).exists())
            || mdir.as_ref().is_some_and(|d| d.join(name).exists())
    };
    let ort = check_dll("onnxruntime.dll");
    let dml = check_dll("DirectML.dll");
    let packs = list_installed_packs();
    let summary = if ort {
        format!(
            "Lazy runtime ready (0 MB at boot) · {} pack(s) · DirectML: {}",
            packs.len(),
            if dml { "found" } else { "CPU fallback" }
        )
    } else {
        format!(
            "Lazy mode (0 MB at boot) · {} verified pack(s) · Optional onnxruntime.dll not placed yet.",
            packs.len()
        )
    };
    AiRuntimeStatus {
        onnxruntime_dll_found: ort,
        directml_dll_found: dml,
        installed_packs: packs,
        loaded_in_ram: false,
        summary,
    }
}

/// Lists all valid SHA-256-verified packs stored in `%LOCALAPPDATA%\RustyPhotos\models\`.
pub fn list_installed_packs() -> Vec<ModelPackManifest> {
    let Some(dir) = models_dir() else {
        return Vec::new();
    };
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir()
            && let Ok(m) = verify_local_model_pack(&p)
        {
            out.push(m);
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Verifies a user-supplied pack folder (license allowlist + exact SHA-256) and installs
/// it into local managed storage (`%LOCALAPPDATA%\RustyPhotos\models\<id>\`).
pub fn install_verified_pack(src_dir: &Path) -> Result<ModelPackManifest, String> {
    let manifest = verify_local_model_pack(src_dir)?;
    let Some(base) = models_dir() else {
        return Err("Cannot resolve local AppData directory.".to_owned());
    };
    if manifest.id.is_empty()
        || !manifest
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Invalid model pack ID (use letters, digits, '-' or '_').".to_owned());
    }
    let dest = base.join(&manifest.id);
    fs::create_dir_all(&dest).map_err(|e| format!("Cannot create models folder: {e}"))?;
    fs::copy(src_dir.join("manifest.json"), dest.join("manifest.json"))
        .map_err(|e| format!("Copy manifest failed: {e}"))?;
    fs::copy(
        src_dir.join(&manifest.weights_file),
        dest.join(&manifest.weights_file),
    )
    .map_err(|e| format!("Copy weights failed: {e}"))?;
    // Re-verify installed destination to defeat TOCTOU swaps between check and copy.
    crate::ai_packs::verify_local_model_pack(&dest)
        .inspect_err(|_| {
            let _ = fs::remove_dir_all(&dest);
        })
        .map(|_| manifest)
}

/// Removes all installed local model packs (frees disk space immediately).
pub fn remove_all_packs() -> Result<usize, String> {
    let Some(base) = models_dir() else {
        return Ok(0);
    };
    if !base.exists() {
        return Ok(0);
    }
    let mut removed = 0_usize;
    let rd = fs::read_dir(&base).map_err(|e| e.to_string())?;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() && fs::remove_dir_all(&p).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Tracks lazy idle lifecycle so sessions unload after inactivity.
#[derive(Debug, Default)]
pub struct AiLifecycle {
    pub active_model_id: Option<String>,
    pub last_used: Option<Instant>,
}

impl AiLifecycle {
    #[allow(dead_code)]
    pub fn mark_used(&mut self, model_id: &str) {
        self.active_model_id = Some(model_id.to_owned());
        self.last_used = Some(Instant::now());
    }

    pub fn unload_if_idle(&mut self, max_idle_secs: u64) -> bool {
        if let Some(t) = self.last_used
            && t.elapsed().as_secs() >= max_idle_secs
        {
            self.active_model_id = None;
            self.last_used = None;
            return true;
        }
        false
    }
}

/// Single L2-normalized embedding record for local semantic search.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingEntry {
    pub path: String,
    pub vector: Vec<f32>,
}

/// Local offline vector index (persisted JSON, ready for `SigLIP 2` embeddings).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SemanticIndex {
    pub entries: Vec<EmbeddingEntry>,
}

impl SemanticIndex {
    #[allow(dead_code)]
    pub fn load() -> Self {
        let Some(p) = semantic_index_path() else {
            return Self::default();
        };
        fs::read_to_string(p)
            .ok()
            .and_then(|r| serde_json::from_str(&r).ok())
            .unwrap_or_default()
    }

    #[allow(dead_code)]
    pub fn save(&self) {
        let Some(p) = semantic_index_path() else {
            return;
        };
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(j) = serde_json::to_string(self) {
            let _ = fs::write(p, j);
        }
    }

    /// Inserts or updates a photo embedding vector (stored L2-normalized).
    #[allow(dead_code)]
    pub fn upsert(&mut self, path: impl Into<String>, vec: &[f32]) {
        let norm = l2_normalize(vec);
        let key = path.into();
        if let Some(existing) = self.entries.iter_mut().find(|e| e.path == key) {
            existing.vector = norm;
        } else {
            self.entries.push(EmbeddingEntry {
                path: key,
                vector: norm,
            });
        }
    }

    /// Returns top-`k` photo paths ranked by cosine similarity against `query`.
    #[allow(dead_code)]
    pub fn search_top_k(&self, query: &[f32], k: usize) -> Vec<(String, f32)> {
        let q = l2_normalize(query);
        let mut scored: Vec<(String, f32)> = self
            .entries
            .iter()
            .map(|e| (e.path.clone(), dot_product(&q, &e.vector)))
            .collect();
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(k);
        scored
    }
}

/// Normalizes a vector to unit L2 length.
#[allow(dead_code)]
pub fn l2_normalize(v: &[f32]) -> Vec<f32> {
    let mag = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if mag <= 1e-6 {
        return v.to_vec();
    }
    v.iter().map(|x| x / mag).collect()
}

/// Computes dot product (cosine similarity when both inputs are L2-normalized).
#[allow(dead_code)]
pub fn dot_product(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

/// Deterministic greedy cosine-threshold clusterer for local face embeddings (`SFace`/`AuraFace`).
/// Returns groups of item indices belonging to the same person.
#[allow(dead_code)]
pub fn cluster_embeddings(embeddings: &[Vec<f32>], cosine_threshold: f32) -> Vec<Vec<usize>> {
    let norm: Vec<Vec<f32>> = embeddings.iter().map(|v| l2_normalize(v)).collect();
    let mut centroids: Vec<Vec<f32>> = Vec::new();
    let mut clusters: Vec<Vec<usize>> = Vec::new();

    for (idx, emb) in norm.iter().enumerate() {
        let mut best: Option<(usize, f32)> = None;
        for (cid, cen) in centroids.iter().enumerate() {
            let sim = dot_product(emb, cen);
            if sim >= cosine_threshold && best.is_none_or(|(_, bs)| sim > bs) {
                best = Some((cid, sim));
            }
        }
        if let Some((cid, _)) = best {
            clusters[cid].push(idx);
            let n = clusters[cid].len() as f32;
            let mut sum = vec![0_f32; emb.len()];
            for &m in &clusters[cid] {
                for (i, &val) in norm[m].iter().enumerate() {
                    if i < sum.len() {
                        sum[i] += val;
                    }
                }
            }
            for x in &mut sum {
                *x /= n;
            }
            centroids[cid] = l2_normalize(&sum);
        } else {
            centroids.push(emb.clone());
            clusters.push(vec![idx]);
        }
    }
    clusters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_index_and_face_clustering_work() {
        let mut idx = SemanticIndex::default();
        idx.upsert("sunset.jpg", &[1.0, 0.0, 0.0]);
        idx.upsert("ocean.jpg", &[0.0, 1.0, 0.0]);
        idx.upsert("dusk.jpg", &[0.9, 0.2, 0.0]);
        let top = idx.search_top_k(&[1.0, 0.05, 0.0], 2);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].0, "sunset.jpg");
        assert_eq!(top[1].0, "dusk.jpg");

        let faces = vec![
            vec![1.0, 0.0, 0.0],
            vec![0.98, 0.1, 0.0],
            vec![0.0, 1.0, 0.0],
        ];
        let cl = cluster_embeddings(&faces, 0.85);
        assert_eq!(cl.len(), 2);
        assert_eq!(cl[0], vec![0, 1]);
        assert_eq!(cl[1], vec![2]);

        let mut life = AiLifecycle::default();
        life.mark_used("yunet");
        assert!(!life.unload_if_idle(60));
        assert!(life.unload_if_idle(0));
    }
}

//! Extended offline forensic analysis engine (`RustyPhotos 1.8.0.md` §6).
//!
//! All analysis overlays (ELA, Noise map, Bit-plane, Clone detection) are strictly
//! **indicators, not proof**. Originals are always opened read-only; cleaning writes
//! strictly to a new copy and verifies what metadata remains.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_lossless,
    clippy::many_single_char_names,
    clippy::missing_errors_doc,
    clippy::doc_markdown,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::needless_range_loop,
    clippy::manual_midpoint,
    clippy::chunks_exact_to_as_chunks,
    clippy::suboptimal_flops
)]
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::Path;

use image::{DynamicImage, ImageBuffer, ImageFormat as ImgFmt, Rgba};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{CodecError, Result};

/// Parses JPEG Quantization Tables (`DQT`, marker `0xFFDB`) from raw bytes.
pub fn parse_jpeg_dqt(bytes: &[u8]) -> Vec<String> {
    let mut tables = Vec::new();
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return tables;
    }
    let mut pos = 2_usize;
    while pos + 4 <= bytes.len() {
        if bytes[pos] != 0xFF {
            pos += 1;
            continue;
        }
        let marker = bytes[pos + 1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        if marker == 0x00 || (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
            pos += 2;
            continue;
        }
        let seg_len = u16::from_be_bytes([bytes[pos + 2], bytes[pos + 3]]) as usize;
        if seg_len < 2 || pos + 2 + seg_len > bytes.len() {
            break;
        }
        if marker == 0xDB {
            let mut off = pos + 4;
            let end = pos + 2 + seg_len;
            while off < end {
                let pq_tq = bytes[off];
                let precision = pq_tq >> 4;
                let table_id = pq_tq & 0x0F;
                let entry_bytes = if precision == 0 { 64 } else { 128 };
                off += 1;
                if off + entry_bytes <= end {
                    let preview: String = (0..8)
                        .map(|i| {
                            if precision == 0 {
                                format!("{:3}", bytes[off + i])
                            } else {
                                let v = u16::from_be_bytes([
                                    bytes[off + i * 2],
                                    bytes[off + i * 2 + 1],
                                ]);
                                format!("{v:3}")
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    let kind = if table_id == 0 { "Luma" } else { "Chroma" };
                    tables.push(format!(
                        "DQT #{table_id} ({kind}, {}-bit): [{preview} ...]",
                        if precision == 0 { 8 } else { 16 }
                    ));
                    off += entry_bytes;
                } else {
                    break;
                }
            }
        }
        pos += 2 + seg_len;
    }
    tables
}

/// Checks for offline C2PA / Content Credentials (`jumb` / `c2pa` marker) without trusting online stores.
pub fn inspect_c2pa_offline(bytes: &[u8]) -> Option<String> {
    let has_c2pa = bytes.windows(4).any(|w| w == b"c2pa" || w == b"C2PA");
    let has_jumbf = bytes.windows(4).any(|w| w == b"jumb");
    if !has_c2pa && !has_jumbf {
        return None;
    }
    Some(
        "C2PA/JUMBF manifest marker detected. Signature not verifiable offline (no trust store bundled)."
            .to_owned(),
    )
}

/// Extracts simple IPTC IIM (`0x1C 0x02 <dataset>`) string records from raw bytes.
pub fn parse_iptc_iim(bytes: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut i = 0_usize;
    while i + 5 < bytes.len() && out.len() < 40 {
        if bytes[i] == 0x1C && bytes[i + 1] == 0x02 {
            let ds = bytes[i + 2];
            let len = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as usize;
            if len > 0 && len < 512 && i + 5 + len <= bytes.len() {
                let label = match ds {
                    5 => "ObjectName",
                    25 => "Keywords",
                    55 => "DateCreated",
                    80 => "By-line",
                    105 => "Headline",
                    110 => "Credit",
                    116 => "Copyright",
                    120 => "Caption",
                    _ => "IIM-Tag",
                };
                let val = String::from_utf8_lossy(&bytes[i + 5..i + 5 + len])
                    .trim()
                    .to_owned();
                if !val.is_empty() && val.chars().all(|c| !c.is_control()) {
                    out.push((format!("{label} (2:{ds})"), val));
                }
                i += 5 + len;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Error Level Analysis (ELA) heatmap — re-encodes in memory at Q90 and amplifies abs diff.
/// **Indicator, not proof.**
pub fn compute_ela_rgba(width: u32, height: u32, rgba: &[u8], gain: f32) -> Result<Vec<u8>> {
    let Some(img) = ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, rgba.to_vec()) else {
        return Err(CodecError::Decode {
            path: "ela".into(),
            message: "invalid RGBA buffer".to_owned(),
        });
    };
    let mut jpeg = Vec::new();
    let mut cur = std::io::Cursor::new(&mut jpeg);
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cur, 90);
    enc.encode_image(&DynamicImage::ImageRgba8(img).to_rgb8())
        .map_err(|e| CodecError::Decode {
            path: "ela".into(),
            message: e.to_string(),
        })?;
    let recomp = image::load_from_memory_with_format(&jpeg, ImgFmt::Jpeg)
        .map_err(|e| CodecError::Decode {
            path: "ela".into(),
            message: e.to_string(),
        })?
        .to_rgba8()
        .into_raw();
    let mut out = vec![0_u8; rgba.len()];
    let g = if gain.is_finite() {
        gain.clamp(4.0, 40.0)
    } else {
        16.0
    };
    for (i, dst) in out.chunks_exact_mut(4).enumerate() {
        let o = i * 4;
        dst[0] = ((f32::from(rgba[o]) - f32::from(recomp[o])).abs() * g).min(255.0) as u8;
        dst[1] = ((f32::from(rgba[o + 1]) - f32::from(recomp[o + 1])).abs() * g).min(255.0) as u8;
        dst[2] = ((f32::from(rgba[o + 2]) - f32::from(recomp[o + 2])).abs() * g).min(255.0) as u8;
        dst[3] = 255;
    }
    Ok(out)
}

/// High-pass noise residual indicator map. **Indicator, not proof.**
pub fn compute_noise_map_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let Some(expected) = w.checked_mul(h).and_then(|n| n.checked_mul(4)) else {
        return Vec::new();
    };
    if w == 0 || h == 0 || rgba.len() < expected {
        return Vec::new();
    }
    let mut out = vec![0_u8; expected];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let lum_at = |xx: usize, yy: usize| -> f32 {
                let o = (yy * w + xx) * 4;
                0.299 * f32::from(rgba[o])
                    + 0.587 * f32::from(rgba[o + 1])
                    + 0.114 * f32::from(rgba[o + 2])
            };
            let c = lum_at(x, y);
            let n = if x > 0 && x + 1 < w && y > 0 && y + 1 < h {
                (lum_at(x - 1, y) + lum_at(x + 1, y) + lum_at(x, y - 1) + lum_at(x, y + 1)) * 0.25
            } else {
                c
            };
            let diff = ((c - n).abs() * 14.0).min(255.0) as u8;
            out[i] = diff;
            out[i + 1] = diff;
            out[i + 2] = diff;
            out[i + 3] = 255;
        }
    }
    out
}

/// Extracts a single color channel (`0=R, 1=G, 2=B`) and optional bit plane (`0..=7`, or `255` = full byte).
pub fn extract_channel_bitplane(rgba: &[u8], channel: usize, bit: u8) -> Vec<u8> {
    let ch = channel.min(2);
    let mut out = vec![0_u8; rgba.len()];
    for (src, dst) in rgba.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
        let v = if bit <= 7 {
            if ((src[ch] >> bit) & 1) != 0 { 255 } else { 0 }
        } else {
            src[ch]
        };
        dst[0] = v;
        dst[1] = v;
        dst[2] = v;
        dst[3] = 255;
    }
    out
}

/// Simple 8×8 quantized block-match copy/clone indicator heatmap. **Indicator, not proof.**
pub fn compute_clone_heatmap_rgba(width: u32, height: u32, rgba: &[u8]) -> (Vec<u8>, usize) {
    let (w, h) = (width as usize, height as usize);
    let Some(expected) = w.checked_mul(h).and_then(|n| n.checked_mul(4)) else {
        return (Vec::new(), 0);
    };
    if w == 0 || h == 0 || rgba.len() < expected {
        return (Vec::new(), 0);
    }
    let mut map: HashMap<u64, Vec<(usize, usize)>> = HashMap::new();
    let step = 8_usize;
    let bw = w / step;
    let bh = h / step;
    for by in 0..bh {
        for bx in 0..bw {
            let mut hash = 0_u64;
            let mut variance = 0_i32;
            let first = ((by * step) * w + (bx * step)) * 4;
            let f_lum = i32::from(rgba[first]);
            for dy in [0_usize, 3, 6] {
                for dx in [0_usize, 3, 6] {
                    let o = ((by * step + dy) * w + (bx * step + dx)) * 4;
                    let q = (u64::from(rgba[o]) >> 4) << 8
                        | (u64::from(rgba[o + 1]) >> 4) << 4
                        | (u64::from(rgba[o + 2]) >> 4);
                    hash = hash.wrapping_mul(131).wrapping_add(q);
                    variance += (i32::from(rgba[o]) - f_lum).abs();
                }
            }
            // Ignore flat solid-color regions (sky/walls) so indicator highlights textured clones.
            if variance > 64 {
                map.entry(hash).or_default().push((bx, by));
            }
        }
    }
    let mut out = rgba.to_vec();
    // Dim base image so matches stand out cleanly.
    for px in out.chunks_exact_mut(4) {
        px[0] /= 3;
        px[1] /= 3;
        px[2] /= 3;
        px[3] = 255;
    }
    let mut match_groups = 0_usize;
    for coords in map.values() {
        if coords.len() >= 2 && coords.len() <= 24 {
            match_groups += 1;
            for &(bx, by) in coords {
                for dy in 0..step {
                    for dx in 0..step {
                        let o = ((by * step + dy) * w + (bx * step + dx)) * 4;
                        out[o] = 255;
                        out[o + 1] = 80;
                        out[o + 2] = 40;
                        out[o + 3] = 255;
                    }
                }
            }
        }
    }
    (out, match_groups)
}

/// Computes absolute pixel difference visualization between two same-sized RGBA images.
pub fn compute_diff_rgba(a: &[u8], b: &[u8]) -> Vec<u8> {
    let len = (a.len().min(b.len()) / 4) * 4;
    let mut out = vec![0_u8; len];
    for i in (0..len).step_by(4) {
        out[i] = ((i16::from(a[i]) - i16::from(b[i])).abs() * 3).min(255) as u8;
        out[i + 1] = ((i16::from(a[i + 1]) - i16::from(b[i + 1])).abs() * 3).min(255) as u8;
        out[i + 2] = ((i16::from(a[i + 2]) - i16::from(b[i + 2])).abs() * 3).min(255) as u8;
        out[i + 3] = 255;
    }
    out
}

/// Saves trailing appended bytes (after logical container end) to a user-chosen file.
pub fn extract_appended_bytes(
    src_bytes: &[u8],
    trailing_count: usize,
    out_path: &Path,
) -> Result<()> {
    if trailing_count == 0 || trailing_count > src_bytes.len() {
        return Err(CodecError::Decode {
            path: out_path.to_path_buf(),
            message: "No appended trailing bytes found.".to_owned(),
        });
    }
    let slice = &src_bytes[src_bytes.len() - trailing_count..];
    fs::write(out_path, slice).map_err(|e| CodecError::Decode {
        path: out_path.to_path_buf(),
        message: e.to_string(),
    })
}

/// Re-encodes decoded pixels strictly to a **new copy** with zero EXIF/XMP/IPTC/GPS metadata.
pub fn clean_metadata_to_copy(
    width: u32,
    height: u32,
    rgba: &[u8],
    dest_path: &Path,
) -> Result<()> {
    crate::editor::save_rgba_copy(dest_path, width, height, rgba)
}

/// Append-only SHA-256 hash-chained case log entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseLogEntry {
    /// Entry sequence index (0, 1, 2, ...).
    pub seq: u64,
    /// Unix epoch timestamp seconds.
    pub timestamp_unix: u64,
    /// Target file name.
    pub file_name: String,
    /// Target file SHA-256 digest.
    pub file_sha256: String,
    /// Action performed (`inspect`, `export_report`, `clean_copy`, etc.).
    pub action: String,
    /// Previous entry hash (`"GENESIS"` for seq 0).
    pub prev_hash: String,
    /// SHA-256 hash of this entry linked to `prev_hash`.
    pub entry_hash: String,
}

/// Appends one tamper-evident hash-chained record to `case_log.jsonl`.
pub fn append_case_log(
    log_path: &Path,
    file_name: &str,
    file_sha256: &str,
    action: &str,
) -> Result<CaseLogEntry> {
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let (seq, prev_hash) = if log_path.exists() {
        let txt = fs::read_to_string(log_path).map_err(|e| CodecError::Decode {
            path: log_path.to_path_buf(),
            message: e.to_string(),
        })?;
        if let Some(last_line) = txt.lines().rev().find(|l| !l.trim().is_empty()) {
            let last: CaseLogEntry =
                serde_json::from_str(last_line).map_err(|e| CodecError::Decode {
                    path: log_path.to_path_buf(),
                    message: format!("Corrupt case log tail: {e}"),
                })?;
            (last.seq.saturating_add(1), last.entry_hash)
        } else {
            (0, "GENESIS".to_owned())
        }
    } else {
        (0, "GENESIS".to_owned())
    };
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let payload = case_log_payload(seq, ts, file_name, file_sha256, action, &prev_hash);
    let digest = Sha256::digest(payload.as_bytes());
    let mut entry_hash = String::with_capacity(64);
    for b in digest {
        let _ = write!(entry_hash, "{b:02x}");
    }
    let entry = CaseLogEntry {
        seq,
        timestamp_unix: ts,
        file_name: file_name.to_owned(),
        file_sha256: file_sha256.to_owned(),
        action: action.to_owned(),
        prev_hash,
        entry_hash,
    };
    let line = serde_json::to_string(&entry).map_err(|e| CodecError::Decode {
        path: log_path.to_path_buf(),
        message: e.to_string(),
    })?;
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .map_err(|e| CodecError::Decode {
            path: log_path.to_path_buf(),
            message: e.to_string(),
        })?;
    writeln!(f, "{line}").map_err(|e| CodecError::Decode {
        path: log_path.to_path_buf(),
        message: e.to_string(),
    })?;
    Ok(entry)
}

/// Verifies integrity of an entire hash-chained `case_log.jsonl`.
pub fn verify_case_log(log_path: &Path) -> bool {
    let Ok(txt) = fs::read_to_string(log_path) else {
        return false;
    };
    let mut expected_prev = "GENESIS".to_owned();
    for (idx, line) in txt.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let Ok(e) = serde_json::from_str::<CaseLogEntry>(line) else {
            return false;
        };
        if e.seq != idx as u64 || e.prev_hash != expected_prev {
            return false;
        }
        let payload = case_log_payload(
            e.seq,
            e.timestamp_unix,
            &e.file_name,
            &e.file_sha256,
            &e.action,
            &e.prev_hash,
        );
        let mut h = String::with_capacity(64);
        for b in Sha256::digest(payload.as_bytes()) {
            let _ = write!(h, "{b:02x}");
        }
        if h != e.entry_hash {
            return false;
        }
        expected_prev = e.entry_hash;
    }
    true
}

/// Canonical JSON array hash payload prevents delimiter injection (e.g. `|` in filenames).
fn case_log_payload(
    seq: u64,
    ts: u64,
    file_name: &str,
    file_sha256: &str,
    action: &str,
    prev_hash: &str,
) -> String {
    serde_json::to_string(&(seq, ts, file_name, file_sha256, action, prev_hash)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_log_chain_verifies_and_detects_tamper() {
        let p = std::env::temp_dir().join("rustyphotos_case_log_test.jsonl");
        let _ = fs::remove_file(&p);
        append_case_log(&p, "a.jpg", "deadbeef", "inspect").expect("e1");
        append_case_log(&p, "b.png", "cafebabe", "clean_copy").expect("e2");
        assert!(verify_case_log(&p));
        let tampered = fs::read_to_string(&p)
            .expect("read")
            .replace("a.jpg", "z.jpg");
        fs::write(&p, tampered).expect("write");
        assert!(!verify_case_log(&p));
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn ela_and_noise_and_bitplane_produce_expected_sizes() {
        let rgba = [128_u8, 64, 200, 255].repeat(16 * 16);
        let ela = compute_ela_rgba(16, 16, &rgba, 12.0).expect("ela");
        assert_eq!(ela.len(), rgba.len());
        assert_eq!(compute_noise_map_rgba(16, 16, &rgba).len(), rgba.len());
        assert_eq!(extract_channel_bitplane(&rgba, 0, 7).len(), rgba.len());
    }

    #[test]
    fn detects_c2pa_and_dqt_safely() {
        assert!(inspect_c2pa_offline(b"header jumb c2pa data").is_some());
        assert!(inspect_c2pa_offline(b"plain image").is_none());
        let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xDB, 0x00, 0x43, 0x00];
        jpg.extend_from_slice(&[16_u8; 64]);
        jpg.extend_from_slice(&[0xFF, 0xD9]);
        let dqts = parse_jpeg_dqt(&jpg);
        assert_eq!(dqts.len(), 1);
        assert!(dqts[0].contains("Luma"));
    }

    #[test]
    fn case_log_handles_pipe_injection_and_rejects_corrupt_tail() {
        let p = std::env::temp_dir().join("rustyphotos_case_log_bounty.jsonl");
        let _ = fs::remove_file(&p);
        append_case_log(&p, "a|b.jpg", "deadbeef", "inspect|x").expect("e1");
        assert!(verify_case_log(&p));
        let mut bad = fs::read_to_string(&p).expect("r");
        bad.push_str("{corrupt-tail\n");
        fs::write(&p, bad).expect("w");
        assert!(append_case_log(&p, "c.jpg", "1234", "inspect").is_err());
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn forensic_vis_handles_short_buffers_without_panic() {
        let short = vec![10_u8, 20, 30, 255, 40, 50];
        assert!(compute_noise_map_rgba(16, 16, &short).is_empty());
        let (hm, cnt) = compute_clone_heatmap_rgba(16, 16, &short);
        assert!(hm.is_empty());
        assert_eq!(cnt, 0);
        let diff = compute_diff_rgba(&short, &[1, 2, 3, 255, 4, 5]);
        assert_eq!(diff.len(), 4);
    }
}

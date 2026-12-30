//! Deep binary/forensic image analyzer and non-destructive sidecar metadata editor.
//!
//! Extracts hashes (`SHA-256`, `BLAKE3`), magic-byte signature & mismatch warnings,
//! Shannon entropy, trailing/appended steganography data, container chunk/segment maps
//! (PNG chunks / JPEG markers), embedded text/comments/XMP/C2PA/ICC markers, hex header
//! dump, and ALL raw EXIF tag/value pairs.

use std::fmt::Write as _;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use exif::{In, Reader, Tag};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Complete forensic/technical report pulled from raw image bytes.
#[derive(Debug, Clone, Default)]
pub struct ForensicReport {
    /// Exact byte size on disk.
    pub byte_size: u64,
    /// `SHA-256` lowercase hex digest.
    pub sha256: String,
    /// `BLAKE3` lowercase hex digest.
    pub blake3: String,
    /// Magic-byte detected format label.
    pub detected_magic: String,
    /// MIME type derived from magic signature.
    pub mime_type: String,
    /// Warning if file extension disagrees with magic signature.
    pub signature_warning: Option<String>,
    /// Whole-file Shannon entropy (`0.0..=8.0` bits/byte).
    pub shannon_entropy: f64,
    /// Bytes found after the logical container terminator (`FF D9`, `IEND`, `3B`).
    pub trailing_bytes: usize,
    /// Detected high-value metadata/forensic markers (`XMP`, `C2PA`, `EXIF`, `ICC`, etc.).
    pub markers_found: Vec<String>,
    /// Classic `xxd`-style hex + ASCII dump of the first 64 bytes.
    pub hex_header: String,
    /// Container chunk/marker structure summary (PNG chunks or JPEG segments).
    pub container_map: Vec<String>,
    /// Embedded comments & text chunks (JPEG `COM`, PNG `tEXt`/`iTXt`).
    pub embedded_text: Vec<String>,
    /// Every raw EXIF `(IFD, TagName, Value)` entry extracted.
    pub all_exif_tags: Vec<(String, String, String)>,
    /// Optional GPS decimal summary if present in EXIF.
    pub gps_summary: Option<String>,
}

impl ForensicReport {
    /// Renders a clean plain-text forensic report ready for clipboard / DFIR notes.
    pub fn to_plain_text(&self, file_name: &str) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "=== RustyPhotos Forensic Report: {file_name} ===");
        let _ = writeln!(out, "Bytes: {}", self.byte_size);
        let _ = writeln!(out, "Magic: {} ({})", self.detected_magic, self.mime_type);
        if let Some(w) = &self.signature_warning {
            let _ = writeln!(out, "WARNING: {w}");
        }
        let _ = writeln!(out, "SHA-256: {}", self.sha256);
        let _ = writeln!(out, "BLAKE3:  {}", self.blake3);
        let _ = writeln!(
            out,
            "Shannon Entropy: {:.3} bits/byte",
            self.shannon_entropy
        );
        let _ = writeln!(out, "Trailing Appended Bytes: {}", self.trailing_bytes);
        if let Some(gps) = &self.gps_summary {
            let _ = writeln!(out, "GPS: {gps}");
        }
        if !self.markers_found.is_empty() {
            let _ = writeln!(out, "Markers: {}", self.markers_found.join(", "));
        }
        let _ = writeln!(out, "\n--- Header Hex (64 bytes) ---\n{}", self.hex_header);
        if !self.container_map.is_empty() {
            let _ = writeln!(out, "\n--- Container Structure ---");
            for line in &self.container_map {
                let _ = writeln!(out, "{line}");
            }
        }
        if !self.embedded_text.is_empty() {
            let _ = writeln!(out, "\n--- Embedded Text / Comments ---");
            for line in &self.embedded_text {
                let _ = writeln!(out, "{line}");
            }
        }
        if !self.all_exif_tags.is_empty() {
            let _ = writeln!(
                out,
                "\n--- All Raw EXIF Tags ({}) ---",
                self.all_exif_tags.len()
            );
            for (ifd, tag, val) in &self.all_exif_tags {
                let _ = writeln!(out, "[{ifd}] {tag}: {val}");
            }
        }
        out
    }
}

/// Non-destructive user metadata stored in `<image>.rphoto.json` (originals never mutated).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarMeta {
    /// Editable caption / title.
    pub caption: String,
    /// Comma-separated or clean user tags.
    pub tags: String,
    /// Star rating (`0..=5`).
    pub rating: u8,
    /// Free-form notes (investigation, location, shoot notes).
    pub notes: String,
}

impl SidecarMeta {
    /// Returns the sidecar JSON path next to `image_path` (`photo.jpg.rphoto.json`).
    pub fn sidecar_path(image_path: &Path) -> PathBuf {
        let mut s = image_path.as_os_str().to_os_string();
        s.push(".rphoto.json");
        PathBuf::from(s)
    }

    /// Loads sidecar metadata if present; returns defaults otherwise.
    pub fn load(image_path: &Path) -> Self {
        let p = Self::sidecar_path(image_path);
        fs::read_to_string(p)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    /// Saves sidecar metadata cleanly without touching the original image file.
    ///
    /// # Errors
    /// Returns an IO/JSON error message if writing fails.
    pub fn save(&self, image_path: &Path) -> Result<(), String> {
        let p = Self::sidecar_path(image_path);
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(p, json).map_err(|e| e.to_string())
    }
}

/// Analyzes raw image bytes and returns a deep [`ForensicReport`].
pub fn analyze_bytes(path: &Path, bytes: &[u8]) -> ForensicReport {
    let mut sha = Sha256::new();
    sha.update(bytes);
    let sha256 = to_hex(&sha.finalize());
    let blake3 = blake3::hash(bytes).to_hex().to_string();

    let (detected_magic, mime_type, expected_exts) = detect_magic(bytes);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let signature_warning =
        if !ext.is_empty() && !expected_exts.is_empty() && !expected_exts.contains(&ext.as_str()) {
            Some(format!(
                "Extension `.{ext}` mismatches magic signature `{detected_magic}`!"
            ))
        } else {
            None
        };

    let shannon_entropy = compute_entropy(bytes);
    let hex_header = format_hex_dump(&bytes[..bytes.len().min(64)]);
    let (container_map, embedded_text, trailing_bytes) = parse_container(bytes);
    let markers_found = detect_markers(bytes);
    let (all_exif_tags, gps_summary) = dump_all_exif(bytes);

    ForensicReport {
        byte_size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        sha256,
        blake3,
        detected_magic: detected_magic.to_owned(),
        mime_type: mime_type.to_owned(),
        signature_warning,
        shannon_entropy,
        trailing_bytes,
        markers_found,
        hex_header,
        container_map,
        embedded_text,
        all_exif_tags,
        gps_summary,
    }
}

/// Extracts the embedded JPEG thumbnail inside EXIF IFD1 if present (instant first-frame!).
pub fn extract_exif_thumbnail_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    // Only scan the first 256 KiB where EXIF APP1 lives.
    let head = &bytes[..bytes.len().min(262_144)];
    if head.len() < 32 || head[0] != 0xFF || head[1] != 0xD8 {
        return None;
    }
    // Look for a second SOI marker (`FF D8 FF`) inside APP1 followed by EOI (`FF D9`).
    let start = head[2..]
        .windows(3)
        .position(|w| w[0] == 0xFF && w[1] == 0xD8 && w[2] == 0xFF)
        .map(|i| i + 2)?;
    let tail = &head[start..];
    let end = tail
        .windows(2)
        .position(|w| w[0] == 0xFF && w[1] == 0xD9)
        .map(|i| i + 2)?;
    if end > 512 && end < 120_000 {
        Some(tail[..end].to_vec())
    } else {
        None
    }
}

fn detect_magic(bytes: &[u8]) -> (&'static str, &'static str, &'static [&'static str]) {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        ("JPEG", "image/jpeg", &["jpg", "jpeg", "jpe", "jfif"])
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("PNG", "image/png", &["png", "apng"])
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        ("GIF", "image/gif", &["gif"])
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        ("WebP", "image/webp", &["webp"])
    } else if bytes.starts_with(b"BM") {
        ("BMP", "image/bmp", &["bmp", "dib"])
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        (
            "TIFF",
            "image/tiff",
            &["tif", "tiff", "dng", "nef", "cr2", "arw"],
        )
    } else if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        ("ICO", "image/x-icon", &["ico"])
    } else if bytes.starts_with(b"DDS ") {
        ("DDS", "image/vnd-ms.dds", &["dds"])
    } else if bytes.starts_with(b"8BPS") {
        ("PSD", "image/vnd.adobe.photoshop", &["psd"])
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        (
            "ISOBMFF (HEIC/AVIF)",
            "image/heif",
            &["heic", "heif", "avif"],
        )
    } else {
        ("Unknown", "application/octet-stream", &[])
    }
}

#[allow(clippy::cast_precision_loss)]
fn compute_entropy(bytes: &[u8]) -> f64 {
    if bytes.is_empty() {
        return 0.0;
    }
    let mut counts = [0_u64; 256];
    for &b in bytes {
        counts[usize::from(b)] += 1;
    }
    let len = bytes.len() as f64;
    let mut entropy = 0.0;
    for c in counts {
        if c > 0 {
            let p = c as f64 / len;
            entropy -= p * p.log2();
        }
    }
    entropy
}

fn format_hex_dump(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (row_idx, chunk) in bytes.chunks(16).enumerate() {
        let _ = write!(out, "{:04X}: ", row_idx * 16);
        for i in 0..16 {
            if let Some(b) = chunk.get(i) {
                let _ = write!(out, "{b:02X} ");
            } else {
                out.push_str("   ");
            }
        }
        out.push(' ');
        for &b in chunk {
            let ch = if (0x20..=0x7E).contains(&b) {
                char::from(b)
            } else {
                '.'
            };
            out.push(ch);
        }
        out.push('\n');
    }
    out.trim_end().to_owned()
}

fn parse_container(bytes: &[u8]) -> (Vec<String>, Vec<String>, usize) {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        parse_png_chunks(bytes)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        parse_jpeg_segments(bytes)
    } else if bytes.starts_with(b"GIF8") {
        let trailing = bytes
            .iter()
            .rposition(|&b| b == 0x3B)
            .map_or(0, |pos| bytes.len().saturating_sub(pos + 1));
        (vec!["GIF logical stream".to_owned()], Vec::new(), trailing)
    } else {
        (Vec::new(), Vec::new(), 0)
    }
}

fn parse_png_chunks(bytes: &[u8]) -> (Vec<String>, Vec<String>, usize) {
    let mut chunks = Vec::new();
    let mut texts = Vec::new();
    let mut pos = 8_usize;
    let mut trailing = 0_usize;

    while pos + 12 <= bytes.len() && chunks.len() < 48 {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let ctype = String::from_utf8_lossy(&bytes[pos + 4..pos + 8]).into_owned();
        let data_start = pos + 8;
        let Some(data_end) = data_start.checked_add(len) else {
            chunks.push(format!("@{pos:#08X} {ctype} (length overflow)"));
            break;
        };
        let Some(chunk_end) = data_end.checked_add(4) else {
            chunks.push(format!("@{pos:#08X} {ctype} (truncated, len={len})"));
            break;
        };
        if chunk_end > bytes.len() {
            chunks.push(format!("@{pos:#08X} {ctype} (truncated, len={len})"));
            break;
        }
        chunks.push(format!("@{pos:#08X}  {ctype}  ({len} B)"));

        if matches!(ctype.as_str(), "tEXt" | "iTXt") && texts.len() < 20 {
            let snippet =
                String::from_utf8_lossy(&bytes[data_start..data_end.min(data_start + 200)])
                    .replace('\0', " = ");
            texts.push(format!("PNG {ctype}: {snippet}"));
        }

        pos = chunk_end;
        if ctype == "IEND" {
            trailing = bytes.len().saturating_sub(pos);
            break;
        }
    }
    (chunks, texts, trailing)
}

fn parse_jpeg_segments(bytes: &[u8]) -> (Vec<String>, Vec<String>, usize) {
    let mut segs = Vec::new();
    let mut texts = Vec::new();
    let mut pos = 2_usize;
    segs.push("@0x000000  SOI".to_owned());

    while pos + 2 <= bytes.len() && segs.len() < 48 {
        if bytes[pos] != 0xFF {
            break;
        }
        // Skip JPEG fill bytes (consecutive 0xFF).
        while pos + 1 < bytes.len() && bytes[pos + 1] == 0xFF {
            pos += 1;
        }
        if pos + 2 > bytes.len() {
            break;
        }
        let marker = bytes[pos + 1];
        if marker == 0xD9 {
            segs.push(format!("@{pos:#08X}  EOI"));
            return (segs, texts, bytes.len().saturating_sub(pos + 2));
        }
        // Standalone markers carry no 2-byte length field.
        if matches!(marker, 0x00 | 0x01 | 0xD0..=0xD8) {
            pos += 2;
            continue;
        }
        if pos + 4 > bytes.len() {
            break;
        }
        if marker == 0xDA {
            segs.push(format!("@{pos:#08X}  SOS (image scan stream)"));
            let trailing = bytes[pos..]
                .windows(2)
                .rposition(|w| w[0] == 0xFF && w[1] == 0xD9)
                .map_or(0, |rel| bytes.len().saturating_sub(pos + rel + 2));
            return (segs, texts, trailing);
        }
        let len = u16::from_be_bytes([bytes[pos + 2], bytes[pos + 3]]) as usize;
        let label = match marker {
            0xE0 => "APP0 (JFIF)",
            0xE1 => "APP1 (EXIF/XMP)",
            0xE2 => "APP2 (ICC)",
            0xED => "APP13 (IPTC/PS)",
            0xE3..=0xEF => "APPn",
            0xFE => "COM (Comment)",
            0xDB => "DQT",
            0xC4 => "DHT",
            0xC0 => "SOF0 (Baseline)",
            0xC2 => "SOF2 (Progressive)",
            0xDD => "DRI",
            _ => "SEG",
        };
        segs.push(format!("@{pos:#08X}  0xFF{marker:02X} {label} ({len} B)"));

        if marker == 0xFE && len >= 2 && pos + 2 + len <= bytes.len() && texts.len() < 20 {
            let txt = String::from_utf8_lossy(&bytes[pos + 4..pos + 2 + len]).into_owned();
            texts.push(format!("JPEG COM: {txt}"));
        }

        pos = pos.saturating_add(2 + len.max(2));
    }

    let trailing = bytes
        .windows(2)
        .rposition(|w| w[0] == 0xFF && w[1] == 0xD9)
        .map_or(0, |p| bytes.len().saturating_sub(p + 2));
    (segs, texts, trailing)
}

fn detect_markers(bytes: &[u8]) -> Vec<String> {
    let checks: &[(&[u8], &str)] = &[
        (b"Exif\0\0", "EXIF"),
        (b"http://ns.adobe.com/xap", "XMP"),
        (b"c2pa", "C2PA/ContentCredentials"),
        (b"ICC_PROFILE", "ICC Profile"),
        (b"Photoshop 3.0", "IPTC/Photoshop"),
        (b"JFIF\0", "JFIF"),
        (b"GIMP", "GIMP"),
        (b"Google", "Google/Motion"),
        (b"pk\x03\x04", "ZIP Signature!"),
        (b"PK\x03\x04", "ZIP Signature!"),
    ];
    let mut found = Vec::new();
    for &(needle, label) in checks {
        if bytes.windows(needle.len()).any(|w| w == needle) {
            found.push(label.to_owned());
        }
    }
    found
}

fn dump_all_exif(bytes: &[u8]) -> (Vec<(String, String, String)>, Option<String>) {
    let mut cursor = Cursor::new(bytes);
    let Ok(exif) = Reader::new().read_from_container(&mut cursor) else {
        return (Vec::new(), None);
    };

    let mut rows = Vec::new();
    for field in exif.fields() {
        let ifd = format!("{}", field.ifd_num);
        let tag = format!("{}", field.tag);
        let val = field.display_value().with_unit(&exif).to_string();
        rows.push((ifd, tag, val));
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let gps_lat = exif
        .get_field(Tag::GPSLatitude, In::PRIMARY)
        .map(|f| f.display_value().to_string());
    let gps_lon = exif
        .get_field(Tag::GPSLongitude, In::PRIMARY)
        .map(|f| f.display_value().to_string());
    let gps_summary = match (gps_lat, gps_lon) {
        (Some(lat), Some(lon)) => Some(format!("{lat}, {lon}")),
        _ => None,
    };

    (rows, gps_summary)
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_png_chunks_trailing_data_and_mismatch() {
        let mut fake = b"\x89PNG\r\n\x1a\n".to_vec();
        // Empty IEND chunk (len=0, type="IEND", crc=0)
        fake.extend_from_slice(&0_u32.to_be_bytes());
        fake.extend_from_slice(b"IEND");
        fake.extend_from_slice(&0_u32.to_be_bytes());
        // Appended CTF payload
        fake.extend_from_slice(b"SECRET_FLAG");

        let report = analyze_bytes(Path::new("disguised.jpg"), &fake);
        assert_eq!(report.detected_magic, "PNG");
        assert!(report.signature_warning.is_some());
        assert_eq!(report.trailing_bytes, 11);
        assert!(!report.container_map.is_empty());
        assert!(report.hex_header.contains("89 50 4E 47"));
        assert!(report.shannon_entropy > 0.0);
    }

    #[test]
    fn sidecar_path_never_overwrites_original() {
        let p = Path::new("vacation.jpg");
        let sc = SidecarMeta::sidecar_path(p);
        assert_ne!(sc, p);
        assert!(sc.to_string_lossy().ends_with(".rphoto.json"));
    }
}

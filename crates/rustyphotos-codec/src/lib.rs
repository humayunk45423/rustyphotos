//! Safe image probing, fast decoding, EXIF orientation, editing, histogram, and forensic analysis.
//!
//! Enforces `AGENTS.md` and `codec-integration` invariants:
//! - Probe dimensions before allocating pixel buffers.
//! - Reject decompression bombs exceeding [`DEFAULT_MAX_DECODE_PIXELS`].
//! - Apply EXIF orientation on display copy; never mutate original files.
//! - Fast-path JPEG decoding via `zune-jpeg` + embedded EXIF thumbnail preview.

pub mod editor;
pub mod error;
pub mod forensic;
pub mod forensic_ext;
pub mod layers;
pub mod meta;
pub mod text_engine;

use std::fs;
use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageReader};
use rustyphotos_contracts::{
    DEFAULT_MAX_DECODE_PIXELS, Dimensions, ImageFormat, MetadataSnapshot, Orientation,
};
use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace as ZColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

pub use editor::{
    CropPreset, EditParams, FilterPreset, apply_edits, decode_thumbnail, fast_downscale_rgba,
    make_preview, render_histogram_rgba, save_rgba_copy,
};
pub use error::{CodecError, Result};
pub use forensic::{ForensicReport, SidecarMeta, analyze_bytes, extract_exif_thumbnail_jpeg};
pub use forensic_ext::{
    CaseLogEntry, append_case_log, clean_metadata_to_copy, compute_clone_heatmap_rgba,
    compute_diff_rgba, compute_ela_rgba, compute_noise_map_rgba, extract_appended_bytes,
    extract_channel_bitplane, inspect_c2pa_offline, parse_iptc_iim, parse_jpeg_dqt,
    verify_case_log,
};
pub use layers::{
    BLEND_MODE_NAMES, CanvasOverlay, Layer, LayerStack, PathfinderOp, PsdInspection,
    SelectionClipboard, ShapeKind, blend_mode_from_index, blend_mode_to_index, export_image_pdf,
    export_text_report_pdf, inspect_psd_bytes,
};
pub use meta::{ExifDetails, parse_exif_best_effort, parse_exif_full};
pub use text_engine::{
    TextAlign, TextAntiAliasMode, TextLayerData, TextWarpStyle, caret_next, caret_prev,
    caret_segment, hit_test_caret, list_font_styles, list_system_font_families, measure_text_bbox,
    point_in_text_box, render_text_layer_rgba, rotate_pt, rotated_box_corners,
};

/// Decoded RGBA8 image ready for GPU upload or preview display.
#[derive(Debug, Clone)]
pub struct DecodedImage {
    /// Detected format.
    pub format: ImageFormat,
    /// Post-orientation width in pixels.
    pub width: u32,
    /// Post-orientation height in pixels.
    pub height: u32,
    /// Tightly packed RGBA8 pixels (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
    /// File size on disk in bytes.
    pub file_size_bytes: u64,
    /// Best-effort extracted metadata snapshot.
    pub metadata: MetadataSnapshot,
    /// Extended EXIF camera exposure details.
    pub exif_details: ExifDetails,
}

/// Detects [`ImageFormat`] from file extension (fast filter for folder listing).
pub fn format_from_path(path: &Path) -> ImageFormat {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("jpg" | "jpeg" | "jpe" | "jfif") => ImageFormat::Jpeg,
        Some("png" | "apng") => ImageFormat::Png,
        Some("gif") => ImageFormat::Gif,
        Some("bmp" | "dib") => ImageFormat::Bmp,
        Some("tif" | "tiff") => ImageFormat::Tiff,
        Some("webp") => ImageFormat::WebP,
        Some("avif") => ImageFormat::Avif,
        Some("heic" | "heif") => ImageFormat::Heic,
        Some("jxl") => ImageFormat::Jxl,
        Some("svg" | "svgz") => ImageFormat::Svg,
        Some("ico") => ImageFormat::Ico,
        Some("dds") => ImageFormat::Dds,
        Some("psd") => ImageFormat::PsdPreview,
        Some("dng" | "cr2" | "cr3" | "nef" | "nrw" | "arw" | "raf" | "orf" | "rw2") => {
            ImageFormat::Raw
        }
        _ => ImageFormat::Unknown,
    }
}

/// Returns `true` if the path extension belongs to a viewable image format.
pub fn is_supported_extension(path: &Path) -> bool {
    !matches!(format_from_path(path), ImageFormat::Unknown)
}

/// Returns `true` if the file format is decoded in `v1.x` today.
pub fn is_decodable_now(path: &Path) -> bool {
    matches!(
        format_from_path(path),
        ImageFormat::Jpeg
            | ImageFormat::Png
            | ImageFormat::Gif
            | ImageFormat::Bmp
            | ImageFormat::Tiff
            | ImageFormat::WebP
            | ImageFormat::Ico
            | ImageFormat::Dds
    )
}

/// Human-readable label for an [`ImageFormat`].
pub fn format_label(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::Png => "PNG",
        ImageFormat::Gif => "GIF",
        ImageFormat::Bmp => "BMP",
        ImageFormat::Tiff => "TIFF",
        ImageFormat::WebP => "WebP",
        ImageFormat::Avif => "AVIF",
        ImageFormat::Heic => "HEIC",
        ImageFormat::Jxl => "JPEG XL",
        ImageFormat::Svg => "SVG",
        ImageFormat::Ico => "ICO",
        ImageFormat::Dds => "DDS",
        ImageFormat::PsdPreview => "PSD",
        ImageFormat::Raw => "RAW",
        ImageFormat::Unknown => "Unknown",
    }
}

/// Computes a deep [`ForensicReport`] lazily from disk when the user opens Details / Advanced.
///
/// # Errors
/// Returns [`CodecError::Io`] if the file cannot be read.
pub fn analyze_file(path: &Path) -> Result<ForensicReport> {
    let bytes = fs::read(path).map_err(|source| CodecError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(analyze_bytes(path, &bytes))
}

/// Fast JPEG embedded-EXIF thumbnail decode for instant first-frame presentation.
/// Returns `None` if absent or non-JPEG.
pub fn decode_fast_preview_from_bytes(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let thumb_jpg = extract_exif_thumbnail_jpeg(bytes)?;
    let (w, h, rgba) = decode_jpeg_fast(&thumb_jpg).ok()?;
    Some((w, h, rgba))
}

fn decode_jpeg_fast(bytes: &[u8]) -> core::result::Result<(u32, u32, Vec<u8>), String> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ZColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder
        .decode_headers()
        .map_err(|e| format!("header error: {e:?}"))?;
    let (w, h) = decoder
        .dimensions()
        .ok_or_else(|| "missing JPEG dimensions".to_owned())?;
    let dims = Dimensions::try_new(
        u32::try_from(w).unwrap_or(0),
        u32::try_from(h).unwrap_or(0),
        DEFAULT_MAX_DECODE_PIXELS,
    )
    .map_err(|e| e.to_string())?;
    let expected = dims.checked_byte_len(4).map_err(|e| e.to_string())?;
    let pixels = decoder
        .decode()
        .map_err(|e| format!("decode error: {e:?}"))?;
    if pixels.len() != expected {
        return Err(format!(
            "decoded JPEG byte count mismatch (expected {expected}, got {})",
            pixels.len()
        ));
    }
    Ok((dims.width(), dims.height(), pixels))
}

/// Decodes an image file from disk with dimension safety caps and EXIF orientation.
///
/// # Errors
/// Returns [`CodecError`] for IO failures, unsupported formats, corrupt files,
/// or dimensions exceeding `DEFAULT_MAX_DECODE_PIXELS`.
pub fn decode_file(path: &Path) -> Result<DecodedImage> {
    let format = format_from_path(path);
    match format {
        ImageFormat::Heic => {
            return Err(CodecError::UnsupportedDecoder {
                format: "HEIC/HEIF",
                requirement: "Windows Imaging Component (WIC) HEIF extension (MSVC build)",
            });
        }
        ImageFormat::Avif => {
            return Err(CodecError::UnsupportedDecoder {
                format: "AVIF",
                requirement: "AVIF decoder integration (planned)",
            });
        }
        ImageFormat::Jxl => {
            return Err(CodecError::UnsupportedDecoder {
                format: "JPEG XL",
                requirement: "jxl-oxide integration (planned)",
            });
        }
        ImageFormat::Svg => {
            return Err(CodecError::UnsupportedDecoder {
                format: "SVG",
                requirement: "resvg integration (planned)",
            });
        }
        ImageFormat::Raw => {
            return Err(CodecError::UnsupportedDecoder {
                format: "RAW",
                requirement: "rawler license verification & integration (planned)",
            });
        }
        ImageFormat::PsdPreview => {
            return Err(CodecError::UnsupportedDecoder {
                format: "PSD",
                requirement: "PSD preview extractor (planned)",
            });
        }
        _ => {}
    }

    let bytes = fs::read(path).map_err(|source| CodecError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let file_size_bytes = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    decode_bytes(path, format, &bytes, file_size_bytes)
}

/// Decodes raw image bytes with fast JPEG SIMD path, dimension caps, and EXIF orientation.
///
/// # Errors
/// Returns [`CodecError`] if the image is corrupt or exceeds [`DEFAULT_MAX_DECODE_PIXELS`].
pub fn decode_bytes(
    path: &Path,
    hint: ImageFormat,
    bytes: &[u8],
    file_size_bytes: u64,
) -> Result<DecodedImage> {
    let (metadata, exif_details) = parse_exif_full(bytes);

    // Fast pure-Rust SIMD path for JPEGs.
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        && let Ok((w, h, rgba)) = decode_jpeg_fast(bytes)
    {
        if metadata.orientation == Orientation::Normal {
            return Ok(DecodedImage {
                format: ImageFormat::Jpeg,
                width: w,
                height: h,
                rgba,
                file_size_bytes,
                metadata,
                exif_details,
            });
        }
        if let Some(buf) = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(w, h, rgba) {
            let oriented = apply_orientation(DynamicImage::ImageRgba8(buf), metadata.orientation);
            let out = oriented.to_rgba8();
            let (ow, oh) = out.dimensions();
            return Ok(DecodedImage {
                format: ImageFormat::Jpeg,
                width: ow,
                height: oh,
                rgba: out.into_raw(),
                file_size_bytes,
                metadata,
                exif_details,
            });
        }
    }

    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| CodecError::Decode {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;

    let detected = reader.format().map_or(hint, map_image_format);
    let (w, h) = reader.into_dimensions().map_err(|e| CodecError::Decode {
        path: path.to_path_buf(),
        message: e.to_string(),
    })?;
    let dims = Dimensions::try_new(w, h, DEFAULT_MAX_DECODE_PIXELS)?;
    let _expected_bytes = dims.checked_byte_len(4)?;

    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| CodecError::Decode {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;

    let decoded = reader.decode().map_err(|e| CodecError::Decode {
        path: path.to_path_buf(),
        message: e.to_string(),
    })?;
    let oriented = apply_orientation(decoded, metadata.orientation);
    let rgba_img = oriented.to_rgba8();
    let (width, height) = rgba_img.dimensions();

    Ok(DecodedImage {
        format: detected,
        width,
        height,
        rgba: rgba_img.into_raw(),
        file_size_bytes,
        metadata,
        exif_details,
    })
}

fn apply_orientation(img: DynamicImage, orientation: Orientation) -> DynamicImage {
    match orientation {
        Orientation::Normal => img,
        Orientation::FlipHorizontal => img.fliph(),
        Orientation::Rotate180 => img.rotate180(),
        Orientation::FlipVertical => img.flipv(),
        Orientation::Transpose => img.rotate90().fliph(),
        Orientation::Rotate90Cw => img.rotate90(),
        Orientation::Transverse => img.rotate270().fliph(),
        Orientation::Rotate270Cw => img.rotate270(),
    }
}

fn map_image_format(fmt: image::ImageFormat) -> ImageFormat {
    match fmt {
        image::ImageFormat::Png => ImageFormat::Png,
        image::ImageFormat::Jpeg => ImageFormat::Jpeg,
        image::ImageFormat::Gif => ImageFormat::Gif,
        image::ImageFormat::WebP => ImageFormat::WebP,
        image::ImageFormat::Tiff => ImageFormat::Tiff,
        image::ImageFormat::Bmp => ImageFormat::Bmp,
        image::ImageFormat::Ico => ImageFormat::Ico,
        image::ImageFormat::Dds => ImageFormat::Dds,
        image::ImageFormat::Avif => ImageFormat::Avif,
        _ => ImageFormat::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    #[test]
    fn round_trip_generated_png() -> Result<()> {
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(32, 16, |x, y| {
            Rgba([
                u8::try_from(x * 8).unwrap_or(0),
                u8::try_from(y * 16).unwrap_or(0),
                128,
                255,
            ])
        });
        let mut encoded = Vec::new();
        let write_ok = img.write_to(&mut Cursor::new(&mut encoded), image::ImageFormat::Png);
        assert!(write_ok.is_ok());

        let decoded = decode_bytes(
            Path::new("generated.png"),
            ImageFormat::Png,
            &encoded,
            u64::try_from(encoded.len()).unwrap_or(0),
        )?;
        assert_eq!(decoded.format, ImageFormat::Png);
        assert_eq!(decoded.width, 32);
        assert_eq!(decoded.height, 16);
        assert_eq!(decoded.rgba.len(), 32 * 16 * 4);
        Ok(())
    }

    #[test]
    fn corrupt_bytes_fail_cleanly_without_panic() {
        let garbage = b"not a valid image payload at all";
        let res = decode_bytes(Path::new("corrupt.jpg"), ImageFormat::Jpeg, garbage, 32);
        assert!(res.is_err());
    }
}

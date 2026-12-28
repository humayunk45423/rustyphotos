//! Media identity, format, dimension safety, color space, and metadata types.

use serde::{Deserialize, Serialize};

use crate::error::{ContractsError, Result};

/// Default hard cap on decoded pixels (250 MP) to guard against decompression bombs.
pub const DEFAULT_MAX_DECODE_PIXELS: u64 = 250_000_000;

/// Stable identifier for a media item inside the local catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MediaId(pub u64);

/// High-level media category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaKind {
    /// Still raster image.
    Image,
    /// Multi-frame animated raster image (GIF, WebP, APNG).
    AnimatedImage,
    /// Camera RAW image.
    Raw,
    /// Vector artwork (SVG, etc.).
    Vector,
    /// Video container.
    Video,
}

/// Supported image and preview formats from `docs/FEATURES.md` (`V01`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImageFormat {
    /// JPEG (`.jpg`, `.jpeg`).
    Jpeg,
    /// PNG / APNG.
    Png,
    /// GIF.
    Gif,
    /// Windows Bitmap (`.bmp`).
    Bmp,
    /// TIFF (`.tif`, `.tiff`).
    Tiff,
    /// WebP.
    WebP,
    /// AVIF.
    Avif,
    /// HEIC / HEIF (decoded via WIC on Windows).
    Heic,
    /// JPEG XL (`.jxl`).
    Jxl,
    /// Scalable Vector Graphics (`.svg`).
    Svg,
    /// Windows Icon (`.ico`).
    Ico,
    /// `DirectDraw` Surface (`.dds`).
    Dds,
    /// Photoshop Document embedded preview (`.psd`).
    PsdPreview,
    /// Camera RAW (DNG, CR2/CR3, NEF, ARW, etc.).
    Raw,
    /// Unrecognized format.
    Unknown,
}

/// Validated image dimensions with overflow-safe buffer sizing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Dimensions {
    width: u32,
    height: u32,
}

impl Dimensions {
    /// Creates dimensions after enforcing non-zero bounds and `max_pixels`.
    ///
    /// # Errors
    /// Returns [`ContractsError::InvalidDimensions`] when zero or exceeding `max_pixels`.
    pub fn try_new(width: u32, height: u32, max_pixels: u64) -> Result<Self> {
        let total = u64::from(width) * u64::from(height);
        if width == 0 || height == 0 || total > max_pixels {
            return Err(ContractsError::InvalidDimensions {
                width,
                height,
                max_pixels,
            });
        }
        Ok(Self { width, height })
    }

    /// Width in pixels.
    pub fn width(self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(self) -> u32 {
        self.height
    }

    /// Total pixel count.
    pub fn pixel_count(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// Computes exact byte size for a tightly packed buffer without overflowing `usize`.
    ///
    /// # Errors
    /// Returns [`ContractsError::BufferOverflow`] on arithmetic overflow.
    pub fn checked_byte_len(self, bytes_per_pixel: usize) -> Result<usize> {
        usize::try_from(self.width)
            .ok()
            .and_then(|w| w.checked_mul(usize::try_from(self.height).ok()?))
            .and_then(|px| px.checked_mul(bytes_per_pixel))
            .ok_or(ContractsError::BufferOverflow {
                width: self.width,
                height: self.height,
                bytes_per_pixel,
            })
    }
}

/// EXIF orientation tag values `1..=8`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Orientation {
    /// Tag 1: upright.
    #[default]
    Normal = 1,
    /// Tag 2: flipped horizontally.
    FlipHorizontal = 2,
    /// Tag 3: rotated 180 degrees.
    Rotate180 = 3,
    /// Tag 4: flipped vertically.
    FlipVertical = 4,
    /// Tag 5: transposed.
    Transpose = 5,
    /// Tag 6: rotated 90 degrees clockwise.
    Rotate90Cw = 6,
    /// Tag 7: transverse.
    Transverse = 7,
    /// Tag 8: rotated 270 degrees clockwise.
    Rotate270Cw = 8,
}

impl Orientation {
    /// Converts a raw EXIF orientation tag (`1..=8`), defaulting invalid values to [`Orientation::Normal`].
    pub fn from_exif(tag: u16) -> Self {
        match tag {
            2 => Self::FlipHorizontal,
            3 => Self::Rotate180,
            4 => Self::FlipVertical,
            5 => Self::Transpose,
            6 => Self::Rotate90Cw,
            7 => Self::Transverse,
            8 => Self::Rotate270Cw,
            _ => Self::Normal,
        }
    }

    /// Whether applying this orientation swaps image width and height.
    pub fn swaps_axes(self) -> bool {
        matches!(
            self,
            Self::Transpose | Self::Rotate90Cw | Self::Transverse | Self::Rotate270Cw
        )
    }
}

/// Color space description for color-managed decoding and rendering.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ColorSpace {
    /// Standard sRGB.
    #[default]
    Srgb,
    /// Linear sRGB working space (used internally by the renderer).
    LinearSrgb,
    /// Display P3 wide gamut.
    DisplayP3,
    /// Adobe RGB (1998).
    AdobeRgb,
    /// ITU-R BT.2020 (HDR / wide gamut).
    Rec2020,
    /// Embedded ICC profile identified by content hash.
    IccProfileHash(String),
}

/// Editable metadata snapshot attached to a media item.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MetadataSnapshot {
    /// Capture timestamp in Unix epoch seconds (UTC), if known.
    pub captured_unix_secs: Option<i64>,
    /// Camera manufacturer.
    pub camera_make: Option<String>,
    /// Camera model.
    pub camera_model: Option<String>,
    /// Lens description.
    pub lens_model: Option<String>,
    /// Optional GPS latitude in decimal degrees (kept local & DPAPI-protected).
    pub latitude_deg: Option<f64>,
    /// Optional GPS longitude in decimal degrees (kept local & DPAPI-protected).
    pub longitude_deg: Option<f64>,
    /// Star rating in `0..=5`.
    rating: u8,
    /// Favorite flag.
    pub favorite: bool,
    /// User caption / alt text.
    pub caption: Option<String>,
    /// User tags.
    pub tags: Vec<String>,
    /// EXIF orientation.
    pub orientation: Orientation,
    /// True if pixels were generated or substantially altered by AI.
    pub ai_generated: bool,
}

impl MetadataSnapshot {
    /// Sets the star rating after validating `0..=5`.
    ///
    /// # Errors
    /// Returns [`ContractsError::InvalidRating`] when `rating > 5`.
    pub fn set_rating(&mut self, rating: u8) -> Result<()> {
        if rating > 5 {
            return Err(ContractsError::InvalidRating(rating));
        }
        self.rating = rating;
        Ok(())
    }

    /// Returns the validated star rating (`0..=5`).
    pub fn rating(&self) -> u8 {
        self.rating
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimensions_reject_zero_and_bombs() {
        assert!(Dimensions::try_new(0, 100, DEFAULT_MAX_DECODE_PIXELS).is_err());
        assert!(Dimensions::try_new(50_000, 50_000, DEFAULT_MAX_DECODE_PIXELS).is_err());
        let ok = Dimensions::try_new(6000, 4000, DEFAULT_MAX_DECODE_PIXELS);
        assert!(ok.is_ok());
        if let Ok(d) = ok {
            assert_eq!(d.pixel_count(), 24_000_000);
            assert_eq!(d.checked_byte_len(4).ok(), Some(96_000_000));
        }
    }

    #[test]
    fn rating_validation() {
        let mut meta = MetadataSnapshot::default();
        assert!(meta.set_rating(5).is_ok());
        assert_eq!(meta.rating(), 5);
        assert!(meta.set_rating(6).is_err());
    }
}

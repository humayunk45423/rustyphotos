//! Lightweight EXIF metadata extraction without mutating originals.

use std::io::Cursor;

use exif::{In, Reader, Tag};
use rustyphotos_contracts::{MetadataSnapshot, Orientation};

/// Extended display-ready EXIF details shown in the viewer Info pane.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExifDetails {
    /// Capture date/time string from EXIF (`DateTimeOriginal`).
    pub date_taken: Option<String>,
    /// ISO sensitivity (e.g., `"ISO 400"`).
    pub iso: Option<String>,
    /// Aperture string (e.g., `"f/1.8"`).
    pub aperture: Option<String>,
    /// Exposure time string (e.g., `"1/250 s"`).
    pub shutter_speed: Option<String>,
    /// Focal length string (e.g., `"26 mm"`).
    pub focal_length: Option<String>,
}

/// Parses EXIF orientation, camera info, and capture details from raw image bytes.
///
/// Always returns best-effort metadata when EXIF is absent or malformed.
pub fn parse_exif_full(bytes: &[u8]) -> (MetadataSnapshot, ExifDetails) {
    let mut snapshot = MetadataSnapshot::default();
    let mut details = ExifDetails::default();
    let mut cursor = Cursor::new(bytes);
    let Ok(exif) = Reader::new().read_from_container(&mut cursor) else {
        return (snapshot, details);
    };

    if let Some(field) = exif.get_field(Tag::Orientation, In::PRIMARY)
        && let Some(val) = field.value.get_uint(0)
        && let Ok(tag) = u16::try_from(val)
    {
        snapshot.orientation = Orientation::from_exif(tag);
    }

    let clean = |tag: Tag| -> Option<String> {
        exif.get_field(tag, In::PRIMARY)
            .map(|f| {
                f.display_value()
                    .to_string()
                    .trim_matches('"')
                    .trim()
                    .to_owned()
            })
            .filter(|s| !s.is_empty())
    };

    snapshot.camera_make = clean(Tag::Make);
    snapshot.camera_model = clean(Tag::Model);
    snapshot.lens_model = clean(Tag::LensModel);

    details.date_taken = clean(Tag::DateTimeOriginal).or_else(|| clean(Tag::DateTime));
    details.iso = clean(Tag::PhotographicSensitivity).map(|v| format!("ISO {v}"));
    details.aperture = clean(Tag::FNumber);
    details.shutter_speed = clean(Tag::ExposureTime);
    details.focal_length = clean(Tag::FocalLength);

    (snapshot, details)
}

/// Parses EXIF orientation, camera info, and lens model from raw image bytes.
pub fn parse_exif_best_effort(bytes: &[u8]) -> MetadataSnapshot {
    parse_exif_full(bytes).0
}

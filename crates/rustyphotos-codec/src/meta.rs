//! Lightweight EXIF metadata extraction without mutating originals.

use std::io::Cursor;

use exif::{In, Reader, Tag};
use rustyphotos_contracts::{MetadataSnapshot, Orientation};

/// Parses EXIF orientation, camera info, and capture date from raw image bytes.
///
/// Always returns a best-effort [`MetadataSnapshot`] when EXIF is absent or malformed.
pub fn parse_exif_best_effort(bytes: &[u8]) -> MetadataSnapshot {
    let mut snapshot = MetadataSnapshot::default();
    let mut cursor = Cursor::new(bytes);
    let Ok(exif) = Reader::new().read_from_container(&mut cursor) else {
        return snapshot;
    };

    if let Some(field) = exif.get_field(Tag::Orientation, In::PRIMARY)
        && let Some(val) = field.value.get_uint(0)
        && let Ok(tag) = u16::try_from(val)
    {
        snapshot.orientation = Orientation::from_exif(tag);
    }

    snapshot.camera_make = exif
        .get_field(Tag::Make, In::PRIMARY)
        .map(|f| {
            f.display_value()
                .to_string()
                .trim_matches('"')
                .trim()
                .to_owned()
        })
        .filter(|s| !s.is_empty());

    snapshot.camera_model = exif
        .get_field(Tag::Model, In::PRIMARY)
        .map(|f| {
            f.display_value()
                .to_string()
                .trim_matches('"')
                .trim()
                .to_owned()
        })
        .filter(|s| !s.is_empty());

    snapshot.lens_model = exif
        .get_field(Tag::LensModel, In::PRIMARY)
        .map(|f| {
            f.display_value()
                .to_string()
                .trim_matches('"')
                .trim()
                .to_owned()
        })
        .filter(|s| !s.is_empty());

    snapshot
}

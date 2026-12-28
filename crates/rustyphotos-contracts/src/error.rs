//! Error types shared across contract validation and schema migrations.

use thiserror::Error;

/// Result alias for contract operations.
pub type Result<T> = core::result::Result<T, ContractsError>;

/// Errors produced when validating or migrating cross-crate contract data.
#[derive(Debug, Error)]
pub enum ContractsError {
    /// Image dimensions exceed the safe allocation limit or are zero.
    #[error("invalid image dimensions {width}x{height} (max pixels: {max_pixels})")]
    InvalidDimensions {
        /// Requested image width in pixels.
        width: u32,
        /// Requested image height in pixels.
        height: u32,
        /// Configured pixel safety cap.
        max_pixels: u64,
    },

    /// Buffer byte size overflowed `usize`.
    #[error("pixel buffer size overflow for {width}x{height} at {bytes_per_pixel} B/px")]
    BufferOverflow {
        /// Image width in pixels.
        width: u32,
        /// Image height in pixels.
        height: u32,
        /// Bytes per pixel.
        bytes_per_pixel: usize,
    },

    /// Unsupported edit-graph schema version.
    #[error("unsupported edit-graph schema version {found} (supported up to {max_supported})")]
    UnsupportedSchemaVersion {
        /// Version stored in the serialized payload.
        found: u32,
        /// Highest schema version supported by this binary.
        max_supported: u32,
    },

    /// Opacity or normalized parameter fell outside `[0.0, 1.0]`.
    #[error("parameter `{name}` value {value} is outside [{min}, {max}]")]
    OutOfRange {
        /// Parameter identifier.
        name: &'static str,
        /// Supplied value.
        value: f32,
        /// Inclusive lower bound.
        min: f32,
        /// Inclusive upper bound.
        max: f32,
    },

    /// Rating fell outside `0..=5`.
    #[error("invalid rating {0}: expected 0..=5")]
    InvalidRating(u8),

    /// JSON serialization or deserialization failed.
    #[error("contract JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

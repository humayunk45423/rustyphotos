//! Error types for image probing, metadata parsing, and decoding.

use std::path::PathBuf;

use rustyphotos_contracts::ContractsError;
use thiserror::Error;

/// Result alias for codec operations.
pub type Result<T> = core::result::Result<T, CodecError>;

/// Errors returned by `rustyphotos-codec`.
#[derive(Debug, Error)]
pub enum CodecError {
    /// Underlying IO failure.
    #[error("failed to read `{path}`: {source}")]
    Io {
        /// File path being accessed.
        path: PathBuf,
        /// Underlying IO error.
        source: std::io::Error,
    },

    /// Contract validation error (dimension cap, overflow, etc.).
    #[error(transparent)]
    Contract(#[from] ContractsError),

    /// Format is recognized but requires an external/future decoder (e.g., HEIC via WIC, RAW).
    #[error("{format} requires {requirement}")]
    UnsupportedDecoder {
        /// Format display name.
        format: &'static str,
        /// Clear user-facing requirement message.
        requirement: &'static str,
    },

    /// Format is unrecognized or corrupt.
    #[error("failed to decode image `{path}`: {message}")]
    Decode {
        /// File path being decoded.
        path: PathBuf,
        /// Human-readable error message.
        message: String,
    },
}

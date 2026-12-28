//! Shared contracts between all `RustyPhotos` crates.
//!
//! Cross-crate interface changes MUST start here and be approved by the
//! architect (`docs/adr/`). This crate intentionally has minimal dependencies
//! and forbids `unsafe` code.

pub mod budget;
pub mod error;
pub mod graph;
pub mod job;
pub mod library;
pub mod media;

pub use budget::{BudgetMetric, PERFORMANCE_BUDGETS, PerformanceBudget};
pub use error::{ContractsError, Result};
pub use graph::{BlendMode, EditGraph, EditNode, MaskRef, NodeId, Recipe};
pub use job::{CancelToken, JobProgress};
pub use library::{FolderSource, LibraryItem, MediaSortKey, SortOrder};
pub use media::{
    ColorSpace, DEFAULT_MAX_DECODE_PIXELS, Dimensions, ImageFormat, MediaId, MediaKind,
    MetadataSnapshot, Orientation,
};

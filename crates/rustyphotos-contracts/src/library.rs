//! Library indexing, timeline, and sorting contracts.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::media::{MediaId, MediaKind};

/// User-configured library folder source (indexed in place, never copied).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderSource {
    /// Absolute directory path (may include `\\?\` or UNC paths).
    pub path: PathBuf,
    /// Include subdirectories recursively.
    pub recursive: bool,
    /// Exclude glob patterns.
    pub excludes: Vec<String>,
}

/// Lightweight row returned to the virtualized gallery grid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryItem {
    /// Catalog item identifier.
    pub id: MediaId,
    /// Original file path on disk.
    pub path: PathBuf,
    /// High-level media category.
    pub kind: MediaKind,
    /// Sort timestamp (capture date or file mtime in Unix seconds).
    pub sort_timestamp_secs: i64,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Cached aspect ratio width (`0` if not yet probed).
    pub width: u32,
    /// Cached aspect ratio height (`0` if not yet probed).
    pub height: u32,
    /// Favorite state.
    pub favorite: bool,
    /// Rating `0..=5`.
    pub rating: u8,
    /// True when item belongs to the encrypted Locked Folder (excluded from search/memories).
    pub locked: bool,
}

/// Sort key matching Explorer and gallery views (`V03`, `L02`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MediaSortKey {
    /// Capture date or fallback file modification time.
    #[default]
    DateTaken,
    /// Natural filename order.
    FileName,
    /// File size in bytes.
    FileSize,
    /// User star rating.
    Rating,
}

/// Sort direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SortOrder {
    /// Newest / largest / Z-A first.
    #[default]
    Descending,
    /// Oldest / smallest / A-Z first.
    Ascending,
}

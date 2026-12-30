//! Two-tier (RAM LRU + disk JPEG) thumbnail cache with embedded EXIF fast-path.
//!
//! Cold folders pull embedded EXIF thumbnails without decoding full 24 MP rasters.
//! Revisiting any folder serves thumbnails from `%LOCALAPPDATA%\RustyPhotos\thumbcache`
//! in under a millisecond.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

use rustyphotos_codec::{decode_fast_preview_from_bytes, decode_thumbnail};
use sha2::{Digest, Sha256};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::fmt::Write as _;

/// Cached thumbnail bitmap stored as raw RGBA8 bytes (thread-safe across workers).
#[derive(Clone)]
pub struct CachedThumb {
    /// Thumbnail width in pixels.
    pub width: u32,
    /// Thumbnail height in pixels.
    pub height: u32,
    /// Tightly packed RGBA8 pixel buffer.
    pub rgba: Vec<u8>,
}

impl CachedThumb {
    /// Converts this cached bitmap into a Slint [`Image`] on the UI thread.
    pub fn to_slint_image(&self) -> Image {
        let buf =
            SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&self.rgba, self.width, self.height);
        Image::from_rgba8(buf)
    }
}

fn disk_cache_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("RustyPhotos").join("thumbcache"))
}

fn thumb_cache_key(path: &Path) -> Option<PathBuf> {
    let dir = disk_cache_dir()?;
    let meta = fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let key_input = format!("{}|{}|{mtime}", path.to_string_lossy(), meta.len());
    let digest = Sha256::digest(key_input.as_bytes());
    let mut hex = String::with_capacity(24);
    for b in digest.iter().take(12) {
        let _ = write!(hex, "{b:02x}");
    }
    Some(dir.join(format!("{hex}.rawt2")))
}

fn read_disk_thumb_by_key(file: &Path) -> Option<CachedThumb> {
    let bytes = fs::read(file).ok()?;
    if bytes.len() < 8 {
        return None;
    }
    let w = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let h = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if bytes.len() != 8 + expected || w == 0 || h == 0 || w > 640 || h > 640 {
        return None;
    }
    Some(CachedThumb {
        width: w,
        height: h,
        rgba: bytes[8..].to_vec(),
    })
}

fn write_disk_thumb_by_key(file: &Path, thumb: &CachedThumb) {
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut out = Vec::with_capacity(8 + thumb.rgba.len());
    out.extend_from_slice(&thumb.width.to_le_bytes());
    out.extend_from_slice(&thumb.height.to_le_bytes());
    out.extend_from_slice(&thumb.rgba);
    let _ = fs::write(file, out);
}

/// Clears all cached thumbnails from disk and returns how many files were removed.
pub fn clear_disk_cache() -> usize {
    let Some(dir) = disk_cache_dir() else {
        return 0;
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return 0;
    };
    let mut count = 0_usize;
    for entry in entries.filter_map(core::result::Result::ok) {
        if fs::remove_file(entry.path()).is_ok() {
            count += 1;
        }
    }
    count
}

/// Bounded LRU cache tracking completed and in-flight thumbnail decodes.
pub struct ThumbCache {
    capacity: usize,
    entries: HashMap<PathBuf, CachedThumb>,
    order: VecDeque<PathBuf>,
    in_flight: HashSet<PathBuf>,
    generation: Arc<AtomicU64>,
}

impl ThumbCache {
    /// Creates a new cache capped at `capacity` thumbnails.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(64),
            entries: HashMap::new(),
            order: VecDeque::new(),
            in_flight: HashSet::new(),
            generation: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Cancels all older in-flight thumbnail batches so rapid cycling never stalls disk I/O.
    pub fn bump_generation(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.in_flight.clear();
    }

    /// Removes a specific path from RAM cache (used on rename/delete/overwrite).
    pub fn remove(&mut self, path: &PathBuf) {
        self.entries.remove(path);
        self.in_flight.remove(path);
        self.order.retain(|p| p != path);
    }

    /// Updates RAM LRU capacity dynamically from Settings.
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity.max(64);
        while self.entries.len() > self.capacity {
            if let Some(evicted) = self.order.pop_front() {
                self.entries.remove(&evicted);
            } else {
                break;
            }
        }
    }

    /// Clears the in-memory thumbnail cache.
    pub fn clear_ram(&mut self) {
        self.bump_generation();
        self.entries.clear();
        self.order.clear();
    }

    /// Returns a cached thumbnail if present.
    pub fn get(&self, path: &PathBuf) -> Option<&CachedThumb> {
        self.entries.get(path)
    }

    /// Inserts a decoded thumbnail if its batch generation is still current.
    pub fn insert_if_gen(&mut self, batch_gen: u64, path: PathBuf, thumb: CachedThumb) -> bool {
        if self.generation.load(Ordering::Relaxed) != batch_gen {
            return false;
        }
        self.in_flight.remove(&path);
        if let std::collections::hash_map::Entry::Occupied(mut e) = self.entries.entry(path.clone())
        {
            e.insert(thumb);
            self.order.retain(|p| p != &path);
            self.order.push_back(path);
            return true;
        }
        while self.entries.len() >= self.capacity {
            if let Some(evicted) = self.order.pop_front() {
                self.entries.remove(&evicted);
            } else {
                break;
            }
        }
        self.order.push_back(path.clone());
        self.entries.insert(path, thumb);
        true
    }

    /// Marks an in-flight decode failed if its batch generation is still current.
    pub fn mark_failed_if_gen(&mut self, batch_gen: u64, path: &PathBuf) {
        if self.generation.load(Ordering::Relaxed) == batch_gen {
            self.in_flight.remove(path);
        }
    }

    /// Spawns background thumbnail decodes (with optional initial delay so the active
    /// photo gets 100% of CPU & disk I/O first!).
    pub fn request_batch<F>(
        &mut self,
        paths: Vec<PathBuf>,
        max_jobs: usize,
        delay_ms: u64,
        on_ready: F,
    ) where
        F: Fn(u64, PathBuf, Option<CachedThumb>) + Send + Sync + 'static,
    {
        let mut to_fetch = Vec::new();
        for p in paths {
            if to_fetch.len() >= max_jobs {
                break;
            }
            if self.entries.contains_key(&p) || self.in_flight.contains(&p) {
                continue;
            }
            self.in_flight.insert(p.clone());
            to_fetch.push(p);
        }

        if to_fetch.is_empty() {
            return;
        }

        let gen_ref = Arc::clone(&self.generation);
        let my_gen = gen_ref.load(Ordering::Relaxed);
        let spawn_list = to_fetch.clone();
        let spawned = thread::Builder::new()
            .name("rustyphotos-thumbs".to_owned())
            .spawn(move || {
                if delay_ms > 0 {
                    thread::sleep(Duration::from_millis(delay_ms));
                }
                for path in spawn_list {
                    if gen_ref.load(Ordering::Relaxed) != my_gen {
                        break;
                    }
                    // Skip OneDrive online-only placeholders to preserve zero automatic network access.
                    if crate::privacy::is_cloud_placeholder(&path) {
                        on_ready(my_gen, path, None);
                        continue;
                    }
                    // Compute disk cache path ONCE (avoids double fs::metadata + SHA-256!).
                    let cache_file = thumb_cache_key(&path);
                    // 1. Check disk cache first (< 1 ms).
                    if let Some(ref cf) = cache_file
                        && let Some(hit) = read_disk_thumb_by_key(cf)
                    {
                        if gen_ref.load(Ordering::Relaxed) == my_gen {
                            on_ready(my_gen, path, Some(hit));
                        }
                        continue;
                    }
                    if gen_ref.load(Ordering::Relaxed) != my_gen {
                        break;
                    }
                    // 2. Accept embedded EXIF thumbnail ONLY when crisp (>=360px); never stretch 160x120 blur!
                    let fast = fs::read(&path)
                        .ok()
                        .and_then(|bytes| decode_fast_preview_from_bytes(&bytes))
                        .filter(|(w, h, _)| (*w).max(*h) >= 360);
                    let decoded = fast.or_else(|| decode_thumbnail(&path, 480).ok());
                    let result = decoded.map(|(w, h, rgba)| {
                        let t = CachedThumb {
                            width: w,
                            height: h,
                            rgba,
                        };
                        if let Some(ref cf) = cache_file {
                            write_disk_thumb_by_key(cf, &t);
                        }
                        t
                    });
                    if gen_ref.load(Ordering::Relaxed) == my_gen {
                        on_ready(my_gen, path, result);
                    }
                }
            });
        if spawned.is_err() {
            for p in to_fetch {
                self.in_flight.remove(&p);
            }
        }
    }
}

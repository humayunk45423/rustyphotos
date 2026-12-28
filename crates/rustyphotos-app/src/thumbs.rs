//! Bounded LRU thumbnail cache for smooth filmstrip and gallery scrolling (3,400+ files).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::thread;

use rustyphotos_codec::decode_thumbnail;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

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

/// Simple bounded cache tracking completed and in-flight thumbnail decodes.
pub struct ThumbCache {
    capacity: usize,
    entries: HashMap<PathBuf, CachedThumb>,
    order: VecDeque<PathBuf>,
    in_flight: HashSet<PathBuf>,
}

impl ThumbCache {
    /// Creates a new cache capped at `capacity` thumbnails.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: HashMap::new(),
            order: VecDeque::new(),
            in_flight: HashSet::new(),
        }
    }

    /// Returns a cached thumbnail if present.
    pub fn get(&self, path: &PathBuf) -> Option<&CachedThumb> {
        self.entries.get(path)
    }

    /// Inserts a decoded thumbnail, evicting oldest entries past `capacity`.
    pub fn insert(&mut self, path: PathBuf, thumb: CachedThumb) {
        self.in_flight.remove(&path);
        if let std::collections::hash_map::Entry::Occupied(mut e) = self.entries.entry(path.clone())
        {
            e.insert(thumb);
            return;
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
    }

    /// Marks an in-flight decode failed so it doesn't stall future requests.
    pub fn mark_failed(&mut self, path: &PathBuf) {
        self.in_flight.remove(path);
    }

    /// Spawns background thumbnail decodes for any missing paths (up to `max_jobs`).
    pub fn request_batch<F>(&mut self, paths: Vec<PathBuf>, max_jobs: usize, on_ready: F)
    where
        F: Fn(PathBuf, Option<CachedThumb>) + Send + Sync + 'static,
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

        let _ = thread::Builder::new()
            .name("rustyphotos-thumbs".to_owned())
            .spawn(move || {
                for path in to_fetch {
                    let result =
                        decode_thumbnail(&path, 160)
                            .ok()
                            .map(|(w, h, rgba)| CachedThumb {
                                width: w,
                                height: h,
                                rgba,
                            });
                    on_ready(path, result);
                }
            });
    }
}

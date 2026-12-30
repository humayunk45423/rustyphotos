//! Pure-Rust offline **Smart Memories** engine (Part A — 0 MB AI weights, blazingly fast).
//!
//! Strictly lazy and background-thread only: Viewer cold start (`~62–75 ms`) and Gallery
//! opening **never** invoke this module until the user opens Memories and builds stories.
//!
//! Pipeline (matches `memories-engine` skill):
//! 1. Read EXIF date (fast header peek) or fall back to filesystem modified time (flagged).
//! 2. Score each photo on a tiny 160 px thumbnail: sharpness (Laplacian variance), exposure
//!    balance, screenshot/document heuristic penalty, and favorite boost.
//! 3. Collapse near-duplicate bursts using 64-bit perceptual `dHash` (Hamming distance <= 6).
//! 4. Cluster into **On This Day**, **Recent / This Week**, **Trips & Events** (>8h gap),
//!    **Monthly Highlights**, and **Year in Review**.
//! 5. Diversify across distinct hours/days, order chronologically, and apply clean templates.
//! 6. Respect user-hidden photos/memories persisted strictly locally.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_lossless,
    clippy::many_single_char_names,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::doc_markdown,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::needless_range_loop,
    clippy::manual_midpoint,
    clippy::chunks_exact_to_as_chunks,
    clippy::manual_range_contains,
    clippy::index_refutable_slice,
    clippy::too_many_arguments,
    clippy::float_cmp,
    clippy::suboptimal_flops,
    clippy::uninlined_format_args,
    clippy::redundant_else,
    clippy::match_same_arms,
    clippy::items_after_statements,
    clippy::struct_excessive_bools,
    clippy::unused_self,
    clippy::trivially_copy_pass_by_ref,
    clippy::map_unwrap_or,
    clippy::manual_is_variant_and,
    clippy::manual_checked_ops,
    clippy::needless_pass_by_value,
    clippy::option_if_let_else,
    clippy::use_self,
    clippy::redundant_closure_for_method_calls
)]
#![cfg_attr(
    test,
    allow(clippy::expect_used, clippy::unwrap_used, clippy::useless_vec)
)]

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rustyphotos_codec::decode_thumbnail;
use rustyphotos_contracts::CancelToken;
use serde::{Deserialize, Serialize};

use crate::actions::FolderEntry;
use crate::state::app_data_dir;

/// Category badge for a generated memory story.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MemoryKind {
    /// Same calendar month & day from an earlier year.
    OnThisDay,
    /// Highlights from the last 7 days.
    ThisWeek,
    /// Multi-photo cluster separated by >8 h idle time.
    TripOrEvent,
    /// Monthly best-of rollup.
    Month,
    /// Full-year recap.
    Year,
}

impl MemoryKind {
    /// Short badge label shown on Memory cards.
    pub fn badge(self) -> &'static str {
        match self {
            Self::OnThisDay => "On This Day",
            Self::ThisWeek => "This Week",
            Self::TripOrEvent => "Event / Trip",
            Self::Month => "Month",
            Self::Year => "Year in Review",
        }
    }
}

/// Simple UTC calendar date/time derived from UNIX seconds (zero external crate deps).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SimpleDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub weekday: u8, // 0=Sun..6=Sat
    pub epoch_secs: i64,
}

impl SimpleDate {
    /// Converts UNIX timestamp seconds into civil UTC date (Howard Hinnant algorithm).
    pub fn from_epoch_secs(secs: i64) -> Self {
        let days = secs.div_euclid(86_400);
        let sod = secs.rem_euclid(86_400);
        let hour = u8::try_from(sod / 3600).unwrap_or(0);
        let weekday = u8::try_from((days + 4).rem_euclid(7)).unwrap_or(0);

        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = u64::try_from(z.rem_euclid(146_097)).unwrap_or(0);
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let y = i32::try_from(yoe).unwrap_or(0) + i32::try_from(era).unwrap_or(0) * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = if m <= 2 { y + 1 } else { y };
        Self {
            year,
            month: u8::try_from(m).unwrap_or(1),
            day: u8::try_from(d).unwrap_or(1),
            hour,
            weekday,
            epoch_secs: secs,
        }
    }

    pub fn month_name(self) -> &'static str {
        match self.month {
            1 => "Jan",
            2 => "Feb",
            3 => "Mar",
            4 => "Apr",
            5 => "May",
            6 => "Jun",
            7 => "Jul",
            8 => "Aug",
            9 => "Sep",
            10 => "Oct",
            11 => "Nov",
            _ => "Dec",
        }
    }

    pub fn weekday_name(self) -> &'static str {
        match self.weekday {
            0 => "Sunday",
            1 => "Monday",
            2 => "Tuesday",
            3 => "Wednesday",
            4 => "Thursday",
            5 => "Friday",
            _ => "Saturday",
        }
    }

    pub fn daypart(self) -> &'static str {
        match self.hour {
            5..=11 => "Morning",
            12..=16 => "Afternoon",
            17..=20 => "Evening",
            _ => "Night",
        }
    }
}

/// Scored photo candidate prepared for memory curation.
#[derive(Debug, Clone)]
pub struct ScoredPhoto {
    pub path: PathBuf,
    pub date: SimpleDate,
    pub has_exif_date: bool,
    #[allow(dead_code)]
    pub sharpness: f32,
    #[allow(dead_code)]
    pub exposure: f32,
    pub screenshot_like: bool,
    pub favorite: bool,
    pub dhash: u64,
    pub total_score: f32,
}

/// A curated offline memory story ready for display and Recap playback.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryCard {
    /// Stable deterministic identifier (used for permanent hide).
    pub id: String,
    /// Story kind badge.
    pub kind: MemoryKind,
    /// Template-generated display title.
    pub title: String,
    /// Subtitle (date range, count, fallback note).
    pub subtitle: String,
    /// Best-scoring cover photo path.
    pub cover_path: PathBuf,
    /// Selected diverse photo paths in chronological order.
    pub photo_paths: Vec<PathBuf>,
    /// True if any photo fell back to filesystem mtime instead of EXIF date.
    pub used_mtime_fallback: bool,
}

/// Local-only hidden memories/photos list (`%LOCALAPPDATA%\RustyPhotos\memories_hidden.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoriesHiddenStore {
    pub hidden_memory_ids: HashSet<String>,
    pub hidden_photo_paths: HashSet<String>,
}

fn hidden_store_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("memories_hidden.json"))
}

impl MemoriesHiddenStore {
    pub fn load() -> Self {
        let Some(p) = hidden_store_path() else {
            return Self::default();
        };
        fs::read_to_string(p)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(p) = hidden_store_path() else {
            return;
        };
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let tmp = p.with_extension("json.tmp");
            if fs::write(&tmp, &json).is_ok() && fs::rename(&tmp, &p).is_err() {
                let _ = fs::remove_file(&p);
                if fs::rename(&tmp, &p).is_err() {
                    let _ = fs::write(&p, json);
                    let _ = fs::remove_file(&tmp);
                }
            }
        }
    }

    pub fn reset_all(&mut self) {
        self.hidden_memory_ids.clear();
        self.hidden_photo_paths.clear();
        self.save();
    }
}

/// Computes a fast 64-bit perceptual difference hash (`dHash`) from RGBA8 pixels.
pub fn compute_dhash(w: u32, h: u32, rgba: &[u8]) -> u64 {
    if w < 2 || h < 1 || rgba.len() < (w as usize) * (h as usize) * 4 {
        return 0;
    }
    let mut grid = [0_f32; 9 * 8];
    for gy in 0..8_u32 {
        let sy = ((gy * h) / 8).min(h - 1);
        for gx in 0..9_u32 {
            let sx = ((gx * w) / 9).min(w - 1);
            let o = ((sy as usize) * (w as usize) + (sx as usize)) * 4;
            let lum = 0.299 * f32::from(rgba[o])
                + 0.587 * f32::from(rgba[o + 1])
                + 0.114 * f32::from(rgba[o + 2]);
            grid[(gy * 9 + gx) as usize] = lum;
        }
    }
    let mut hash = 0_u64;
    let mut bit = 0_u32;
    for gy in 0..8_usize {
        for gx in 0..8_usize {
            if grid[gy * 9 + gx] > grid[gy * 9 + gx + 1] {
                hash |= 1_u64 << bit;
            }
            bit += 1;
        }
    }
    hash
}

/// Hamming distance between two 64-bit perceptual hashes.
pub fn hamming_distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// Scores sharpness (normalized Laplacian variance) and exposure balance (`0.0..=1.0`).
pub fn score_image_quality(w: u32, h: u32, rgba: &[u8]) -> (f32, f32, bool) {
    let wu = w as usize;
    let hu = h as usize;
    if wu < 4 || hu < 4 || rgba.len() < wu * hu * 4 {
        return (0.3, 0.5, false);
    }
    let mut sum_lum = 0_f64;
    let mut clipped = 0_usize;
    let mut white_px = 0_usize;
    let mut sat_sum = 0_f64;
    let npx = wu * hu;

    let mut lums = vec![0_f32; npx];
    for i in 0..npx {
        let o = i * 4;
        let r = f32::from(rgba[o]);
        let g = f32::from(rgba[o + 1]);
        let b = f32::from(rgba[o + 2]);
        let l = 0.299 * r + 0.587 * g + 0.114 * b;
        lums[i] = l;
        sum_lum += f64::from(l);
        if l < 8.0 || l > 247.0 {
            clipped += 1;
        }
        if l > 238.0 {
            white_px += 1;
        }
        let max_c = r.max(g.max(b));
        let min_c = r.min(g.min(b));
        let sat = if max_c > 1.0 {
            (max_c - min_c) / max_c
        } else {
            0.0
        };
        sat_sum += f64::from(sat);
    }

    // Laplacian variance on interior pixels
    let mut lap_sum = 0_f64;
    let mut lap_sq = 0_f64;
    let mut lap_n = 0_u64;
    for y in 1..(hu - 1) {
        for x in 1..(wu - 1) {
            let idx = y * wu + x;
            let lap =
                4.0 * lums[idx] - lums[idx - 1] - lums[idx + 1] - lums[idx - wu] - lums[idx + wu];
            let lf = f64::from(lap);
            lap_sum += lf;
            lap_sq += lf * lf;
            lap_n += 1;
        }
    }
    let var = if lap_n > 0 {
        let mean = lap_sum / lap_n as f64;
        (lap_sq / lap_n as f64 - mean * mean).max(0.0)
    } else {
        0.0
    };
    let sharpness = ((var as f32).sqrt() / 42.0).clamp(0.0, 1.0);

    let mean_lum = (sum_lum / npx as f64) as f32 / 255.0;
    let clip_ratio = (clipped as f32) / (npx as f32);
    let mid_dist = (mean_lum - 0.5).abs();
    let exposure = (1.0 - mid_dist * 1.4 - clip_ratio * 0.7).clamp(0.0, 1.0);

    let white_ratio = (white_px as f32) / (npx as f32);
    let mean_sat = (sat_sum / npx as f64) as f32;
    // Heuristic: plain white doc/receipt or flat desaturated UI screenshot.
    let screenshot_like = white_ratio > 0.62 && mean_sat < 0.14;

    (sharpness, exposure, screenshot_like)
}

fn looks_like_screenshot_name(path: &Path) -> bool {
    let low = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    low.starts_with("screenshot")
        || low.starts_with("screen_")
        || low.starts_with("snip")
        || low.contains("whatsapp image")
        || low.starts_with("receipt")
        || low.starts_with("scan_")
}

/// Fast ASCII scan inside first 64 KB for EXIF `YYYY:MM:DD HH:MM:SS` timestamps.
/// Avoids decoding full image headers while handling JPEG/TIFF/WebP metadata quickly.
pub fn fast_exif_epoch(path: &Path) -> Option<i64> {
    if crate::privacy::is_cloud_placeholder(path) {
        return None;
    }
    let mut f = fs::File::open(path).ok()?;
    use std::io::Read as _;
    let mut buf = vec![0_u8; 65_536];
    let n = f.read(&mut buf).ok()?;
    let slice = &buf[..n];
    // Find ASCII pattern "20XX:MM:DD HH:MM:SS" or "19XX:MM:DD HH:MM:SS"
    if slice.len() < 19 {
        return None;
    }
    for i in 0..=(slice.len() - 19) {
        let s = &slice[i..i + 19];
        if (s[0] == b'2' || s[0] == b'1')
            && s[4] == b':'
            && s[7] == b':'
            && s[10] == b' '
            && s[13] == b':'
            && s[16] == b':'
            && let Ok(txt) = std::str::from_utf8(s)
        {
            let Ok(y) = txt[0..4].parse::<i32>() else {
                continue;
            };
            let Ok(mo) = txt[5..7].parse::<u32>() else {
                continue;
            };
            let Ok(d) = txt[8..10].parse::<u32>() else {
                continue;
            };
            let Ok(h) = txt[11..13].parse::<u32>() else {
                continue;
            };
            let Ok(mi) = txt[14..16].parse::<u32>() else {
                continue;
            };
            let Ok(se) = txt[17..19].parse::<u32>() else {
                continue;
            };
            let max_d = match mo {
                1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                4 | 6 | 9 | 11 => 30,
                2 => {
                    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
                    if leap { 29 } else { 28 }
                }
                _ => continue,
            };
            if (1990..=2100).contains(&y)
                && (1..=12).contains(&mo)
                && (1..=max_d).contains(&d)
                && h < 24
                && mi < 60
                && se < 60
            {
                return Some(civil_to_epoch_secs(y, mo, d, h, mi, se));
            }
        }
    }
    None
}

fn civil_to_epoch_secs(year: i32, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    days * 86_400 + i64::from(hour) * 3600 + i64::from(min) * 60 + i64::from(sec)
}

fn sys_time_to_secs(t: SystemTime) -> i64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(0))
        .unwrap_or(0)
}

/// Scores folder entries on a worker thread (cancellable via `cancel`).
pub fn score_folder_entries(
    entries: &[FolderEntry],
    favorites: &HashSet<String>,
    hidden: &MemoriesHiddenStore,
    cancel: &CancelToken,
    mut on_progress: impl FnMut(usize, usize),
) -> Vec<ScoredPhoto> {
    let total = entries.len();
    let mut out = Vec::with_capacity(total);
    for (i, e) in entries.iter().enumerate() {
        if cancel.is_cancelled() {
            break;
        }
        let path_str = e.path.to_string_lossy().into_owned();
        if hidden.hidden_photo_paths.contains(&path_str) {
            on_progress(i + 1, total);
            continue;
        }
        let exif_ts = fast_exif_epoch(&e.path);
        let has_exif_date = exif_ts.is_some();
        let epoch = exif_ts.unwrap_or_else(|| sys_time_to_secs(e.modified));
        let date = SimpleDate::from_epoch_secs(epoch);
        let favorite = favorites.contains(&path_str);

        let (sharpness, exposure, doc_like, dhash) = match decode_thumbnail(&e.path, 160) {
            Ok((tw, th, rgba)) => {
                let (sh, ex, dl) = score_image_quality(tw, th, &rgba);
                let dh = compute_dhash(tw, th, &rgba);
                (sh, ex, dl, dh)
            }
            Err(_) => (0.2, 0.4, false, 0),
        };
        let screenshot_like = doc_like || looks_like_screenshot_name(&e.path);
        let mut total_score = sharpness * 45.0 + exposure * 25.0;
        if favorite {
            total_score += 40.0;
        }
        if screenshot_like {
            total_score -= 35.0;
        }
        out.push(ScoredPhoto {
            path: e.path.clone(),
            date,
            has_exif_date,
            sharpness,
            exposure,
            screenshot_like,
            favorite,
            dhash,
            total_score,
        });
        on_progress(i + 1, total);
    }
    out
}

/// Drops near-duplicate burst frames (keeping highest-scored frame per perceptual cluster)
/// and diversifies picks across distinct hours before sorting chronologically.
pub fn pick_diverse_best(mut candidates: Vec<ScoredPhoto>, max_count: usize) -> Vec<ScoredPhoto> {
    candidates.sort_by(|a, b| {
        b.total_score
            .partial_cmp(&a.total_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut kept: Vec<ScoredPhoto> = Vec::new();
    let mut hour_counts: HashMap<(i32, u8, u8, u8), usize> = HashMap::new();

    for c in candidates {
        if kept.len() >= max_count {
            break;
        }
        if c.screenshot_like && !c.favorite && !kept.is_empty() {
            continue;
        }
        let dup = c.dhash != 0
            && kept
                .iter()
                .any(|k| k.dhash != 0 && hamming_distance(k.dhash, c.dhash) <= 6);
        if dup {
            continue;
        }
        let key = (c.date.year, c.date.month, c.date.day, c.date.hour);
        let cnt = hour_counts.entry(key).or_insert(0);
        if *cnt >= 3 && !c.favorite {
            continue;
        }
        *cnt += 1;
        kept.push(c);
    }
    kept.sort_by_key(|p| p.date.epoch_secs);
    kept
}

/// Generates all curated offline Memory cards from scored photos.
pub fn build_memory_cards(
    scored: &[ScoredPhoto],
    now_secs: i64,
    hidden: &MemoriesHiddenStore,
) -> Vec<MemoryCard> {
    if scored.is_empty() {
        return Vec::new();
    }
    let today = SimpleDate::from_epoch_secs(now_secs);
    let mut cards: Vec<MemoryCard> = Vec::new();

    let push_card = |cards: &mut Vec<MemoryCard>,
                     id: String,
                     kind: MemoryKind,
                     title: String,
                     group: Vec<ScoredPhoto>,
                     max_items: usize| {
        if hidden.hidden_memory_ids.contains(&id) || group.is_empty() {
            return;
        }
        let picked = pick_diverse_best(group, max_items);
        if picked.is_empty() {
            return;
        }
        let cover = picked
            .iter()
            .max_by(|a, b| {
                a.total_score
                    .partial_cmp(&b.total_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(&picked[0]);
        let used_mtime_fallback = picked.iter().any(|p| !p.has_exif_date);
        let subtitle = if used_mtime_fallback {
            format!("{} photos · file date used", picked.len())
        } else {
            format!("{} photos · EXIF curated", picked.len())
        };
        cards.push(MemoryCard {
            id,
            kind,
            title,
            subtitle,
            cover_path: cover.path.clone(),
            photo_paths: picked.into_iter().map(|p| p.path).collect(),
            used_mtime_fallback,
        });
    };

    // 1. On This Day (same month/day across prior years)
    let otd: Vec<ScoredPhoto> = scored
        .iter()
        .filter(|p| {
            p.date.month == today.month && p.date.day == today.day && p.date.year < today.year
        })
        .cloned()
        .collect();
    if !otd.is_empty() {
        push_card(
            &mut cards,
            format!("otd-{:02}-{:02}", today.month, today.day),
            MemoryKind::OnThisDay,
            format!("On This Day · {} {}", today.month_name(), today.day),
            otd,
            18,
        );
    }

    // 2. This Week (last 7 days)
    let week_cut = now_secs - 7 * 86_400;
    let week: Vec<ScoredPhoto> = scored
        .iter()
        .filter(|p| p.date.epoch_secs >= week_cut)
        .cloned()
        .collect();
    if week.len() >= 2 {
        push_card(
            &mut cards,
            format!("week-{}-{:02}-{:02}", today.year, today.month, today.day),
            MemoryKind::ThisWeek,
            "This Week's Highlights".to_owned(),
            week,
            16,
        );
    }

    // 3. Trips & Events (cluster separated by >8h idle gap)
    let mut chrono = scored.to_vec();
    chrono.sort_by_key(|p| p.date.epoch_secs);
    const GAP_SECS: i64 = 8 * 3600;
    let mut clusters: Vec<Vec<ScoredPhoto>> = Vec::new();
    for p in chrono {
        if let Some(last) = clusters.last_mut()
            && let Some(prev) = last.last()
            && p.date.epoch_secs - prev.date.epoch_secs <= GAP_SECS
        {
            last.push(p);
        } else {
            clusters.push(vec![p]);
        }
    }
    let mut event_cards = 0_usize;
    for cl in clusters.into_iter().rev() {
        if event_cards >= 8 {
            break;
        }
        if cl.len() < 3 {
            continue;
        }
        let first = cl[0].date;
        let last = cl[cl.len() - 1].date;
        let days = ((last.epoch_secs - first.epoch_secs) / 86_400).max(0) + 1;
        let title = if days >= 2 {
            format!("{days}-Day Trip · {} {}", first.month_name(), first.year)
        } else {
            format!(
                "{} {} · {} {}",
                first.weekday_name(),
                first.daypart(),
                first.month_name(),
                first.year
            )
        };
        let id = format!("evt-{}", first.epoch_secs);
        push_card(&mut cards, id, MemoryKind::TripOrEvent, title, cl, 20);
        event_cards += 1;
    }

    // 4. Monthly Highlights
    let mut by_month: HashMap<(i32, u8), Vec<ScoredPhoto>> = HashMap::new();
    for p in scored {
        by_month
            .entry((p.date.year, p.date.month))
            .or_default()
            .push(p.clone());
    }
    let mut month_keys: Vec<(i32, u8)> = by_month.keys().copied().collect();
    month_keys.sort_unstable();
    month_keys.reverse();
    for (y, m) in month_keys.into_iter().take(6) {
        if let Some(grp) = by_month.remove(&(y, m))
            && grp.len() >= 2
        {
            let sample = SimpleDate {
                year: y,
                month: m,
                day: 1,
                hour: 12,
                weekday: 0,
                epoch_secs: 0,
            };
            push_card(
                &mut cards,
                format!("mo-{y}-{m:02}"),
                MemoryKind::Month,
                format!("{} {y}", sample.month_name()),
                grp,
                20,
            );
        }
    }

    // 5. Year in Review
    let mut by_year: HashMap<i32, Vec<ScoredPhoto>> = HashMap::new();
    for p in scored {
        by_year.entry(p.date.year).or_default().push(p.clone());
    }
    let mut year_keys: Vec<i32> = by_year.keys().copied().collect();
    year_keys.sort_unstable();
    year_keys.reverse();
    for y in year_keys.into_iter().take(4) {
        if let Some(grp) = by_year.remove(&y)
            && grp.len() >= 3
        {
            push_card(
                &mut cards,
                format!("yr-{y}"),
                MemoryKind::Year,
                format!("{y} Year in Review"),
                grp,
                24,
            );
        }
    }

    cards
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_photo(name: &str, secs: i64, sharp: f32, dhash: u64, fav: bool) -> ScoredPhoto {
        ScoredPhoto {
            path: PathBuf::from(name),
            date: SimpleDate::from_epoch_secs(secs),
            has_exif_date: true,
            sharpness: sharp,
            exposure: 0.8,
            screenshot_like: false,
            favorite: fav,
            dhash,
            total_score: sharp * 45.0 + 20.0 + if fav { 40.0 } else { 0.0 },
        }
    }

    #[test]
    fn dhash_and_quality_scoring_work() {
        let mut solid = vec![250_u8; 32 * 32 * 4];
        let (sh_s, _ex_s, doc) = score_image_quality(32, 32, &solid);
        assert!(doc, "solid white buffer should flag as doc/screenshot-like");
        assert!(sh_s < 0.05);

        // Checkerboard has high Laplacian sharpness
        for y in 0..32_usize {
            for x in 0..32_usize {
                let v = if (x + y) % 2 == 0 { 20_u8 } else { 230_u8 };
                let o = (y * 32 + x) * 4;
                solid[o] = v;
                solid[o + 1] = v;
                solid[o + 2] = v;
                solid[o + 3] = 255;
            }
        }
        let (sh_c, _ex_c, doc_c) = score_image_quality(32, 32, &solid);
        assert!(!doc_c);
        assert!(
            sh_c > 0.5,
            "checkerboard sharpness expected >0.5, got {sh_c}"
        );
        assert_eq!(hamming_distance(0b1010, 0b1110), 1);
    }

    #[test]
    fn duplicate_collapse_and_memory_clustering_work() {
        let now = civil_to_epoch_secs(2026, 12, 29, 15, 0, 0);
        let otd_last_year = civil_to_epoch_secs(2025, 12, 29, 11, 0, 0);
        let trip_base = civil_to_epoch_secs(2026, 12, 25, 10, 0, 0);
        let items = vec![
            mk_photo("otd.jpg", otd_last_year, 0.7, 0x0000_0000_FFFF_0000, false),
            mk_photo(
                "burst_blurry.jpg",
                trip_base,
                0.2,
                0xAAAA_AAAA_5555_5555,
                false,
            ),
            mk_photo(
                "burst_sharp.jpg",
                trip_base + 5,
                0.9,
                0xAAAA_AAAA_5555_5555,
                false,
            ), // exact dup hash -> keeps sharp!
            mk_photo(
                "trip_2.jpg",
                trip_base + 3600,
                0.8,
                0xFFFF_0000_0000_FFFF,
                true,
            ),
            mk_photo(
                "trip_3.jpg",
                trip_base + 7200,
                0.6,
                0x0F0F_0F0F_F0F0_F0F0,
                false,
            ),
        ];
        let picked = pick_diverse_best(items.clone(), 10);
        assert!(
            picked
                .iter()
                .any(|p| p.path == Path::new("burst_sharp.jpg"))
        );
        assert!(
            !picked
                .iter()
                .any(|p| p.path == Path::new("burst_blurry.jpg"))
        );

        let cards = build_memory_cards(&items, now, &MemoriesHiddenStore::default());
        assert!(cards.iter().any(|c| c.kind == MemoryKind::OnThisDay));
        assert!(cards.iter().any(|c| c.kind == MemoryKind::TripOrEvent));
        assert!(cards.iter().any(|c| c.kind == MemoryKind::Year));

        // Hide removes memory cleanly
        let mut hidden = MemoriesHiddenStore::default();
        hidden.hidden_memory_ids.insert("otd-12-29".to_owned());
        let filtered = build_memory_cards(&items, now, &hidden);
        assert!(!filtered.iter().any(|c| c.kind == MemoryKind::OnThisDay));
    }
}

//! Real HSV ↔ RGB ↔ CMYK color conversion & live 2D picker bitmap generators.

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

/// Converts HSV (`h: 0..360`, `s: 0..1`, `v: 0..1`) to `[r, g, b]` (`0..=255`).
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = match (h / 60.0).floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

/// Converts `[r, g, b]` (`0..=255`) to `(h: 0..360, s: 0..1, v: 0..1)`.
pub fn rgb_to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = f32::from(rgb[0]) / 255.0;
    let g = f32::from(rgb[1]) / 255.0;
    let b = f32::from(rgb[2]) / 255.0;
    let max = r.max(g.max(b));
    let min = r.min(g.min(b));
    let delta = max - min;
    let h = if delta <= 0.0001 {
        0.0
    } else if (max - r).abs() < 0.0001 {
        60.0 * (((g - b) / delta) % 6.0)
    } else if (max - g).abs() < 0.0001 {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if max <= 0.0001 { 0.0 } else { delta / max };
    (h, s, max)
}

/// Converts `[r, g, b]` (`0..=255`) to Photoshop-matching `(c, m, y, k)` integer percentages (`0..=100`).
pub fn rgb_to_cmyk(rgb: [u8; 3]) -> (i32, i32, i32, i32) {
    let r = f32::from(rgb[0]) / 255.0;
    let g = f32::from(rgb[1]) / 255.0;
    let b = f32::from(rgb[2]) / 255.0;
    let k = 1.0 - r.max(g.max(b));
    if k >= 0.999 {
        return (0, 0, 0, 100);
    }
    let c = (1.0 - r - k) / (1.0 - k);
    let m = (1.0 - g - k) / (1.0 - k);
    let y = (1.0 - b - k) / (1.0 - k);
    (
        (c * 100.0).round() as i32,
        (m * 100.0).round() as i32,
        (y * 100.0).round() as i32,
        (k * 100.0).round() as i32,
    )
}

/// Renders a crisp `size × size` Saturation × Brightness RGBA8 field for `hue` (`0..360`).
pub fn render_sv_square(hue: f32, size: u32) -> (u32, u32, Vec<u8>) {
    let mut out = vec![0_u8; (size as usize) * (size as usize) * 4];
    let denom = size.saturating_sub(1).max(1) as f32;
    for y in 0..size {
        let v = 1.0 - (y as f32 / denom);
        for x in 0..size {
            let s = x as f32 / denom;
            let [r, g, b] = hsv_to_rgb(hue, s, v);
            let o = ((y as usize) * (size as usize) + (x as usize)) * 4;
            out[o] = r;
            out[o + 1] = g;
            out[o + 2] = b;
            out[o + 3] = 255;
        }
    }
    (size, size, out)
}

/// Renders a crisp `w × h` vertical rainbow Hue bar (`0°..360°`).
pub fn render_hue_bar(w: u32, h: u32) -> (u32, u32, Vec<u8>) {
    let mut out = vec![0_u8; (w as usize) * (h as usize) * 4];
    let denom = h.saturating_sub(1).max(1) as f32;
    for y in 0..h {
        let hue = (y as f32 / denom) * 359.9;
        let [r, g, b] = hsv_to_rgb(hue, 1.0, 1.0);
        for x in 0..w {
            let o = ((y as usize) * (w as usize) + (x as usize)) * 4;
            out[o] = r;
            out[o + 1] = g;
            out[o + 2] = b;
            out[o + 3] = 255;
        }
    }
    (w, h, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_rgb_cmyk_roundtrip() {
        let rgb = [242, 107, 33];
        let (h, s, v) = rgb_to_hsv(rgb);
        let back = hsv_to_rgb(h, s, v);
        assert!((i32::from(back[0]) - i32::from(rgb[0])).abs() <= 1);
        assert!((i32::from(back[1]) - i32::from(rgb[1])).abs() <= 1);
        assert!((i32::from(back[2]) - i32::from(rgb[2])).abs() <= 1);
        let (c, m, y, k) = rgb_to_cmyk([0, 0, 0]);
        assert_eq!((c, m, y, k), (0, 0, 0, 100));
        let (w, hh, bar) = render_hue_bar(8, 32);
        assert_eq!(bar.len(), (w * hh * 4) as usize);
    }
}

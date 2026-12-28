//! Small, allocation-free helpers for deriving a speech-bubble palette from
//! the currently displayed premultiplied BGRA sprite frame.

/// Sample visible premultiplied BGRA pixels and return their alpha-weighted
/// average as opaque ARGB. Malformed, empty, or fully transparent frames have
/// no usable color. Large images are sampled on a regular grid. On a grid
/// miss, check alpha across the frame before declaring it transparent.
pub fn sample_bgra(width: i32, height: i32, pixels: &[u8]) -> Option<u32> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let width = width as usize;
    let height = height as usize;
    let count = width.checked_mul(height)?;
    if count.checked_mul(4)? != pixels.len() {
        return None;
    }

    const MAX_SAMPLES: usize = 65_536;
    let stride = ((count as f64 / MAX_SAMPLES as f64).sqrt().ceil() as usize).max(1);
    let grid = (0..height).step_by(stride).flat_map(|y| {
        (0..width).step_by(stride).map(move |x| {
            let i = (y * width + x) * 4;
            &pixels[i..i + 4]
        })
    });
    average(grid).or_else(|| {
        if stride == 1 {
            return None;
        }
        // Some pixel-art sprites have only a few visible rows or columns,
        // all of which can lie between sampled offsets. Keep color work bounded.
        average(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] != 0)
                .map(|p| p.as_slice())
                .take(MAX_SAMPLES),
        )
    })
}

fn average<'a>(pixels: impl Iterator<Item = &'a [u8]>) -> Option<u32> {
    let mut sums = [0u64; 3]; // red, green, blue, weighted by source alpha
    let mut alpha_sum = 0u64;
    for pixel in pixels {
        let (blue, green, red, alpha) = (pixel[0], pixel[1], pixel[2], pixel[3]);
        if alpha == 0 {
            continue;
        }
        // Frame storage is premultiplied BGRA. Recover each source
        // component before averaging, then weight it by visible alpha.
        let unpremultiply = |channel: u8| {
            ((u32::from(channel) * 255 + u32::from(alpha) / 2) / u32::from(alpha)).min(255) as u64
        };
        let a = u64::from(alpha);
        sums[0] += unpremultiply(red) * a;
        sums[1] += unpremultiply(green) * a;
        sums[2] += unpremultiply(blue) * a;
        alpha_sum += a;
    }
    if alpha_sum == 0 {
        return None;
    }
    let channel = |sum: u64| ((sum + alpha_sum / 2) / alpha_sum).min(255) as u32;
    Some(0xff00_0000 | (channel(sums[0]) << 16) | (channel(sums[1]) << 8) | channel(sums[2]))
}

/// The subset of colors used by the activity speech bubble.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BubblePalette {
    pub background: u32,
    pub border: u32,
    pub accent: u32,
    pub text: u32,
    pub muted: u32,
}

pub fn contrast_palette(background: u32, text: u32, accent: u32) -> BubblePalette {
    let text = ensure_contrast(text, background, 4.5);
    BubblePalette {
        background,
        text,
        muted: text,
        border: text,
        accent: ensure_contrast(accent, background, 3.0),
    }
}

/// Never inspect a frame that cannot affect the chosen bubble palette.
pub fn bubble_sample(
    steady: bool,
    high_contrast: bool,
    idle: impl FnOnce() -> Option<u32>,
    current: impl FnOnce() -> Option<u32>,
) -> Option<u32> {
    if high_contrast {
        None
    } else if steady {
        idle()
    } else {
        current().or_else(idle)
    }
}

/// Derive sprite-matched colors while retaining the caller's theme palette as
/// the safe fallback. High-contrast mode deliberately returns the supplied
/// system palette unchanged so Windows' contrast choices remain authoritative.
pub fn derive_palette(
    sprite: Option<u32>,
    dark: bool,
    high_contrast: bool,
    fallback: BubblePalette,
) -> BubblePalette {
    let Some(sprite) = sprite else {
        return fallback;
    };
    if high_contrast {
        return fallback;
    }

    let card_base = if dark { 0xff1e_2a27 } else { 0xffff_ffff };
    let edge_base = if dark { 0xff45_5b52 } else { 0xffc3_cfc6 };
    let background = blend(card_base, sprite, if dark { 0.27 } else { 0.12 });
    let border = ensure_contrast(blend(edge_base, sprite, 0.48), background, 3.0);
    let accent = ensure_contrast(sprite, background, 3.0);
    let text = if contrast(0xff00_0000, background) >= contrast(0xffff_ffff, background) {
        0xff00_0000
    } else {
        0xffff_ffff
    };
    // A distinct muted value is useful in normal palettes. On unusual sprite
    // colors, keep the same high-contrast text rather than sacrifice legibility.
    let muted_candidate = blend(text, background, 0.23);
    let muted = if contrast(muted_candidate, background) >= 4.5 {
        muted_candidate
    } else {
        text
    };
    BubblePalette {
        background,
        border,
        accent,
        text,
        muted,
    }
}

pub fn blend(base: u32, color: u32, amount: f64) -> u32 {
    let amount = amount.clamp(0.0, 1.0);
    let mut result = 0xff00_0000;
    for shift in [16, 8, 0] {
        let a = f64::from((base >> shift) & 0xff);
        let b = f64::from((color >> shift) & 0xff);
        result |= ((a + (b - a) * amount).round() as u32) << shift;
    }
    result
}

fn luminance(color: u32) -> f64 {
    let linear = |value: u32| {
        let value = f64::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear((color >> 16) & 0xff)
        + 0.7152 * linear((color >> 8) & 0xff)
        + 0.0722 * linear(color & 0xff)
}

pub fn contrast(a: u32, b: u32) -> f64 {
    let (hi, lo) = {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b), a.min(b))
    };
    (hi + 0.05) / (lo + 0.05)
}

pub fn ensure_contrast(foreground: u32, background: u32, target: f64) -> u32 {
    if contrast(foreground, background) >= target {
        return foreground;
    }
    let black = 0xff00_0000;
    let white = 0xffff_ffff;
    let toward = if contrast(black, background) >= contrast(white, background) {
        black
    } else {
        white
    };
    let mut low = 0.0;
    let mut high = 1.0;
    for _ in 0..16 {
        let mid = (low + high) / 2.0;
        if contrast(blend(foreground, toward, mid), background) >= target {
            high = mid;
        } else {
            low = mid;
        }
    }
    blend(foreground, toward, high)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_unaligned_frames_and_corrupt_metadata_are_bounded() {
        for (w, h) in [(0, 0), (-1, 1), (i32::MIN, 0), (i32::MAX, i32::MAX)] {
            assert_eq!(sample_bgra(w, h, &[255; 3]), None);
        }
        let mut seed = 0xb617_52a3u32;
        for _ in 0..512 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let (width, height) = ((seed % 21 + 1) as i32, ((seed >> 16) % 19 + 1) as i32);
            let rgb = seed | 0xff00_0000;
            let mut pixels = vec![0u8; 1 + (width * height * 4) as usize];
            let frame = &mut pixels[1..];
            assert_eq!(sample_bgra(width, height, frame), None);
            let start = seed as usize % (frame.len() / 4) * 4;
            frame[start..start + 4].copy_from_slice(&rgb.to_le_bytes());
            assert_eq!(sample_bgra(width, height, frame), Some(rgb));
            assert_eq!(sample_bgra(width, height, &frame[1..]), None);
            for dark in [true, false] {
                let palette = derive_palette(Some(rgb), dark, false, fallback());
                assert!(contrast(palette.text, palette.background) >= 4.5);
                assert!(contrast(palette.muted, palette.background) >= 4.5);
                assert!(contrast(palette.border, palette.background) >= 3.);
                assert!(contrast(palette.accent, palette.background) >= 3.);
            }
        }
    }

    #[test]
    fn sparse_opaque_pixels_between_sampling_grid_points_are_not_lost() {
        let mut pixels = vec![0; 257 * 257 * 4];
        let i = (257 + 1) * 4;
        pixels[i..i + 4].copy_from_slice(&[10, 160, 255, 255]);
        assert_eq!(sample_bgra(257, 257, &pixels), Some(0xffff_a00a));
    }

    #[test]
    fn monochrome_neon_and_tiny_frames_produce_legible_bubbles() {
        for rgb in [
            0xff000000_u32,
            0xffffffff,
            0xff000001,
            0xff00ff00,
            0xffffff00,
            0xffff00ff,
        ] {
            let pixel = rgb.to_le_bytes();
            assert_eq!(sample_bgra(1, 1, &pixel), Some(rgb));
            assert_eq!(sample_bgra(13, 27, &pixel.repeat(13 * 27)), Some(rgb));
            for dark in [false, true] {
                let b = derive_palette(Some(rgb), dark, false, fallback());
                for ink in [b.text, b.muted] {
                    assert!(contrast(ink, b.background) >= 4.5);
                }
                for mark in [b.border, b.accent] {
                    assert!(contrast(mark, b.background) >= 3.);
                }
            }
        }
    }

    fn fallback() -> BubblePalette {
        BubblePalette {
            background: 0xff20_2020,
            border: 0xff60_6060,
            accent: 0xff80_8080,
            text: 0xfff0_f0f0,
            muted: 0xffc0_c0c0,
        }
    }

    #[test]
    fn sample_skips_transparent_pixels_and_unpremultiplies() {
        // First pixel is transparent red. The visible half-alpha pixel is
        // premultiplied (B=40,G=20,R=10,A=128), representing RGB 20,40,80.
        let pixels = [0, 0, 0, 0, 40, 20, 10, 128];
        assert_eq!(sample_bgra(2, 1, &pixels), Some(0xff14_2850));
    }

    #[test]
    fn sample_alpha_weights_multiple_visible_pixels() {
        // Opaque red and half-alpha blue average to roughly 2:1 red/blue.
        let pixels = [0, 0, 255, 255, 128, 0, 0, 128];
        assert_eq!(sample_bgra(2, 1, &pixels), Some(0xffaa_0055));
    }

    #[test]
    fn invalid_and_fully_transparent_frames_have_no_sample() {
        assert_eq!(sample_bgra(0, 1, &[0, 0, 0, 255]), None);
        assert_eq!(sample_bgra(1, 1, &[0, 0, 0]), None);
        assert_eq!(sample_bgra(2, 2, &[0; 8]), None);
        assert_eq!(sample_bgra(1, 1, &[0, 0, 0, 0]), None);
    }

    #[test]
    fn missing_current_sample_uses_idle_before_theme_in_frame_mode() {
        let idle = || Some(0xffff00ff);
        for pixels in [&[0; 4][..], &[255; 3], &[]] {
            let sample = || sample_bgra(1, 1, pixels);
            assert_eq!(bubble_sample(false, false, idle, sample), idle());
            assert_eq!(bubble_sample(false, false, || None, sample), None);
        }
        for color in [0xff000000u32, 0xffffffff, 0xff00ff00] {
            let sample = || sample_bgra(1, 1, &color.to_le_bytes());
            assert_eq!(bubble_sample(false, false, idle, sample), Some(color));
            assert_eq!(bubble_sample(true, false, idle, sample), idle());
        }
    }

    #[test]
    fn steady_sampling_is_lazy_and_transparent_idle_keeps_the_theme() {
        let red = sample_bgra(1, 1, &[0, 0, 255, 255]);
        let blue = sample_bgra(1, 1, &[255, 0, 0, 255]);
        let transparent = sample_bgra(1, 1, &[0; 4]);
        let palette = |steady, current| {
            derive_palette(
                bubble_sample(steady, false, || red, || current),
                false,
                false,
                fallback(),
            )
        };
        assert_ne!(palette(false, red), palette(false, blue));
        assert_eq!(palette(true, red), palette(true, blue));
        let skip = || panic!("unexpected frame sample");
        assert_eq!(bubble_sample(false, false, skip, || blue), blue);
        assert_eq!(
            derive_palette(
                bubble_sample(true, false, || transparent, skip),
                false,
                false,
                fallback()
            ),
            fallback()
        );
        for steady in [true, false] {
            assert_eq!(bubble_sample(steady, true, skip, skip), None);
        }
    }

    #[test]
    fn derived_palette_matches_sprite_and_keeps_readable_text() {
        let sprite = 0xffd0_7020;
        for dark in [false, true] {
            let colors = derive_palette(Some(sprite), dark, false, fallback());
            assert_ne!(colors.background, fallback().background);
            assert_ne!(colors.accent, fallback().accent);
            assert!(contrast(colors.text, colors.background) >= 4.5);
            assert!(contrast(colors.muted, colors.background) >= 4.5);
            assert!(contrast(colors.border, colors.background) >= 3.0);
            assert!(contrast(colors.accent, colors.background) >= 3.0);
        }
    }

    #[test]
    fn unavailable_sample_and_high_contrast_use_the_supplied_theme_palette() {
        let expected = fallback();
        assert_eq!(derive_palette(None, false, false, expected), expected);
        assert_eq!(
            derive_palette(Some(0xff20_80f0), true, true, expected),
            expected
        );
    }
}

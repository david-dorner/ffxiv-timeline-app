//! Colour contrast: the WCAG relative luminance and contrast ratio of sRGB
//! colours, and adjusting a foreground colour until it is readable on a given
//! background. Colours are `(r, g, b)` with channels in `0.0..=1.0`.

/// An sRGB colour, channels in `0.0..=1.0`.
pub type Rgb = (f32, f32, f32);

/// `0xRRGGBB` as [`Rgb`].
pub fn rgb_from_hex(hex: u32) -> Rgb {
    let channel = |shift: u32| ((hex >> shift) & 0xff) as f32 / 255.0;
    (channel(16), channel(8), channel(0))
}

fn linear(channel: f32) -> f32 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG relative luminance, `0.0` (black) to `1.0` (white).
pub fn relative_luminance((r, g, b): Rgb) -> f32 {
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// WCAG contrast ratio of two colours, `1.0` (same luminance) to `21.0`.
pub fn contrast_ratio(a: Rgb, b: Rgb) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// `fg` drawn at `alpha` over the opaque `bg`.
pub fn composite(fg: Rgb, alpha: f32, bg: Rgb) -> Rgb {
    let mix = |f: f32, b: f32| f * alpha + b * (1.0 - alpha);
    (mix(fg.0, bg.0), mix(fg.1, bg.1), mix(fg.2, bg.2))
}

/// `fg` moved towards black (on a light background) or white (on a dark one) just far
/// enough to reach `min_ratio` against `bg`; hue is kept. Returned unchanged when it
/// already has that contrast.
pub fn readable_on(fg: Rgb, bg: Rgb, min_ratio: f32) -> Rgb {
    if contrast_ratio(fg, bg) >= min_ratio {
        return fg;
    }
    let toward = if relative_luminance(bg) >= 0.18 {
        (0.0, 0.0, 0.0)
    } else {
        (1.0, 1.0, 1.0)
    };
    // The contrast grows monotonically with the mix amount, so bisect.
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..12 {
        let mid = (lo + hi) / 2.0;
        if contrast_ratio(composite(toward, mid, fg), bg) >= min_ratio {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    composite(toward, hi, fg)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Rgb = (1.0, 1.0, 1.0);
    const BLACK: Rgb = (0.0, 0.0, 0.0);

    #[test]
    fn black_on_white_is_21_to_1() {
        assert!((contrast_ratio(BLACK, WHITE) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(WHITE, BLACK) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(WHITE, WHITE) - 1.0).abs() < 0.001);
    }

    #[test]
    fn known_ratio_of_mid_grey() {
        // #767676 on white is the classic 4.54:1.
        let ratio = contrast_ratio(rgb_from_hex(0x767676), WHITE);
        assert!((ratio - 4.54).abs() < 0.02, "{ratio}");
    }

    #[test]
    fn a_readable_colour_is_returned_unchanged() {
        let navy = rgb_from_hex(0x102040);
        assert_eq!(readable_on(navy, WHITE, 4.5), navy);
    }

    #[test]
    fn a_pale_colour_is_darkened_on_a_light_background() {
        let pale = rgb_from_hex(0xffcc66);
        let out = readable_on(pale, WHITE, 4.5);
        let ratio = contrast_ratio(out, WHITE);
        assert!((4.5..4.8).contains(&ratio), "{ratio}");
        // Still an orange: red > green > blue.
        assert!(out.0 > out.1 && out.1 > out.2);
    }

    #[test]
    fn a_dark_colour_is_lightened_on_a_dark_background() {
        let out = readable_on(rgb_from_hex(0x202060), rgb_from_hex(0x1a1a1a), 4.5);
        assert!(contrast_ratio(out, rgb_from_hex(0x1a1a1a)) >= 4.5);
    }

    #[test]
    fn compositing_at_the_extremes() {
        assert_eq!(composite(BLACK, 0.0, WHITE), WHITE);
        assert_eq!(composite(BLACK, 1.0, WHITE), BLACK);
    }
}

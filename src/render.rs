//! Build one display's wallpaper: fill-crop, resize, paint the band.

use image::imageops::{self, FilterType};
use image::{Rgb, RgbImage};

use crate::logic::crop_rect;

/// Crop `src` like macOS "Fill Screen", scale it to exactly `w` x `h` pixels
/// and paint the top `bar_px` rows pure black. With `radius_px > 0`, the band
/// also curves down into both screen edges with that radius, so the rounded
/// top corners of a full-width window sit flush against it.
pub fn render(src: &RgbImage, w: u32, h: u32, bar_px: u32, radius_px: u32) -> RgbImage {
    let (cx, cy, cw, ch) = crop_rect(src.width(), src.height(), w, h);
    let cropped = imageops::crop_imm(src, cx, cy, cw, ch).to_image();
    let mut out = if cw == w && ch == h {
        cropped
    } else {
        imageops::resize(&cropped, w, h, FilterType::Lanczos3)
    };
    let bar = bar_px.min(h);
    for y in 0..bar {
        for x in 0..w {
            out.put_pixel(x, y, Rgb([0, 0, 0]));
        }
    }
    if bar > 0 {
        paint_corners(&mut out, bar, radius_px);
    }
    out
}

/// Darken the area outside a quarter circle of radius `r` at the band's bottom
/// left and bottom right, with a 1 pixel anti-aliased edge.
fn paint_corners(out: &mut RgbImage, bar: u32, r: u32) {
    let (w, h) = out.dimensions();
    let r = r.min(w / 2).min(h - bar);
    if r == 0 {
        return;
    }
    let rf = f64::from(r);
    let cy = f64::from(bar) + rf;
    for y in bar..bar + r {
        for i in 0..r {
            let dx = rf - (f64::from(i) + 0.5);
            let dy = cy - (f64::from(y) + 0.5);
            let black = ((dx.hypot(dy) - rf) + 0.5).clamp(0.0, 1.0);
            if black == 0.0 {
                continue;
            }
            for x in [i, w - 1 - i] {
                let p = out.get_pixel_mut(x, y);
                for c in p.0.iter_mut() {
                    *c = (f64::from(*c) * (1.0 - black)).round() as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_size_and_black_band() {
        let src = RgbImage::from_pixel(400, 300, Rgb([200, 100, 50]));
        let out = render(&src, 160, 100, 7, 0);
        assert_eq!(out.dimensions(), (160, 100));
        for y in 0..7 {
            for x in 0..160 {
                assert_eq!(out.get_pixel(x, y), &Rgb([0, 0, 0]));
            }
        }
        assert_ne!(out.get_pixel(80, 7), &Rgb([0, 0, 0]));
    }

    #[test]
    fn zero_bar_paints_nothing() {
        let src = RgbImage::from_pixel(10, 10, Rgb([255, 255, 255]));
        let out = render(&src, 10, 10, 0, 8);
        assert_eq!(out.get_pixel(0, 0), &Rgb([255, 255, 255]));
    }

    #[test]
    fn corners_curve_into_both_edges() {
        let src = RgbImage::from_pixel(200, 100, Rgb([255, 255, 255]));
        let out = render(&src, 200, 100, 10, 20);
        let black = Rgb([0, 0, 0]);
        let white = Rgb([255, 255, 255]);
        // Right under the band, at both screen edges: black.
        assert_eq!(out.get_pixel(0, 10), &black);
        assert_eq!(out.get_pixel(199, 10), &black);
        // Inside the quarter circle, near its centre: untouched.
        assert_eq!(out.get_pixel(19, 29), &white);
        assert_eq!(out.get_pixel(180, 29), &white);
        // Below the curve and away from the edges: untouched.
        assert_eq!(out.get_pixel(0, 30), &white);
        assert_eq!(out.get_pixel(100, 10), &white);
        // Left and right are mirror images.
        for y in 10..30 {
            for x in 0..20 {
                assert_eq!(out.get_pixel(x, y), out.get_pixel(199 - x, y));
            }
        }
    }

    #[test]
    fn zero_radius_keeps_a_flat_band() {
        let src = RgbImage::from_pixel(50, 50, Rgb([255, 255, 255]));
        let out = render(&src, 50, 50, 5, 0);
        assert_eq!(out.get_pixel(0, 5), &Rgb([255, 255, 255]));
    }
}

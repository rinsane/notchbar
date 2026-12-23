//! Build one display's wallpaper: fill-crop, resize, paint the band.

use image::imageops::{self, FilterType};
use image::{Rgb, RgbImage};

use crate::logic::crop_rect;

/// Crop `src` like macOS "Fill Screen", scale it to exactly `w` x `h` pixels
/// and paint the top `bar_px` rows pure black.
pub fn render(src: &RgbImage, w: u32, h: u32, bar_px: u32) -> RgbImage {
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
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_size_and_black_band() {
        let src = RgbImage::from_pixel(400, 300, Rgb([200, 100, 50]));
        let out = render(&src, 160, 100, 7);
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
        let out = render(&src, 10, 10, 0);
        assert_eq!(out.get_pixel(0, 0), &Rgb([255, 255, 255]));
    }
}

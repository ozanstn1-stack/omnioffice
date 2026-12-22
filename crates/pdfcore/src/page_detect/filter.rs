//! Colour filters for a corrected page: colour, greyscale and adaptive black
//! and white. The bilevel filter subtracts a local box mean, so uneven light
//! across the page does not turn one corner solid black.

use super::ScanFilter;
use image::{DynamicImage, GrayImage, Luma, RgbaImage};

/// Applies one of the scanner's filters to a corrected page.
pub fn apply_filter(image: &RgbaImage, filter: ScanFilter) -> RgbaImage {
    match filter {
        ScanFilter::Colour => image.clone(),
        ScanFilter::Greyscale => {
            let luma = DynamicImage::ImageRgba8(image.clone()).to_luma8();
            DynamicImage::ImageLuma8(luma).to_rgba8()
        }
        ScanFilter::BlackWhite => {
            let luma = DynamicImage::ImageRgba8(image.clone()).to_luma8();
            let bilevel = adaptive_bilevel(&luma);
            DynamicImage::ImageLuma8(bilevel).to_rgba8()
        }
        ScanFilter::MagicColor => magic_color_enhance(image),
    }
}

/// Flattens uneven paper illumination across RGB channels using a local box
/// mean while lifting near-white background toward crisp white and giving
/// colored stamps/ink a mild saturation & contrast boost.
fn magic_color_enhance(image: &RgbaImage) -> RgbaImage {
    let (w, h) = image.dimensions();
    let (width, height) = (w as usize, h as usize);
    if width == 0 || height == 0 {
        return RgbaImage::new(0, 0);
    }
    let stride = width + 1;
    let mut int_r = vec![0u64; stride * (height + 1)];
    let mut int_g = vec![0u64; stride * (height + 1)];
    let mut int_b = vec![0u64; stride * (height + 1)];
    for y in 0..height {
        let (mut sr, mut sg, mut sb) = (0u64, 0u64, 0u64);
        for x in 0..width {
            let p = image.get_pixel(x as u32, y as u32).0;
            sr += p[0] as u64;
            sg += p[1] as u64;
            sb += p[2] as u64;
            let idx = (y + 1) * stride + (x + 1);
            let above = y * stride + (x + 1);
            int_r[idx] = int_r[above] + sr;
            int_g[idx] = int_g[above] + sg;
            int_b[idx] = int_b[above] + sb;
        }
    }
    const RADIUS: usize = 25;
    let mut out = RgbaImage::new(w, h);
    for y in 0..height {
        let top = y.saturating_sub(RADIUS);
        let bottom = (y + RADIUS + 1).min(height);
        for x in 0..width {
            let left = x.saturating_sub(RADIUS);
            let right = (x + RADIUS + 1).min(width);
            let count = ((right - left) * (bottom - top)) as f32;
            let box_mean = |buf: &[u64]| -> f32 {
                let sum = buf[bottom * stride + right] + buf[top * stride + left]
                    - buf[bottom * stride + left]
                    - buf[top * stride + right];
                sum as f32 / count
            };
            let (mr, mg, mb) = (box_mean(&int_r), box_mean(&int_g), box_mean(&int_b));
            let local_white = mr.max(mg).max(mb).max(40.0);
            let px = image.get_pixel(x as u32, y as u32).0;

            let mut norm = [0f32; 3];
            for (c, mc) in [mr, mg, mb].into_iter().enumerate() {
                let denom = 0.65 * local_white + 0.35 * mc.max(40.0);
                let mut v = (px[c] as f32 * 255.0 / denom).clamp(0.0, 255.0);
                if v >= 240.0 {
                    v = 240.0 + (v - 240.0) * 1.1;
                }
                norm[c] = v;
            }
            let luma = 0.299 * norm[0] + 0.587 * norm[1] + 0.114 * norm[2];
            let boost = 1.22f32;
            let r = (luma + (norm[0] - luma) * boost).round().clamp(0.0, 255.0) as u8;
            let g = (luma + (norm[1] - luma) * boost).round().clamp(0.0, 255.0) as u8;
            let b = (luma + (norm[2] - luma) * boost).round().clamp(0.0, 255.0) as u8;
            out.put_pixel(x as u32, y as u32, image::Rgba([r, g, b, px[3]]));
        }
    }
    out
}

/// Local-mean threshold: a pixel becomes ink when it is clearly darker than
/// its neighbourhood, so a shadow gradient does not swallow the page.
fn adaptive_bilevel(luma: &GrayImage) -> GrayImage {
    let (width, height) = luma.dimensions();
    let (width, height) = (width as usize, height as usize);
    if width == 0 || height == 0 {
        return GrayImage::new(0, 0);
    }
    let stride = width + 1;
    let mut integral = vec![0u64; stride * (height + 1)];
    for y in 0..height {
        let mut row = 0u64;
        for x in 0..width {
            row += luma.get_pixel(x as u32, y as u32)[0] as u64;
            integral[(y + 1) * stride + (x + 1)] = integral[y * stride + (x + 1)] + row;
        }
    }
    const RADIUS: usize = 15;
    let mut output = GrayImage::new(width as u32, height as u32);
    for y in 0..height {
        for x in 0..width {
            let left = x.saturating_sub(RADIUS);
            let top = y.saturating_sub(RADIUS);
            let right = (x + RADIUS + 1).min(width);
            let bottom = (y + RADIUS + 1).min(height);
            let count = ((right - left) * (bottom - top)) as u64;
            let sum = integral[bottom * stride + right] + integral[top * stride + left]
                - integral[bottom * stride + left]
                - integral[top * stride + right];
            let mean = (sum / count) as i64;
            let value = luma.get_pixel(x as u32, y as u32)[0] as i64;
            let ink = value * 100 < mean * 92;
            output.put_pixel(x as u32, y as u32, Luma([if ink { 0u8 } else { 255u8 }]));
        }
    }
    output
}

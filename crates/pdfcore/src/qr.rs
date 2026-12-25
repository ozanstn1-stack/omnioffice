//! Pure-Rust QR code encoding (RGBA / PNG / SVG) and decoding via `rxing`.
//!
//! Reuses the `rxing` crate already compiled into `pdfcore` for GİB karekod
//! reading (`gibqr.rs`), so zero new dependencies are added.

use crate::docutil::RawImage;
use crate::error::{PdfError, PdfResult};
use crate::gibqr;
use image::{ImageFormat, RgbaImage};
use rxing::{BarcodeFormat, Writer};
use std::io::Cursor;

pub const MAX_QR_PAYLOAD_BYTES: usize = 2048;

fn validate_payload(text: &str) -> PdfResult<&str> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(PdfError::InvalidInput("QR payload is empty.".to_string()));
    }
    if trimmed.len() > MAX_QR_PAYLOAD_BYTES {
        return Err(PdfError::InvalidInput(format!("QR payload exceeds {MAX_QR_PAYLOAD_BYTES} bytes.")));
    }
    Ok(trimmed)
}

fn encode_matrix(text: &str, size_px: i32) -> PdfResult<rxing::common::BitMatrix> {
    rxing::qrcode::QRCodeWriter
        .encode(text, &BarcodeFormat::QR_CODE, size_px, size_px)
        .map_err(|error| PdfError::ProcessingFailed(format!("QR encode failed: {error}")))
}

/// Encodes `text` as a compact boolean module grid (row-major, `true` = dark).
pub(crate) fn encode_qr_bool_matrix(text: &str) -> PdfResult<(usize, usize, Vec<bool>)> {
    let payload = validate_payload(text)?;
    let matrix = encode_matrix(payload, 0)?;
    let width = matrix.getWidth() as usize;
    let height = matrix.getHeight() as usize;
    let mut modules = Vec::with_capacity(width.saturating_mul(height));
    for y in 0..height {
        for x in 0..width {
            modules.push(matrix.get(x as u32, y as u32));
        }
    }
    Ok((width, height, modules))
}

/// Renders `text` into an RGBA QR image with foreground `fg` and background `bg`.
pub fn encode_qr_rgba(text: &str, size_px: u32, fg: [u8; 4], bg: [u8; 4]) -> PdfResult<RawImage> {
    let payload = validate_payload(text)?;
    let clamped = size_px.clamp(64, 2048) as i32;
    let matrix = encode_matrix(payload, clamped)?;
    let width = matrix.getWidth();
    let height = matrix.getHeight();
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .and_then(|count| count.checked_mul(4))
        .ok_or_else(|| PdfError::InvalidInput("QR dimensions overflow.".to_string()))?;
    let mut rgba = Vec::with_capacity(pixels);
    for y in 0..height {
        for x in 0..width {
            let color = if matrix.get(x, y) { fg } else { bg };
            rgba.extend_from_slice(&color);
        }
    }
    Ok(RawImage { width, height, rgba })
}

/// Renders `text` into PNG bytes suitable for data URLs or embedded images.
pub fn encode_qr_png(text: &str, size_px: u32, fg: [u8; 4], bg: [u8; 4]) -> PdfResult<Vec<u8>> {
    let raw = encode_qr_rgba(text, size_px, fg, bg)?;
    let image = RgbaImage::from_raw(raw.width, raw.height, raw.rgba)
        .ok_or_else(|| PdfError::Internal("QR RGBA buffer size mismatch.".to_string()))?;
    let mut out = Cursor::new(Vec::new());
    image
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|error| PdfError::ProcessingFailed(format!("QR PNG encode failed: {error}")))?;
    Ok(out.into_inner())
}

/// Renders `text` into a crisp, self-contained inline SVG string.
pub fn encode_qr_svg(text: &str, size_px: u32) -> PdfResult<String> {
    let payload = validate_payload(text)?;
    let clamped = size_px.clamp(64, 1024);
    let matrix = encode_matrix(payload, 0)?;
    let width = matrix.getWidth();
    let height = matrix.getHeight();
    let mut path = String::new();
    for y in 0..height {
        for x in 0..width {
            if matrix.get(x, y) {
                path.push_str(&format!("M{x},{y}h1v1h-1z"));
            }
        }
    }
    Ok(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{clamped}" height="{clamped}" shape-rendering="crispEdges"><rect width="{width}" height="{height}" fill="#ffffff"/><path d="{path}" fill="#000000"/></svg>"##
    ))
}

/// Decodes the first QR code found in raw PNG/JPEG/WebP/BMP/GIF image bytes.
pub fn decode_qr_image_bytes(bytes: &[u8]) -> PdfResult<Option<String>> {
    let decoded = image::load_from_memory(bytes)
        .map_err(|error| PdfError::InvalidImage(format!("Could not decode QR image: {error}")))?;
    let rgba = decoded.to_rgba8();
    Ok(gibqr::decode_rgba(rgba.as_raw(), rgba.width(), rgba.height()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_png_and_rgba_roundtrip_via_decoder() {
        let payload = "OmniOffice doğrulama 2026";
        let raw = encode_qr_rgba(payload, 256, [0, 0, 0, 255], [255, 255, 255, 255]).expect("rgba");
        assert_eq!(gibqr::decode_rgba(&raw.rgba, raw.width, raw.height).as_deref(), Some(payload));

        let png = encode_qr_png(payload, 256, [0, 0, 0, 255], [255, 255, 255, 255]).expect("png");
        assert!(png.starts_with(b"\x89PNG"));
        assert_eq!(decode_qr_image_bytes(&png).expect("decode").as_deref(), Some(payload));
    }

    #[test]
    fn qr_svg_contains_viewbox_and_rejects_empty_or_oversized_payload() {
        let svg = encode_qr_svg("https://omnioffice.local/v10.2.0", 200).expect("svg");
        assert!(svg.starts_with("<svg "));
        assert!(svg.contains("viewBox=\"0 0 "));
        assert!(svg.contains("<path d=\"M"));
        assert!(svg.ends_with("</svg>"));

        assert!(encode_qr_png("   ", 200, [0, 0, 0, 255], [255, 255, 255, 255]).is_err());
        let too_long = "a".repeat(MAX_QR_PAYLOAD_BYTES + 1);
        assert!(encode_qr_svg(&too_long, 200).is_err());
    }
}

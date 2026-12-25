//! Shared document model for Writer, Calc and Impress.
//!
//! The model is the in-app source of truth. File formats (DOCX, ODT, XLSX,
//! PPTX, ...) are import/export targets; the native `.oswk` unit format is the
//! model serialized as JSON, so a round-trip never loses anything the suite
//! understands. Fields are optional/defaulted so older files keep opening when
//! the model grows.

use base64::Engine;
use serde::{Deserialize, Serialize};

pub const MM_TO_PT: f64 = 72.0 / 25.4;
pub const PT_TO_MM: f64 = 25.4 / 72.0;
/// CSS pixels at the conventional 96 dpi used by the editors.
pub const PT_TO_PX: f64 = 96.0 / 72.0;
pub const PX_TO_PT: f64 = 72.0 / 96.0;

pub fn pt_to_px(pt: f64) -> f64 {
    pt * PT_TO_PX
}

pub fn px_to_pt(px: f64) -> f64 {
    px * PX_TO_PT
}

// ---------------------------------------------------------------------------
// Shared
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DocMetadata {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    pub creator: String,
    pub last_modified_by: String,
    pub created: String,
    pub modified: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ImageData {
    pub name: String,
    pub mime: String,
    pub data_base64: String,
    pub alt: String,
    /// Source-image crop; `None` shows the full picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<ImageCrop>,
}

impl Default for ImageData {
    fn default() -> Self {
        Self {
            name: "image".into(),
            mime: "image/png".into(),
            data_base64: String::new(),
            alt: String::new(),
            crop: None,
        }
    }
}

/// Fractions of the source image trimmed from each side (0..1).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ImageCrop {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl ImageData {
    pub fn from_bytes(name: &str, bytes: &[u8]) -> Self {
        let mime = guess_mime(name, bytes);
        Self {
            name: name.to_string(),
            mime,
            data_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
            alt: String::new(),
            crop: None,
        }
    }

    pub fn from_path(path: &std::path::Path) -> std::io::Result<Self> {
        let bytes = std::fs::read(path)?;
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "image".into());
        Ok(Self::from_bytes(&name, &bytes))
    }

    pub fn bytes(&self) -> Vec<u8> {
        base64::engine::general_purpose::STANDARD.decode(self.data_base64.as_bytes()).unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.data_base64.is_empty()
    }

    /// Intrinsic size in pixels (0,0 when the format is unknown to the decoder).
    pub fn pixel_size(&self) -> (u32, u32) {
        image::load_from_memory(&self.bytes()).map(|image| (image.width(), image.height())).unwrap_or((0, 0))
    }

    pub fn extension(&self) -> &'static str {
        match self.mime.as_str() {
            "image/jpeg" | "image/jpg" => "jpg",
            "image/gif" => "gif",
            "image/bmp" => "bmp",
            "image/tiff" => "tiff",
            "image/webp" => "webp",
            "image/svg+xml" => "svg",
            _ => "png",
        }
    }
}

pub fn guess_mime(name: &str, bytes: &[u8]) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        return "image/jpeg".into();
    }
    if lower.ends_with(".gif") {
        return "image/gif".into();
    }
    if lower.ends_with(".bmp") {
        return "image/bmp".into();
    }
    if lower.ends_with(".webp") {
        return "image/webp".into();
    }
    if lower.ends_with(".svg") {
        return "image/svg+xml".into();
    }
    if lower.ends_with(".png") {
        return "image/png".into();
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        return "image/jpeg".into();
    }
    if bytes.starts_with(b"\x89PNG") {
        return "image/png".into();
    }
    "image/png".into()
}

/// A cell-based anchor used by floating sheet objects (images).
///
/// `address` is the top-left cell (`D2`); the offsets are the EMU distances
/// from that cell's top-left corner, exactly as an OOXML drawing stores them.
/// `to_*` is only filled when the source anchor was a `twoCellAnchor`, so a
/// package written elsewhere keeps its bottom-right corner even though the
/// exporter itself emits `oneCellAnchor` from `width_px`/`height_px`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CellAnchor {
    pub address: String,
    pub col_off_emu: i64,
    pub row_off_emu: i64,
    #[serde(default)]
    pub to_address: Option<String>,
    #[serde(default)]
    pub to_col_off_emu: i64,
    #[serde(default)]
    pub to_row_off_emu: i64,
}

impl CellAnchor {
    /// A bare anchor with no offsets, e.g. `A1`.
    pub fn at(address: &str) -> Self {
        Self { address: address.to_string(), ..Default::default() }
    }
}

pub use crate::model_calc::*;
pub use crate::model_impress::*;
pub use crate::model_writer::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_fields_are_optional_in_saved_json() {
        // Files saved before the language fields existed must still load,
        // and an unknown language must not be written back as `null`.
        let old_run: Run = serde_json::from_str(r#"{"text":"old"}"#).unwrap();
        assert_eq!(old_run.lang, None);
        let paragraph: TextParagraph = serde_json::from_str(r#"{"text":"old","level":1}"#).unwrap();
        assert_eq!(paragraph.lang, None);
        let deck: Deck = serde_json::from_str(r#"{"title":"old"}"#).unwrap();
        assert_eq!(deck.lang, None);
        assert!(!serde_json::to_string(&deck).unwrap().contains("lang"));
        let tagged: Run = serde_json::from_str(r#"{"text":"t","lang":"tr-TR"}"#).unwrap();
        assert_eq!(tagged.lang.as_deref(), Some("tr-TR"));
    }

    #[test]
    fn writer_model_roundtrips_json() {
        let mut document = TextDocument::new_blank("Test");
        document.blocks.push(Block::heading("Intro", 1));
        let mut table = TableData::simple(2, 3, 400.0);
        table.rows[1].cells[0].blocks.push(Block::paragraph("cell"));
        document.blocks.push(Block::Table { table });
        let json = serde_json::to_string(&document).unwrap();
        let back: TextDocument = serde_json::from_str(&json).unwrap();
        assert_eq!(back.blocks.len(), 3);
    }

    #[test]
    fn workbook_default_shape() {
        let workbook = Workbook::new_blank("Test");
        assert_eq!(workbook.sheets.len(), 1);
        assert_eq!(workbook.sheets[0].row_count, 200);
        assert_eq!(workbook.unique_sheet_name("Sheet"), "Sheet");
        let mut workbook = workbook;
        workbook.sheets.push(Sheet::new("Sheet"));
        assert_eq!(workbook.unique_sheet_name("Sheet"), "Sheet2");
    }

    #[test]
    fn image_roundtrip() {
        let image = ImageData::from_bytes("x.png", &[0x89, b'P', b'N', b'G']);
        assert_eq!(image.mime, "image/png");
        assert_eq!(image.bytes().len(), 4);
        assert_eq!(image.extension(), "png");
    }
}

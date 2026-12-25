#![forbid(unsafe_code)]
// Refuse panicking shortcuts in production code (E1.7 ratchet): a library
// crate that parses untrusted documents must return its errors, not unwind.
// Tests keep their freedom; the gate is `cargo clippy --all-targets`.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! officecore - local-first document engine for OmniOffice.
//!
//! Handles the document model and the file formats behind the Writer, Calc,
//! Impress and Tools modules. Everything runs offline on the user's machine;
//! macros and embedded scripts are never executed, and ZIP/XML inputs are
//! bounded so hostile documents cannot exhaust memory.
//!
//! * `model`     - shared document model (the in-app source of truth)
//! * `address`   - A1 cell addressing helpers
//! * `formula`   - formula text and function names across XLSX / ODF
//! * `zip`       - hardened ZIP container reader/writer
//! * `xml`       - OOXML/ODF XML tree helpers
//! * `pdfcanvas` - vector PDF output with embedded OFL fonts

pub mod address;
pub mod citations;
pub mod cleaner;
pub mod compat;
mod compat_writer;
pub mod csvio;
pub mod docx;
pub mod docx_provenance;
pub mod eml;
pub mod encoding;
pub mod epub;
mod epub_read;
pub mod error;
pub mod formula;
mod fuzz;
pub use fuzz::fuzz_office_roundtrip;
pub mod hyphen_tr;
pub mod io;
pub mod latex_math;
pub mod layout;
mod layout_calc;
mod layout_calc_cf;
mod layout_calc_charts;
mod layout_calc_hf;
mod layout_calc_style;
mod layout_impress;
mod layout_impress_notes;
mod layout_writer_blocks;
mod layout_writer_chart;
mod layout_writer_wrap;
pub mod legacy;
pub mod mailmerge;
pub mod math_xml;
mod math_xml_read;
pub mod model;
mod model_calc;
mod model_defaults;
mod model_impress;
mod model_writer;
pub mod odf;
mod ooxml_chart;
pub mod pdfcanvas;
pub mod pdfchart;
pub(crate) mod pdfoutline;
mod pdfstruct;
pub mod pivot;
pub mod pptx;
pub mod revisions;
pub mod rtf;
pub mod schema;
pub mod textio;
pub mod ubl;
pub mod udf;
pub mod unit;
pub mod xlsx;
pub mod xml;
pub mod zip;

pub use error::{ErrorCode, OfficeError, OfficeResult};

/// Semantic version of the office engine.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Human readable summary used by the About/Settings screen.
pub fn engine_summary() -> String {
    format!("Office engine {VERSION} (docx, odt, epub, rtf, xlsx, ods, csv, pptx, odp, pdf export)")
}

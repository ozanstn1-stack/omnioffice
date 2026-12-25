//! Calc spreadsheet model types extracted from `model.rs`.

use crate::model::{CellAnchor, DocMetadata, ImageData};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// Calc
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[derive(Default)]
pub enum CellValue {
    #[default]
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BorderStyle {
    pub style: String,
    pub color: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CellBorders {
    pub top: Option<BorderStyle>,
    pub right: Option<BorderStyle>,
    pub bottom: Option<BorderStyle>,
    pub left: Option<BorderStyle>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CellStyle {
    pub font: Option<String>,
    pub size_pt: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: Option<String>,
    pub fill: Option<String>,
    pub align: String,
    pub valign: String,
    pub wrap: bool,
    pub rotation: i32,
    pub borders: CellBorders,
    pub number_format: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Cell {
    pub value: CellValue,
    pub formula: Option<String>,
    pub style: CellStyle,
    /// The text of the cell's note (a comment in Excel, an annotation in ODS).
    pub comment: Option<String>,
    /// Hyperlink target; the cell text is the label. Only `http`, `https` and
    /// `mailto` URLs and internal references (`#Sheet2!A1`, `#Name`) are valid, see
    /// [`safe_link_target`].
    pub link: Option<String>,
    /// Who wrote the note. Unset means unknown; the writers then use the
    /// application name. Like the fields below it is not serialized when unset,
    /// so older `.oswk` files and the ones older builds read are unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment_author: Option<String>,
    /// The note stays on screen instead of appearing on hover.
    #[serde(skip_serializing_if = "is_false")]
    pub comment_visible: bool,
    /// The text XLSX stores as the link's `display` when it differs from the
    /// cell text. On a cell with no text ODS shows it (or the target) as the label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_display: Option<String>,
    /// The screen tip shown when pointing at the link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_tooltip: Option<String>,
    /// The range a dynamic-array formula spills into (`B2:B4`), set by the
    /// editor when it saves; the XLSX writer marks the cell as Excel's dynamic array.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spill: Option<String>,
}

/// The longest hyperlink target kept, comfortably above Excel's own limit.
const MAX_LINK_TARGET: usize = 8_192;

/// A hyperlink target the editor stores, writes and follows, trimmed; `None`
/// for anything else.
///
/// Only `http`, `https` and `mailto` URLs and internal references (a leading
/// `#`, as in `#Sheet2!A1`) pass. `file:`, `javascript:`, `data:` and other
/// schemes, UNC paths (`\\server\share`, `//server/share`) and bare relative
/// paths are dropped: a document must not be able to open a local program or
/// leak credentials to a network share when its link is followed.
pub fn safe_link_target(target: &str) -> Option<String> {
    let target = target.trim();
    if target.is_empty() || target.len() > MAX_LINK_TARGET || target.chars().any(char::is_control) {
        return None;
    }
    let lower = target.to_ascii_lowercase();
    let after = |scheme: &str| lower.strip_prefix(scheme).filter(|rest| !rest.trim_start_matches('/').is_empty());
    let allowed = after("http://").is_some()
        || after("https://").is_some()
        || after("mailto:").is_some()
        || lower.strip_prefix('#').is_some_and(|rest| !rest.is_empty());
    allowed.then(|| target.to_string())
}

/// Paper, orientation and print options for one sheet.
///
/// Mirrors the `pageSetup`/`printOptions`/`printMargins`/`headerFooter` parts
/// of an XLSX so a print-ready sheet survives a round trip through the native
/// format. The V3.1 fields are covered by the container-level
/// `#[serde(default)]`, so older `.oswk` units load unchanged and pull the
/// intended defaults (not zero) from [`PrintSettings::default`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PrintSettings {
    /// Excel paper size code; 9 is A4, 1 is Letter.
    pub paper_size: u32,
    pub landscape: bool,
    /// Percentage scale, 10..400.
    pub scale: u32,
    pub fit_to_width: u32,
    pub fit_to_height: u32,
    pub center_horizontally: bool,
    #[serde(default)]
    pub center_vertically: bool,
    pub print_gridlines: bool,
    pub print_headings: bool,
    /// Row number repeated at the top of every page, e.g. "1:1".
    pub print_titles_rows: Option<String>,
    /// Column letter repeated at the left of every page, e.g. "A:A".
    #[serde(default)]
    pub print_titles_cols: Option<String>,
    /// The printed range as a relative A1 range (`A1:D40`), from
    /// `_xlnm.Print_Area`.
    #[serde(default)]
    pub print_area: Option<String>,
    pub different_first_page: bool,
    pub different_odd_even: bool,
    pub header: String,
    pub footer: String,
    /// Page margins in inches, as OOXML stores them. Missing keys in an older
    /// unit fall back to the container-level `Default`, not to zero.
    pub margin_left: f64,
    pub margin_right: f64,
    pub margin_top: f64,
    pub margin_bottom: f64,
    pub margin_header: f64,
    pub margin_footer: f64,
    /// `firstHeader`/`firstFooter`/`evenHeader`/`evenFooter` format strings,
    /// active when the matching `different_*` flag is set. The odd header and
    /// footer stay in `header`/`footer`.
    #[serde(default)]
    pub first_header: String,
    #[serde(default)]
    pub first_footer: String,
    #[serde(default)]
    pub even_header: String,
    #[serde(default)]
    pub even_footer: String,
    /// Manual horizontal page breaks as 0-based row indexes (`<rowBreaks>`).
    #[serde(default)]
    pub row_breaks: Vec<u32>,
    /// Manual vertical page breaks as 0-based column indexes (`<colBreaks>`).
    #[serde(default)]
    pub col_breaks: Vec<u32>,
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            paper_size: 9,
            landscape: false,
            scale: 100,
            fit_to_width: 1,
            fit_to_height: 0,
            center_horizontally: false,
            center_vertically: false,
            print_gridlines: false,
            print_headings: false,
            print_titles_rows: None,
            print_titles_cols: None,
            print_area: None,
            different_first_page: false,
            different_odd_even: false,
            header: String::new(),
            footer: String::new(),
            margin_left: 0.7,
            margin_right: 0.7,
            margin_top: 0.75,
            margin_bottom: 0.75,
            margin_header: 0.3,
            margin_footer: 0.3,
            first_header: String::new(),
            first_footer: String::new(),
            even_header: String::new(),
            even_footer: String::new(),
            row_breaks: Vec::new(),
            col_breaks: Vec::new(),
        }
    }
}

impl Cell {
    pub fn is_empty(&self) -> bool {
        matches!(self.value, CellValue::Empty)
            && self.formula.is_none()
            && self.style == CellStyle::default()
            && self.comment.is_none()
            // A hyperlink on a blank cell is real content (and exactly what the
            // XLSX importer produces); treating it as empty dropped the link on
            // the next export.
            && self.link.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MergeRange {
    pub start: String,
    pub end: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ChartSeries {
    pub name: String,
    pub range: String,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ChartData {
    pub kind: String,
    pub title: String,
    pub categories: String,
    pub series: Vec<ChartSeries>,
    pub legend: bool,
    pub x_title: String,
    pub y_title: String,
    pub stacked: bool,
    pub show_labels: bool,
    /// Cached category labels (ChartML `c:strCache`). Empty means the chart only
    /// carries ranges, which is how documents written before V3.1 import.
    #[serde(default)]
    pub categories_cache: Vec<String>,
    /// Cached series values aligned with `series` (ChartML `c:numCache`); an
    /// empty inner vector means that series only carries a range.
    #[serde(default)]
    pub series_values_cache: Vec<Vec<f64>>,
    /// Doughnut hole as a percentage of the radius (`c:holeSize`, 10..90). `None`
    /// is Excel's default of 50, so a plain doughnut stays untouched on a round
    /// trip. Unset keys are not serialized, which keeps older `.oswk` files and
    /// the files older builds read free of keys they do not know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_size: Option<u32>,
    /// Scatter flavour, spelled like `c:scatterStyle`: `lineMarker`, `line`,
    /// `smoothMarker` or `smooth`. `None` is markers only. A scatter chart reads
    /// its X values from `categories`; the series ranges are the Y values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scatter_style: Option<String>,
    /// Optional regression trendline: `"none"`, `"linear"`, or `"exponential"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trendline: Option<String>,
    /// Whether to draw the `R²` coefficient beside the trendline.
    #[serde(default, skip_serializing_if = "is_false")]
    pub show_r2: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ChartPlacement {
    pub id: String,
    pub chart: ChartData,
    pub anchor: String,
    pub width_px: f64,
    pub height_px: f64,
}

/// A picture floating over a worksheet.
///
/// The bytes live in [`ImageData`]; the anchor and size mirror the `xdr:pic`
/// in the drawing part so an XLSX import/export round trip is stable.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SheetImage {
    pub image: ImageData,
    pub anchor: CellAnchor,
    pub width_px: f64,
    pub height_px: f64,
    /// Clockwise rotation in degrees, as written to `a:xfrm/@rot`.
    pub rotation_deg: f64,
}

/// One threshold of a color scale, data bar or icon set (the `cfvo` of XLSX,
/// a `formatting-entry` of ODS).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CondThreshold {
    /// `min`, `max`, `num`, `percent`, `percentile` or `formula`.
    pub kind: String,
    /// The number (or, for `formula`, the formula) the kind needs; empty for
    /// `min` and `max`.
    pub value: String,
    /// The colour of a color-scale stop. Data bars and icon sets leave it unset.
    pub color: Option<String>,
}

/// One conditional-formatting rule over `range`.
///
/// `kind` is one of `greater`, `less`, `equal`, `between`, `textContains`,
/// `duplicate`, `top`, `bottom` (highlight rules styled by `fill`, `color`,
/// `bold` and `italic`), `expression` (a formula, styled the same way),
/// `colorScale`, `dataBar` and `iconSet`. The fields after `stop_if_true` belong
/// to the newer kinds; unset ones are not serialized, so a workbook that does not
/// use them reads and writes exactly as it did before they existed.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CondRule {
    pub id: String,
    pub range: String,
    pub kind: String,
    pub values: Vec<String>,
    /// Highlight fill; the bar colour of a `dataBar`.
    pub fill: Option<String>,
    /// Font colour of a highlight rule.
    pub color: Option<String>,
    pub top_n: Option<u32>,
    pub stop_if_true: bool,
    /// `colorScale`: two or three stops with their colours. `dataBar`: the lowest
    /// and highest threshold (empty means automatic minimum and maximum).
    /// `iconSet`: the lower bound of each icon, as many as the set has icons.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub thresholds: Vec<CondThreshold>,
    /// `iconSet`: the set name as OOXML spells it, e.g. `3Arrows`, `3Flags`,
    /// `3TrafficLights1`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_set: Option<String>,
    /// `iconSet`: the first icon belongs to the highest values.
    #[serde(skip_serializing_if = "is_false")]
    pub reverse_icons: bool,
    /// `dataBar` and `iconSet`: show only the bar or icon, not the cell value.
    #[serde(skip_serializing_if = "is_false")]
    pub hide_value: bool,
    /// `expression`: the formula without a leading `=`, relative to the top-left
    /// cell of `range` (the way XLSX and ODS store it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    /// Bold font of a highlight rule.
    #[serde(skip_serializing_if = "is_false")]
    pub bold: bool,
    /// Italic font of a highlight rule.
    #[serde(skip_serializing_if = "is_false")]
    pub italic: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Validation {
    pub id: String,
    pub range: String,
    pub kind: String,
    pub values: Vec<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub message: String,
    pub allow_blank: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FilterState {
    pub range: String,
    pub column: u32,
    pub values: Vec<String>,
}

/// One aggregated column of a pivot table.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PivotValueField {
    pub field: String,
    pub aggregation: String,
}

/// A filter on one pivot source field; an empty list keeps everything.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PivotFilter {
    pub field: String,
    pub values: Vec<String>,
}

/// A pivot table definition over a cell range whose first row is headers.
///
/// The definition is the source of truth in `.oswk`; XLSX export materialises
/// the computed grid as plain values at `anchor` and reports that the result
/// is not a live Excel pivot table.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PivotTable {
    pub id: String,
    pub name: String,
    pub source_sheet: String,
    pub source: String,
    pub rows: Vec<String>,
    pub columns: Vec<String>,
    pub values: Vec<PivotValueField>,
    pub filters: Vec<PivotFilter>,
    pub anchor: String,
    #[serde(default)]
    pub show_row_totals: bool,
    #[serde(default)]
    pub show_column_totals: bool,
    #[serde(default)]
    pub sort_by: Option<String>,
}

/// One column of a spreadsheet table. A calculated column carries a formula;
/// the formula is written to every body cell of the column and exported as a
/// real XLSX calculated column.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TableColumn {
    pub name: String,
    pub formula: Option<String>,
}

/// A structured spreadsheet table (the Excel "ListObject"): a named range with
/// a header row, an optional totals row, banded rows, an optional filter and
/// calculated columns. Structured references such as `Sales[Amount]` resolve
/// against `name` and the column names.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SpreadsheetTable {
    pub id: String,
    pub name: String,
    /// The full table range including the header and totals rows, e.g. `A1:D21`.
    pub range: String,
    pub has_headers: bool,
    pub has_totals: bool,
    pub banded_rows: bool,
    pub banded_columns: bool,
    pub header_fill: Option<String>,
    pub header_bold: bool,
    /// Optional built-in table style name (kept for XLSX round trips).
    pub style_name: String,
    pub columns: Vec<TableColumn>,
    /// The table's own filter state; `None` means no filter buttons.
    pub filter: Option<FilterState>,
}

impl SpreadsheetTable {
    pub fn new(name: &str, range: &str, columns: Vec<String>) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_string(),
            range: range.to_string(),
            has_headers: true,
            has_totals: false,
            banded_rows: true,
            banded_columns: false,
            header_fill: Some("#1D4ED8".into()),
            header_bold: true,
            style_name: "TableStyleMedium2".into(),
            columns: columns.into_iter().map(|name| TableColumn { name, formula: None }).collect(),
            filter: None,
        }
    }

    /// The body range (headers and totals excluded) as A1-style corners.
    pub fn body_range(&self) -> Option<(String, String)> {
        let ((start_row, start_col), (end_row, end_col)) = crate::address::parse_range(&self.range)?;
        let first_body = if self.has_headers { start_row + 1 } else { start_row };
        let last_body = if self.has_totals { end_row.saturating_sub(1) } else { end_row };
        if first_body > last_body || start_col > end_col {
            return None;
        }
        Some((crate::address::format(first_body, start_col), crate::address::format(last_body, end_col)))
    }

    /// The header range of the table, when it has headers.
    pub fn header_range(&self) -> Option<String> {
        if !self.has_headers {
            return None;
        }
        let ((start_row, start_col), (_, end_col)) = crate::address::parse_range(&self.range)?;
        Some(format!("{}:{}", crate::address::format(start_row, start_col), crate::address::format(start_row, end_col)))
    }

    /// The totals range of the table, when it has one.
    pub fn totals_range(&self) -> Option<String> {
        if !self.has_totals {
            return None;
        }
        let ((_, start_col), (end_row, end_col)) = crate::address::parse_range(&self.range)?;
        Some(format!("{}:{}", crate::address::format(end_row, start_col), crate::address::format(end_row, end_col)))
    }
}

/// Sheet protection as stored in `<sheetProtection>`.
///
/// The password never appears in clear: `password_hash` is the legacy 16-bit
/// XOR hash and `hash_value`/`salt_value`/`spin_count` carry the modern
/// SHA-512 verifier, both exactly as Excel wrote them. The editor cannot
/// unlock a protected sheet without the password and does not attempt to; the
/// fields exist so a protected workbook round-trips byte-for-attribute.
/// `options` holds the boolean attributes that were set (see `Sheet::protection`);
/// true means the corresponding action stays locked.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SheetProtection {
    /// True when `<sheetProtection>` says the sheet itself is protected.
    pub enabled: bool,
    /// Legacy `password` attribute (16-bit hash), when present.
    pub password_hash: Option<String>,
    /// Modern `algorithmName` (usually `SHA-512`).
    pub algorithm_name: String,
    pub hash_value: String,
    pub salt_value: String,
    pub spin_count: u32,
    /// Locked-action attribute names that are on, sorted for a stable order:
    /// `formatCells`, `formatColumns`, `formatRows`, `insertRows`, ... .
    pub options: Vec<String>,
}

/// The recognised `<sheetProtection>` boolean attributes, in schema order.
pub const SHEET_PROTECTION_OPTIONS: [&str; 15] = [
    "objects",
    "scenarios",
    "formatCells",
    "formatColumns",
    "formatRows",
    "insertColumns",
    "insertRows",
    "insertHyperlinks",
    "deleteColumns",
    "deleteRows",
    "selectLockedCells",
    "sort",
    "autoFilter",
    "pivotTables",
    "selectUnlockedCells",
];

/// A pivot cache/table read back from a package, kept as its original parts.
///
/// The grid a pivot renders is already in the sheet cells, so the editor never
/// recomputes from the cache. These raw parts exist purely so a re-export
/// writes the same live Excel pivot instead of silently flattening it; the
/// records are base64 because `.oswk` is JSON.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PreservedPivot {
    /// The pivot table's `name` attribute, e.g. `PivotTable1`.
    pub name: String,
    /// Sheet the pivot table belongs to.
    pub sheet: String,
    /// The `cacheId` from the workbook's `<pivotCaches>` list.
    pub cache_id: u32,
    /// Raw `xl/pivotCache/pivotCacheDefinitionN.xml` text.
    pub definition_xml: String,
    /// Raw `xl/pivotCache/pivotCacheRecordsN.xml` bytes, base64 encoded.
    #[serde(default)]
    pub records_base64: Option<String>,
    /// Raw `xl/pivotTables/pivotTableN.xml` text.
    pub table_xml: String,
    /// Original records part path, kept so the re-export keeps the same target.
    #[serde(default)]
    pub records_part: Option<String>,
    /// `sheet!range` of the cache source, for display and warnings.
    pub source: String,
    /// Cache field names in order.
    pub fields: Vec<String>,
}

/// Excel-compatible in-cell sparkline (`line`, `column`, or `winLoss`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Sparkline {
    pub location: String,
    pub range: String,
    /// `line` | `column` | `winLoss`
    pub kind: String,
    pub color: Option<String>,
    pub negative_color: Option<String>,
    pub show_markers: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Sheet {
    pub id: String,
    pub name: String,
    pub row_count: u32,
    pub col_count: u32,
    pub cells: BTreeMap<String, Cell>,
    pub col_widths: BTreeMap<u32, f64>,
    pub row_heights: BTreeMap<u32, f64>,
    /// Original pixel widths of hidden columns so Excel Unhide restores them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hidden_col_widths: BTreeMap<u32, f64>,
    /// Original pixel heights of hidden rows so Excel Unhide restores them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hidden_row_heights: BTreeMap<u32, f64>,
    pub merges: Vec<MergeRange>,
    pub freeze_rows: u32,
    pub freeze_cols: u32,
    pub charts: Vec<ChartPlacement>,
    /// Pictures floating over the sheet (V3.1 XLSX import/export).
    #[serde(default)]
    pub images: Vec<SheetImage>,
    /// In-cell sparklines (`<x14:sparklineGroups>` in XLSX).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sparklines: Vec<Sparkline>,
    pub pivot_tables: Vec<PivotTable>,
    /// Structured tables defined over this sheet.
    #[serde(default)]
    pub tables: Vec<SpreadsheetTable>,
    pub conditional: Vec<CondRule>,
    pub validations: Vec<Validation>,
    pub filter: Option<FilterState>,
    pub show_gridlines: bool,
    pub tab_color: Option<String>,
    /// Print layout; kept in the native format and written to XLSX.
    pub print: PrintSettings,
    /// Legacy sheet-protection hash; empty means the sheet is unprotected.
    pub sheet_protection: String,
    /// Full `<sheetProtection>` state (V3.1). `sheet_protection` keeps the
    /// legacy password hash so older units and the frontend stay compatible.
    #[serde(default)]
    pub protection: SheetProtection,
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "Sheet1".into(),
            row_count: 200,
            col_count: 26,
            cells: BTreeMap::new(),
            col_widths: BTreeMap::new(),
            row_heights: BTreeMap::new(),
            hidden_col_widths: BTreeMap::new(),
            hidden_row_heights: BTreeMap::new(),
            merges: Vec::new(),
            freeze_rows: 0,
            freeze_cols: 0,
            charts: Vec::new(),
            images: Vec::new(),
            sparklines: Vec::new(),
            pivot_tables: Vec::new(),
            tables: Vec::new(),
            conditional: Vec::new(),
            validations: Vec::new(),
            filter: None,
            show_gridlines: true,
            tab_color: None,
            print: PrintSettings::default(),
            sheet_protection: String::new(),
            protection: SheetProtection::default(),
        }
    }
}

impl Sheet {
    pub fn new(name: &str) -> Self {
        Self { id: uuid::Uuid::new_v4().to_string(), name: name.to_string(), ..Default::default() }
    }

    pub fn set(&mut self, address: &str, cell: Cell) {
        if cell.is_empty() {
            self.cells.remove(address);
        } else {
            self.cells.insert(address.to_string(), cell);
        }
    }

    pub fn get(&self, address: &str) -> Option<&Cell> {
        self.cells.get(address)
    }

    /// Number of cells that are not empty (statistics pane).
    pub fn used_cells(&self) -> usize {
        self.cells.len()
    }

    pub fn extend_for(&mut self, address: &str) {
        if let Some((row, col)) = crate::address::parse(address) {
            if row + 1 > self.row_count {
                self.row_count = row + 1 + 50;
            }
            if col + 1 > self.col_count {
                self.col_count = col + 1 + 5;
            }
        }
    }
}

/// A workbook- or sheet-scoped defined name.
///
/// `definition` holds the raw target - a range (`Data!A1:A99`), a cell, a
/// constant or a formula - so a name can point at anything a formula can
/// express. `sheet` is `None` for a workbook-level name, which is what makes
/// `VAT_RATE` visible from every sheet.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct NamedRange {
    pub name: String,
    pub definition: String,
    pub sheet: Option<String>,
    pub comment: String,
}

impl NamedRange {
    /// True when the name is visible from every sheet.
    pub fn is_workbook_scope(&self) -> bool {
        self.sheet.as_deref().map(str::trim).unwrap_or("").is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Workbook {
    pub id: String,
    pub title: String,
    pub sheets: Vec<Sheet>,
    pub active_sheet: usize,
    /// Defined names, workbook-level and per-sheet.
    pub names: Vec<NamedRange>,
    pub metadata: DocMetadata,
    /// Pivot caches/tables imported raw from a package (V3.1); re-exported
    /// as-is so a live Excel pivot survives an edit-and-save cycle.
    #[serde(default)]
    pub preserved_pivots: Vec<PreservedPivot>,
}

impl Default for Workbook {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: "Untitled spreadsheet".into(),
            sheets: vec![Sheet::new("Sheet1")],
            active_sheet: 0,
            names: Vec::new(),
            metadata: DocMetadata::default(),
            preserved_pivots: Vec::new(),
        }
    }
}

impl Workbook {
    pub fn new_blank(title: &str) -> Self {
        Self { id: uuid::Uuid::new_v4().to_string(), title: title.to_string(), ..Default::default() }
    }

    /// Names visible from `sheet`: workbook-level names plus that sheet's own.
    pub fn names_for(&self, sheet: &str) -> Vec<&NamedRange> {
        self.names.iter().filter(|entry| entry.is_workbook_scope() || entry.sheet.as_deref() == Some(sheet)).collect()
    }

    pub fn unique_sheet_name(&self, base: &str) -> String {
        let mut index = 1;
        loop {
            let name = if index == 1 { base.to_string() } else { format!("{base}{index}") };
            if !self.sheets.iter().any(|sheet| sheet.name == name) {
                return name;
            }
            index += 1;
        }
    }
}

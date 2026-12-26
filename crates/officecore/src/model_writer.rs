//! Writer document model types extracted from `model.rs`.

use crate::model::{DocMetadata, ImageData};
use crate::model_calc::ChartData;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Writer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PageSetup {
    pub size: String,
    pub width_pt: f64,
    pub height_pt: f64,
    pub orientation: String,
    pub margin_top_pt: f64,
    pub margin_right_pt: f64,
    pub margin_bottom_pt: f64,
    pub margin_left_pt: f64,
    pub columns: u32,
    pub column_spacing_pt: f64,
    pub header_distance_pt: f64,
    pub footer_distance_pt: f64,
    pub different_first_page: bool,
}

impl Default for PageSetup {
    fn default() -> Self {
        Self {
            size: "a4".into(),
            width_pt: 595.28,
            height_pt: 841.89,
            orientation: "portrait".into(),
            margin_top_pt: 72.0,
            margin_right_pt: 72.0,
            margin_bottom_pt: 72.0,
            margin_left_pt: 72.0,
            columns: 1,
            column_spacing_pt: 24.0,
            header_distance_pt: 36.0,
            footer_distance_pt: 36.0,
            different_first_page: false,
        }
    }
}

impl PageSetup {
    pub fn from_preset(size: &str, orientation: &str) -> Self {
        let (width, height) = match size {
            "a5" => (419.53, 595.28),
            "letter" => (612.0, 792.0),
            "legal" => (612.0, 1008.0),
            "a3" => (841.89, 1190.55),
            _ => (595.28, 841.89),
        };
        let landscape = orientation == "landscape";
        Self {
            size: size.to_string(),
            width_pt: if landscape { height } else { width },
            height_pt: if landscape { width } else { height },
            orientation: orientation.to_string(),
            ..Default::default()
        }
    }

    pub fn apply_orientation(&mut self, orientation: &str) {
        let landscape = orientation == "landscape";
        let currently_landscape = self.width_pt > self.height_pt;
        if landscape != currently_landscape {
            std::mem::swap(&mut self.width_pt, &mut self.height_pt);
        }
        self.orientation = orientation.to_string();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ParaStyle {
    pub id: String,
    pub name: String,
    pub based_on: Option<String>,
    pub next: Option<String>,
    pub font: Option<String>,
    pub size_pt: Option<f64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub color: Option<String>,
    pub highlight: Option<String>,
    pub align: Option<String>,
    pub line_spacing: Option<f64>,
    pub space_before_pt: Option<f64>,
    pub space_after_pt: Option<f64>,
    pub indent_left_pt: Option<f64>,
    pub indent_right_pt: Option<f64>,
    pub first_line_pt: Option<f64>,
    pub outline_level: Option<u32>,
    pub keep_with_next: Option<bool>,
    pub page_break_before: Option<bool>,
}

impl Default for ParaStyle {
    fn default() -> Self {
        Self {
            id: "Normal".into(),
            name: "Normal".into(),
            based_on: None,
            next: None,
            font: None,
            size_pt: None,
            bold: None,
            italic: None,
            underline: None,
            strike: None,
            color: None,
            highlight: None,
            align: None,
            line_spacing: None,
            space_before_pt: None,
            space_after_pt: None,
            indent_left_pt: None,
            indent_right_pt: None,
            first_line_pt: None,
            outline_level: None,
            keep_with_next: None,
            page_break_before: None,
        }
    }
}

pub use crate::model_defaults::default_styles;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ListInfo {
    pub kind: String,
    pub level: u32,
    pub start: u32,
    pub marker: String,
}

impl Default for ListInfo {
    fn default() -> Self {
        Self { kind: "bullet".into(), level: 0, start: 1, marker: "•".into() }
    }
}

/// One custom tab stop on a paragraph's ruler.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TabStop {
    /// Distance from the left margin, in points.
    pub pos_pt: f64,
    /// `left`, `center`, `right` or `decimal`.
    pub align: String,
}

impl Default for TabStop {
    fn default() -> Self {
        Self { pos_pt: 0.0, align: "left".into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ParaProps {
    pub style: String,
    pub align: String,
    pub line_spacing: f64,
    pub space_before_pt: f64,
    pub space_after_pt: f64,
    pub indent_left_pt: f64,
    pub indent_right_pt: f64,
    pub first_line_pt: f64,
    pub list: Option<ListInfo>,
    pub page_break_before: bool,
    /// Pagination rules written to DOCX as `w:keepNext` / `w:keepLines`.
    #[serde(default)]
    pub keep_with_next: bool,
    #[serde(default)]
    pub keep_together: bool,
    /// Custom tab stops, written to DOCX `w:tabs` and ODF `style:tab-stops`.
    #[serde(default)]
    pub tabs: Vec<TabStop>,
}

impl Default for ParaProps {
    fn default() -> Self {
        Self {
            style: "Normal".into(),
            align: "left".into(),
            line_spacing: 1.15,
            space_before_pt: 0.0,
            space_after_pt: 8.0,
            indent_left_pt: 0.0,
            indent_right_pt: 0.0,
            first_line_pt: 0.0,
            list: None,
            page_break_before: false,
            keep_with_next: false,
            keep_together: false,
            tabs: Vec::new(),
        }
    }
}

/// The formatting a run carried before a tracked formatting change.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct RunFormat {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: Option<String>,
    pub highlight: Option<String>,
    pub font: Option<String>,
    pub size_pt: Option<f64>,
}

/// A tracked revision attached to a run.
///
/// `kind` is `insert`, `delete` or `format`. Deleted text stays in the model
/// (shown struck through while revisions are visible) until the revision is
/// accepted or rejected, which is what makes accept/reject lossless.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct RevisionMark {
    pub id: String,
    pub kind: String,
    pub author: String,
    pub date: String,
    /// Formatting before the change; only set for `format` revisions.
    pub original: Option<RunFormat>,
}

/// A resolved document field, e.g. a cross reference or a date field.
///
/// `kind` is one of `page`, `pages`, `date`, `time`, `title`, `author`,
/// `ref`, `refPage`, `footnote`, `bookmark`, `figure`, `table`. `target`
/// names the bookmark or footnote the field points at; `cached` is the last
/// rendered value so the field never has to be recomputed to be displayed.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FieldRef {
    pub kind: String,
    pub target: String,
    pub cached: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: Option<String>,
    pub highlight: Option<String>,
    pub font: Option<String>,
    pub size_pt: Option<f64>,
    pub link: Option<String>,
    pub comment: Option<String>,
    pub superscript: bool,
    pub subscript: bool,
    /// Footnote id this run is the reference for.
    #[serde(default)]
    pub footnote: Option<String>,
    /// Endnote id this run is the reference for.
    #[serde(default)]
    pub endnote: Option<String>,
    /// A document field rendered at this position (page number, cross
    /// reference, date, ...).
    #[serde(default)]
    pub field: Option<FieldRef>,
    /// Tracked revision, when the run was inserted, deleted or reformatted
    /// while suggest mode was on.
    #[serde(default)]
    pub revision: Option<RevisionMark>,
    /// BCP 47 language tag of the run (`en-US`, `tr-TR`), when the source
    /// document declared one. Unset means "unknown", never a guessed default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
}

impl Run {
    /// True when the run is a tracked deletion (kept in the model until the
    /// revision is accepted or rejected).
    pub fn is_deleted(&self) -> bool {
        self.revision.as_ref().map(|revision| revision.kind == "delete").unwrap_or(false)
    }

    /// Builds a `format` revision mark capturing the run's current formatting.
    pub fn format_snapshot(&self) -> RunFormat {
        RunFormat {
            bold: self.bold,
            italic: self.italic,
            underline: self.underline,
            strike: self.strike,
            color: self.color.clone(),
            highlight: self.highlight.clone(),
            font: self.font.clone(),
            size_pt: self.size_pt,
        }
    }

    pub fn apply_format(&mut self, format: &RunFormat) {
        self.bold = format.bold;
        self.italic = format.italic;
        self.underline = format.underline;
        self.strike = format.strike;
        self.color = format.color.clone();
        self.highlight = format.highlight.clone();
        self.font = format.font.clone();
        self.size_pt = format.size_pt;
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TableCell {
    pub blocks: Vec<Block>,
    pub colspan: u32,
    pub rowspan: u32,
    pub background: Option<String>,
    pub align: String,
    pub valign: String,
    pub width_pt: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TableRow {
    pub cells: Vec<TableCell>,
    pub height_pt: Option<f64>,
    pub header: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TableData {
    pub rows: Vec<TableRow>,
    pub column_widths_pt: Vec<f64>,
    pub borders: bool,
    pub border_color: String,
    pub align: String,
}

impl TableData {
    pub fn simple(rows: u32, columns: u32, width_pt: f64) -> Self {
        let column_width = if columns > 0 { width_pt / columns as f64 } else { width_pt };
        let table_rows = (0..rows)
            .map(|row| TableRow {
                cells: (0..columns).map(|_| TableCell::default()).collect(),
                height_pt: None,
                header: row == 0,
            })
            .collect();
        Self {
            rows: table_rows,
            column_widths_pt: vec![column_width; columns as usize],
            borders: true,
            border_color: "#94a3b8".into(),
            align: "left".into(),
        }
    }
}

/// One line of a table of contents.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TocEntry {
    pub text: String,
    pub level: u32,
    pub page: u32,
    pub anchor: u32,
}

/// Properties of one Writer section.
///
/// A section owns its page setup, headers and footers. The document-level
/// `page` / `header` / `footer` fields are the **first** section; every
/// [`Block::SectionBreak`] starts the next one and carries its own copy, so a
/// document with no breaks behaves exactly as it did before V3.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SectionProps {
    pub page: PageSetup,
    pub header: Vec<Block>,
    pub footer: Vec<Block>,
    pub first_header: Vec<Block>,
    pub first_footer: Vec<Block>,
    pub even_header: Vec<Block>,
    pub even_footer: Vec<Block>,
    pub different_first_page: bool,
    pub different_odd_even: bool,
    pub columns: u32,
    /// How the section starts: `newPage`, `continuous`, `oddPage` or `evenPage`.
    pub start: String,
}

impl Default for SectionProps {
    fn default() -> Self {
        Self {
            page: PageSetup::default(),
            header: Vec::new(),
            footer: Vec::new(),
            first_header: Vec::new(),
            first_footer: Vec::new(),
            even_header: Vec::new(),
            even_footer: Vec::new(),
            different_first_page: false,
            different_odd_even: false,
            columns: 1,
            start: "newPage".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Block {
    Paragraph {
        props: ParaProps,
        runs: Vec<Run>,
    },
    Table {
        table: TableData,
    },
    Image {
        image: ImageData,
        width_pt: f64,
        height_pt: f64,
        align: String,
        caption: String,
        /// Text wrapping: `inline`, `square` or `topBottom`.
        #[serde(default)]
        wrap: String,
    },
    PageBreak,
    Rule,
    /// A table of contents whose entries were last updated in the editor; the
    /// layout and DOCX export render them as static text.
    Toc {
        #[serde(default)]
        entries: Vec<TocEntry>,
    },
    /// Starts a new section. The block itself renders no content; the section
    /// it carries applies from this point until the next break (or the end of
    /// the document).
    SectionBreak {
        #[serde(default)]
        section: SectionProps,
    },
    /// An embedded chart block rendered as vector graphics in PDF export and
    /// round-tripped cleanly across `.oswk`, DOCX ChartML, and ODT objects.
    #[serde(rename_all = "camelCase")]
    Chart {
        chart: ChartData,
        #[serde(default = "crate::model_defaults::default_chart_width_pt", alias = "width_pt")]
        width_pt: f64,
        #[serde(default = "crate::model_defaults::default_chart_height_pt", alias = "height_pt")]
        height_pt: f64,
        #[serde(default = "crate::model_defaults::default_center")]
        align: String,
        #[serde(default)]
        caption: String,
    },
    /// A LaTeX math equation block rendered as a shaded centered formula in PDF.
    #[serde(rename_all = "camelCase")]
    Equation {
        #[serde(default)]
        latex: String,
        #[serde(default = "crate::model_defaults::default_true")]
        display: bool,
        #[serde(default)]
        label: String,
    },
}

impl Default for Block {
    fn default() -> Self {
        Block::Paragraph { props: ParaProps::default(), runs: vec![Run::default()] }
    }
}

impl Block {
    pub fn paragraph(text: &str) -> Self {
        Block::Paragraph {
            props: ParaProps::default(),
            runs: vec![Run { text: text.to_string(), ..Default::default() }],
        }
    }

    pub fn heading(text: &str, level: u32) -> Self {
        let props = ParaProps { style: format!("Heading{level}"), ..Default::default() };
        Block::Paragraph { props, runs: vec![Run { text: text.to_string(), ..Default::default() }] }
    }

    pub fn plain_text(&self) -> String {
        match self {
            Block::Paragraph { runs, .. } => runs.iter().map(|run| run.text.as_str()).collect::<Vec<_>>().join(""),
            Block::Table { table } => table
                .rows
                .iter()
                .map(|row| {
                    row.cells
                        .iter()
                        .map(|cell| cell.blocks.iter().map(Block::plain_text).collect::<Vec<_>>().join(" "))
                        .collect::<Vec<_>>()
                        .join("\t")
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Block::Image { caption, .. } => caption.clone(),
            Block::Chart { chart, caption, .. } => {
                let mut parts = Vec::new();
                if !chart.title.trim().is_empty() {
                    parts.push(chart.title.trim());
                }
                if !caption.trim().is_empty() && caption.trim() != chart.title.trim() {
                    parts.push(caption.trim());
                }
                parts.join(" - ")
            }
            Block::Equation { latex, .. } => crate::latex_math::latex_to_unicode(latex),
            Block::PageBreak => "\n".into(),
            Block::Rule => "".into(),
            Block::Toc { entries } => entries.iter().map(|entry| entry.text.clone()).collect::<Vec<_>>().join("\n"),
            Block::SectionBreak { .. } => "".into(),
        }
    }

    /// True when the block is a section break.
    pub fn is_section_break(&self) -> bool {
        matches!(self, Block::SectionBreak { .. })
    }
}

/// A footnote or endnote. `runs` is the note body; numbering is automatic by
/// position, so inserting a note in the middle renumbers later notes.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Footnote {
    pub id: String,
    pub runs: Vec<Run>,
    /// Optional explicit marker; empty means automatic numbering.
    pub marker: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Bookmark {
    pub id: String,
    pub name: String,
    pub block: u32,
    pub offset: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CommentReply {
    pub author: String,
    pub text: String,
    pub created: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Comment {
    pub id: String,
    pub author: String,
    pub text: String,
    pub created: String,
    pub resolved: bool,
    #[serde(default)]
    pub modified: String,
    #[serde(default)]
    pub replies: Vec<CommentReply>,
}

/// A document watermark drawn behind the page content and carried into the
/// PDF export.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Watermark {
    pub text: String,
    pub color: Option<String>,
    /// Ink opacity, 0..1.
    pub opacity: f64,
    /// Rotation in degrees.
    pub rotation: f64,
    pub font_pt: f64,
    pub bold: bool,
}

impl Default for Watermark {
    fn default() -> Self {
        Self {
            text: "TASLAK".into(),
            color: Some("#94a3b8".into()),
            opacity: 0.18,
            rotation: 45.0,
            font_pt: 72.0,
            bold: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TextDocument {
    pub id: String,
    pub title: String,
    /// The final section's page setup. Section breaks override it from their
    /// position onwards.
    pub page: PageSetup,
    pub styles: Vec<ParaStyle>,
    pub blocks: Vec<Block>,
    pub header: Vec<Block>,
    pub footer: Vec<Block>,
    pub comments: Vec<Comment>,
    pub metadata: DocMetadata,
    /// Footnotes, numbered in the order their references first appear.
    #[serde(default)]
    pub footnotes: Vec<Footnote>,
    #[serde(default)]
    pub endnotes: Vec<Footnote>,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
    /// Suggest mode: edits are recorded as revisions instead of being applied.
    #[serde(default)]
    pub track_changes: bool,
    /// Whether pending revisions are rendered in the editor.
    #[serde(default = "default_true")]
    pub show_revisions: bool,
    /// Page watermark; `None` means none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<Watermark>,
    /// UDF elements the importer did not understand, kept so exporting the
    /// document as `.udf` writes them back instead of dropping them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preserved_udf: Vec<PreservedUdf>,
    /// Bibliography entries managed by the Writer Citations & Bibliography panel.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub citations: Vec<CitationEntry>,
    /// Citation formatting style: `apa`, `ieee`, or `mla`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub citation_style: String,
}

/// One bibliography source stored on a Writer document.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CitationEntry {
    pub id: String,
    pub key: String,
    pub kind: String,
    pub authors: String,
    pub title: String,
    pub year: String,
    pub venue: String,
    pub url: String,
}

/// One UDF element the importer did not model, kept verbatim (name plus raw
/// XML) so a round trip through the same format does not silently lose it.
/// The same idea as [`PreservedPivot`], which keeps unknown Excel pivot parts.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PreservedUdf {
    /// Local name of the element, e.g. `ozelEtiket`.
    pub name: String,
    /// The element and its children, as XML.
    pub xml: String,
}

fn default_true() -> bool {
    true
}

impl Default for TextDocument {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: "Untitled document".into(),
            page: PageSetup::default(),
            styles: default_styles(),
            blocks: vec![Block::paragraph("")],
            header: Vec::new(),
            footer: Vec::new(),
            comments: Vec::new(),
            metadata: DocMetadata::default(),
            footnotes: Vec::new(),
            endnotes: Vec::new(),
            bookmarks: Vec::new(),
            track_changes: false,
            show_revisions: true,
            watermark: None,
            preserved_udf: Vec::new(),
            citations: Vec::new(),
            citation_style: String::new(),
        }
    }
}

impl TextDocument {
    pub fn new_blank(title: &str) -> Self {
        Self { id: uuid::Uuid::new_v4().to_string(), title: title.to_string(), ..Default::default() }
    }

    pub fn plain_text(&self) -> String {
        self.blocks.iter().map(Block::plain_text).collect::<Vec<_>>().join("\n")
    }

    pub fn word_count(&self) -> usize {
        self.plain_text().split_whitespace().count()
    }

    /// The section properties in effect for block `block_index`: the most
    /// recent section break at or before it, or the first section.
    pub fn section_for_block(&self, block_index: usize) -> SectionProps {
        let mut current = self.first_section();
        for (index, block) in self.blocks.iter().enumerate() {
            if index > block_index {
                break;
            }
            if let Block::SectionBreak { section } = block {
                current = section.clone();
            }
        }
        current
    }

    /// The first section (document-level page setup, headers and footers).
    pub fn first_section(&self) -> SectionProps {
        SectionProps {
            page: self.page.clone(),
            header: self.header.clone(),
            footer: self.footer.clone(),
            first_header: Vec::new(),
            first_footer: Vec::new(),
            even_header: Vec::new(),
            even_footer: Vec::new(),
            different_first_page: self.page.different_first_page,
            different_odd_even: false,
            columns: self.page.columns,
            start: "newPage".into(),
        }
    }

    /// All section properties in document order: the first section is the
    /// document-level page setup, every section break starts the next one.
    pub fn all_sections(&self) -> Vec<SectionProps> {
        let mut sections = vec![self.first_section()];
        sections.extend(self.blocks.iter().filter_map(|block| match block {
            Block::SectionBreak { section } => Some(section.clone()),
            _ => None,
        }));
        sections
    }

    /// Footnote ids in reference order across the whole document.
    pub fn footnote_order(&self) -> Vec<String> {
        let mut order = Vec::new();
        for block in &self.blocks {
            collect_note_refs(block, &mut order, false);
        }
        order
    }

    pub fn endnote_order(&self) -> Vec<String> {
        let mut order = Vec::new();
        for block in &self.blocks {
            collect_note_refs(block, &mut order, true);
        }
        order
    }

    /// The automatic number of a footnote (1-based), or None when unknown.
    pub fn footnote_number(&self, id: &str) -> Option<usize> {
        self.footnote_order().iter().position(|candidate| candidate == id).map(|index| index + 1)
    }

    pub fn endnote_number(&self, id: &str) -> Option<usize> {
        self.endnote_order().iter().position(|candidate| candidate == id).map(|index| index + 1)
    }
}

fn collect_note_refs(block: &Block, out: &mut Vec<String>, endnotes: bool) {
    match block {
        Block::Paragraph { runs, .. } => {
            for run in runs {
                let reference = if endnotes { run.endnote.as_ref() } else { run.footnote.as_ref() };
                if let Some(id) = reference {
                    if !out.iter().any(|candidate| candidate == id) {
                        out.push(id.clone());
                    }
                }
            }
        }
        Block::Table { table } => {
            for row in &table.rows {
                for cell in &row.cells {
                    for block in &cell.blocks {
                        collect_note_refs(block, out, endnotes);
                    }
                }
            }
        }
        _ => {}
    }
}

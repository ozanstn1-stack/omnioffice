use super::*;

/// Capped warning list; file contents are never put into a message.
pub(super) struct WarningSink {
    items: Vec<String>,
    omitted: usize,
}

impl WarningSink {
    pub(super) fn new(items: Vec<String>) -> Self {
        Self { items, omitted: 0 }
    }

    pub(super) fn push(&mut self, message: String) {
        if self.items.len() < MAX_WARNINGS {
            self.items.push(message);
        } else {
            self.omitted += 1;
        }
    }

    pub(super) fn finish(mut self) -> Vec<String> {
        if self.omitted > 0 {
            self.items.push(format!("{} additional warnings were omitted.", self.omitted));
        }
        self.items
    }
}

pub(super) struct ExtractedDocument {
    pub(super) title: String,
    pub(super) headings: Vec<String>,
    pub(super) text: String,
    pub(super) locations: Vec<TextLocation>,
}

pub(super) fn metadata_only(path: &Path) -> ExtractedDocument {
    ExtractedDocument {
        title: officecore::io::file_stem(path),
        headings: Vec::new(),
        text: String::new(),
        locations: Vec::new(),
    }
}

pub(super) fn truncate_chars(text: &str, max: usize) -> (String, bool) {
    let mut chars = text.chars();
    let mut out = String::new();
    for _ in 0..max {
        match chars.next() {
            Some(ch) => out.push(ch),
            None => return (out, false),
        }
    }
    let truncated = chars.next().is_some();
    (out, truncated)
}

pub(super) fn push_location(
    locations: &mut Vec<TextLocation>,
    label: String,
    text: &str,
    path: &Path,
    warnings: &mut WarningSink,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    if locations.len() >= MAX_LOCATIONS {
        if locations.len() == MAX_LOCATIONS {
            warnings.push(format!("{}: only the first {MAX_LOCATIONS} locations are indexed.", path.display()));
        }
        return;
    }
    let (excerpt, _) = truncate_chars(trimmed, LOCATION_EXCERPT_CHARS);
    locations.push(TextLocation { label, text: excerpt });
}

pub(super) fn report_reader_warnings(read_warnings: &[String], path: &Path, warnings: &mut WarningSink) {
    for message in read_warnings.iter().take(5) {
        warnings.push(format!("{}: {message}", path.display()));
    }
}

pub(super) fn writer_extract(
    document: &TextDocument,
    read_warnings: &[String],
    path: &Path,
    warnings: &mut WarningSink,
) -> ExtractedDocument {
    report_reader_warnings(read_warnings, path, warnings);
    let mut locations = Vec::new();
    let mut headings = Vec::new();
    let mut paragraphs = 0usize;
    let mut tables = 0usize;
    let mut figures = 0usize;
    let mut blocks = 0usize;
    for block in &document.blocks {
        blocks += 1;
        let text = block.plain_text();
        match block {
            Block::Paragraph { props, .. } => {
                paragraphs += 1;
                if props.style.starts_with("Heading") {
                    let heading = text.trim();
                    if !heading.is_empty() && headings.len() < MAX_HEADINGS {
                        headings.push(truncate_chars(heading, MAX_HEADING_CHARS).0);
                    }
                }
                push_location(&mut locations, format!("paragraph {paragraphs}"), &text, path, warnings);
            }
            Block::Table { .. } => {
                tables += 1;
                push_location(&mut locations, format!("table {tables}"), &text, path, warnings);
            }
            Block::Image { .. } | Block::Chart { .. } => {
                figures += 1;
                push_location(&mut locations, format!("figure {figures}"), &text, path, warnings);
            }
            _ => {
                push_location(&mut locations, format!("block {blocks}"), &text, path, warnings);
            }
        }
    }
    ExtractedDocument { title: document.title.clone(), headings, text: document.plain_text(), locations }
}

pub(super) fn cell_value_text(value: &CellValue) -> Option<String> {
    match value {
        CellValue::Empty => None,
        CellValue::Text(text) => Some(text.clone()),
        CellValue::Number(number) => Some(if number.fract() == 0.0 && number.is_finite() && number.abs() < 1e15 {
            format!("{}", *number as i64)
        } else {
            number.to_string()
        }),
        CellValue::Bool(value) => Some(if *value { "TRUE".into() } else { "FALSE".into() }),
        CellValue::Error(error) => Some(error.clone()),
    }
}

pub(super) fn workbook_extract(
    workbook: &Workbook,
    read_warnings: &[String],
    path: &Path,
    warnings: &mut WarningSink,
) -> ExtractedDocument {
    report_reader_warnings(read_warnings, path, warnings);
    let mut locations = Vec::new();
    let mut all_text = String::new();
    for sheet in &workbook.sheets {
        let mut lines = Vec::new();
        let mut min_row = u32::MAX;
        let mut max_row = 0u32;
        let mut min_col = u32::MAX;
        let mut max_col = 0u32;
        for (address, cell) in &sheet.cells {
            let Some(value) = cell_value_text(&cell.value) else { continue };
            if value.trim().is_empty() {
                continue;
            }
            if let Some((row, column)) = officecore::address::parse(address) {
                min_row = min_row.min(row);
                max_row = max_row.max(row);
                min_col = min_col.min(column);
                max_col = max_col.max(column);
            }
            lines.push(format!("{address}: {value}"));
        }
        if lines.is_empty() {
            continue;
        }
        let label = if min_row == u32::MAX {
            sheet.name.clone()
        } else {
            let first = officecore::address::format(min_row, min_col);
            let last = officecore::address::format(max_row, max_col);
            if first == last {
                format!("{}!{}", sheet.name, first)
            } else {
                format!("{}!{}:{}", sheet.name, first, last)
            }
        };
        let text = lines.join("\n");
        all_text.push_str(&label);
        all_text.push('\n');
        all_text.push_str(&text);
        all_text.push('\n');
        push_location(&mut locations, label, &text, path, warnings);
    }
    ExtractedDocument { title: workbook.title.clone(), headings: Vec::new(), text: all_text, locations }
}

pub(super) fn deck_extract(
    deck: &officecore::model::Deck,
    read_warnings: &[String],
    path: &Path,
    warnings: &mut WarningSink,
) -> ExtractedDocument {
    report_reader_warnings(read_warnings, path, warnings);
    let mut locations = Vec::new();
    let mut all_text = String::new();
    for (index, slide) in deck.slides.iter().enumerate() {
        let mut parts = Vec::new();
        for object in &slide.objects {
            if let Some(frame) = &object.text {
                let text = frame.plain();
                if !text.trim().is_empty() {
                    parts.push(text);
                }
            }
            if let Some(table) = &object.table {
                let text = Block::Table { table: table.clone() }.plain_text();
                if !text.trim().is_empty() {
                    parts.push(text);
                }
            }
        }
        if !slide.notes.trim().is_empty() {
            parts.push(slide.notes.clone());
        }
        if parts.is_empty() {
            continue;
        }
        let label = format!("slide {}", index + 1);
        let text = parts.join("\n");
        all_text.push_str(&label);
        all_text.push('\n');
        all_text.push_str(&text);
        all_text.push('\n');
        push_location(&mut locations, label, &text, path, warnings);
    }
    ExtractedDocument { title: deck.title.clone(), headings: Vec::new(), text: all_text, locations }
}

/// Best-effort HTML to text: drops `<...>` tags. Script/style bodies stay (the
/// index is about searchable words, not rendering).
pub(super) fn strip_html_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for ch in text.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            other if !in_tag => out.push(other),
            _ => {}
        }
    }
    out
}

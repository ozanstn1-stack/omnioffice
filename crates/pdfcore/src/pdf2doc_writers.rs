//! Paragraph/heading classification, list marker parsing, and span assembly for [`super`].

use super::*;

// ---------------------------------------------------------------------------
// Paragraphs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Body,
    /// Every fragment bold, at body size.
    Bold,
    /// Noticeably larger than the body text.
    Large,
}

fn classify(line: &Line, body: f64, bold_body: bool) -> Class {
    if !line.text.chars().any(char::is_alphabetic) {
        return Class::Body;
    }
    if line.size >= body * 1.15 && line.size - body >= 1.0 {
        return Class::Large;
    }
    // On a page set in bold throughout, bold says nothing.
    if !bold_body && line.bold() {
        return Class::Bold;
    }
    Class::Body
}

/// A paragraph under construction.
#[derive(Debug, Clone)]
pub(super) struct Draft {
    lines: Vec<Line>,
    class: Class,
    marker: Option<Marker>,
    /// Set for a table block: its lines were consumed by the table rows.
    table: Option<TableLayout>,
}

impl Draft {
    pub(super) fn size(&self) -> f64 {
        dominant_size(self.lines.iter().map(|line| (line.size, line.chars())))
    }
}

/// Margins and line pitch of one column of a page.
struct FlowGeometry {
    left: f64,
    right: f64,
    pitch: f64,
    body: f64,
}

impl FlowGeometry {
    fn new(flows: &[&Flow], body: f64, page_pitch: f64) -> Option<FlowGeometry> {
        let lines: Vec<&Line> = flows.iter().flat_map(|flow| flow.lines.iter()).collect();
        let body_lines: Vec<&Line> = lines.iter().copied().filter(|line| (line.size - body).abs() <= 1.0).collect();
        let measured = if body_lines.is_empty() { &lines } else { &body_lines };
        let left = measured.iter().map(|line| line.x0).reduce(f64::min)?;
        // The 90th percentile, so one overlong line does not move the margin.
        let mut ends: Vec<f64> = measured.iter().map(|line| line.x1).collect();
        let right = percentile(&mut ends, 0.9)?;
        let pitch = line_pitch(flows.iter().flat_map(|flow| flow.lines.windows(2)), body).unwrap_or(page_pitch);
        Some(FlowGeometry { left, right, pitch, body })
    }

    fn pitch_for(&self, size: f64) -> f64 {
        if (size - self.body).abs() <= 1.0 {
            self.pitch
        } else {
            self.pitch * size / self.body
        }
    }
}

/// The distance between consecutive body lines inside a paragraph: the lower
/// quartile of the gaps, which skips the extra space between paragraphs.
fn line_pitch<'a>(pairs: impl Iterator<Item = &'a [Line]>, body: f64) -> Option<f64> {
    let mut gaps: Vec<f64> = pairs
        .filter(|pair| pair.len() == 2 && pair.iter().all(|line| (line.size - body).abs() <= 1.0))
        .map(|pair| pair[0].y - pair[1].y)
        .filter(|gap| *gap > 0.8 * body && *gap < 2.5 * body)
        .collect();
    percentile(&mut gaps, 0.25)
}

/// Splits a page's flows into paragraph drafts.
pub(super) fn page_drafts(flows: &[Flow], body: f64, bold_body: bool, space: f64) -> Vec<Draft> {
    let page_pitch = line_pitch(flows.iter().flat_map(|flow| flow.lines.windows(2)), body).unwrap_or(1.2 * body);
    let geometry_of = |column: Column| {
        let members: Vec<&Flow> = flows.iter().filter(|flow| flow.column == column).collect();
        FlowGeometry::new(&members, body, page_pitch)
    };
    let (full, left, right) = (geometry_of(Column::Full), geometry_of(Column::Left), geometry_of(Column::Right));
    let mut drafts: Vec<Draft> = Vec::new();
    let mut previous_column: Option<Column> = None;
    for flow in flows {
        let geometry = match flow.column {
            Column::Full => full.as_ref(),
            Column::Left => left.as_ref(),
            Column::Right => right.as_ref(),
        };
        let Some(geometry) = geometry else { continue };
        // Rows of a table are consumed as one block; the remaining lines run
        // through the paragraph logic below.
        let tables = table_starts(&flow.lines, space);
        let mut index = 0;
        while index < flow.lines.len() {
            if let Some((end, table)) = tables.get(&index) {
                drafts.push(Draft { lines: Vec::new(), class: Class::Body, marker: None, table: Some(table.clone()) });
                index = *end;
                continue;
            }
            let line = &flow.lines[index];
            let class = classify(line, body, bold_body);
            let mut marker = if class == Class::Large { None } else { parse_marker(&line.text) };
            let boundary = match drafts.last() {
                None => true,
                // A sentence running from the foot of the left column on to
                // the top of the right one stays one paragraph.
                Some(current) if index == 0 => {
                    !(flow.column == Column::Right
                        && previous_column == Some(Column::Left)
                        && marker.is_none()
                        && continues_in_next_column(current, line, class))
                }
                Some(current) => breaks_between(current, line, class, geometry),
            };
            // A dash opening a wrapped line is punctuation, not a bullet,
            // unless the paragraph ends there anyway or a dash list is running.
            if marker.as_ref().is_some_and(|found| !found.strong) && !boundary {
                let same_list = drafts
                    .last()
                    .and_then(|current| current.marker.as_ref())
                    .zip(marker.as_ref())
                    .is_some_and(|(current, found)| current.text == found.text);
                if !same_list {
                    marker = None;
                }
            }
            match drafts.last_mut() {
                Some(current) if !boundary && marker.is_none() => current.lines.push(line.clone()),
                _ => drafts.push(Draft { lines: vec![line.clone()], class, marker, table: None }),
            }
            index += 1;
        }
        previous_column = Some(flow.column);
    }
    drafts
}

fn continues_in_next_column(current: &Draft, next: &Line, class: Class) -> bool {
    let Some(last) = current.lines.last() else { return false };
    current.class == Class::Body
        && class == Class::Body
        && (last.size - next.size).abs() <= 0.75
        && !ends_sentence(&last.text)
        && next.text.chars().next().is_some_and(char::is_lowercase)
}

/// True when `next` starts a new paragraph rather than continuing `current`.
fn breaks_between(current: &Draft, next: &Line, class: Class, geometry: &FlowGeometry) -> bool {
    let Some(previous) = current.lines.last() else { return true };
    if class != current.class {
        return true;
    }
    let size = previous.size.max(next.size);
    if (previous.size - next.size).abs() > (0.08 * size).max(0.75) {
        return true;
    }
    let gap = previous.y - next.y;
    if gap <= 0.0 || gap > geometry.pitch_for(size) * 1.3 + 0.5 {
        return true;
    }
    // A heading over several lines is held together by size and spacing alone.
    if class == Class::Large {
        return false;
    }
    let tolerance = (0.6 * next.size).max(4.0);
    if current.marker.is_some() {
        // List text wraps under the item; a line left of the marker is body
        // text again.
        if next.x0 < current.lines[0].x0 - tolerance {
            return true;
        }
    } else if next.x0 > previous.x0 + tolerance && (current.lines.len() > 1 || previous.x0 <= geometry.left + tolerance)
    {
        // A first-line indent opens the next paragraph.
        return true;
    }
    let width = geometry.right - geometry.left;
    if width <= 0.0 {
        return false;
    }
    let short = geometry.right - previous.x1;
    if ends_sentence(&previous.text) && short > (1.5 * previous.size).max(0.08 * width) {
        return true;
    }
    // A line that stops well short of the margin ends its paragraph.
    previous.x1 - geometry.left < 0.6 * width
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end()
        .trim_end_matches(['"', '\'', '”', '’', ')', ']', '»', '*'])
        .ends_with(['.', '!', '?', ':', '…', '。', '！', '？'])
}

// ---------------------------------------------------------------------------
// Lists
// ---------------------------------------------------------------------------

const BULLETS: [char; 17] =
    ['•', '◦', '▪', '▫', '●', '○', '■', '□', '‣', '⁃', '∙', '·', '►', '▸', '➢', '\u{f0b7}', '\u{f0a7}'];
/// Markers that also open wrapped lines as punctuation.
const DASHES: [char; 3] = ['-', '–', '*'];

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Marker {
    /// As printed: "•", "2.", "(b)".
    pub(super) text: String,
    /// Characters to strip from the start of the line: the marker and the
    /// space after it.
    pub(super) len: usize,
    pub(super) kind: MarkerKind,
    /// False for dashes and asterisks, see [`DASHES`].
    strong: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MarkerKind {
    Bullet,
    /// `roman` is set for a letter that also reads as a roman numeral (i, v, x).
    Number {
        style: NumberStyle,
        value: u32,
        roman: Option<u32>,
    },
}

/// Reads a list marker at the start of a line: a bullet, or "1." "1)" "a)"
/// "(a)" "iv." and the like followed by a space and text.
pub(super) fn parse_marker(text: &str) -> Option<Marker> {
    let first = text.chars().next()?;
    if BULLETS.contains(&first) || DASHES.contains(&first) {
        let rest = &text[first.len_utf8()..];
        let body = rest.trim_start();
        let strong = BULLETS.contains(&first);
        // "- item" needs the space; "•item" does not. "--" and "**" are not markers.
        if body.is_empty() || (!strong && body.len() == rest.len()) || body.starts_with(first) {
            return None;
        }
        // Symbol and Wingdings bullets come through in the private use area.
        let printed = if ('\u{f000}'..='\u{f0ff}').contains(&first) { '•' } else { first };
        return Some(Marker {
            text: printed.to_string(),
            len: text.chars().count() - body.chars().count(),
            kind: MarkerKind::Bullet,
            strong,
        });
    }
    let (open, inner) = match text.strip_prefix('(') {
        Some(inner) => (true, inner),
        None => (false, text),
    };
    let token_len = inner.find(|character: char| !character.is_ascii_alphanumeric()).unwrap_or(inner.len());
    if token_len == 0 || token_len > 4 {
        return None;
    }
    let (token, after) = inner.split_at(token_len);
    let closing = after.chars().next()?;
    if closing != ')' && (closing != '.' || open) {
        return None;
    }
    let rest = &after[1..];
    let body = rest.trim_start();
    if body.is_empty() || body.len() == rest.len() {
        return None;
    }
    let (style, value, roman) = classify_token(token, closing)?;
    Some(Marker {
        text: text[..text.len() - rest.len()].to_string(),
        len: text.chars().count() - body.chars().count(),
        kind: MarkerKind::Number { style, value, roman },
        strong: true,
    })
}

fn classify_token(token: &str, closing: char) -> Option<(NumberStyle, u32, Option<u32>)> {
    if token.chars().all(|character| character.is_ascii_digit()) {
        return if token.len() <= 3 { Some((NumberStyle::Decimal, token.parse().ok()?, None)) } else { None };
    }
    let lower = token.chars().all(|character| character.is_ascii_lowercase());
    let upper = token.chars().all(|character| character.is_ascii_uppercase());
    if !lower && !upper {
        return None;
    }
    let roman = roman_value(token);
    let mut letters = token.chars();
    if let (Some(letter), None) = (letters.next(), letters.next()) {
        // "A. Smith" and "I. Newton" open sentences too often; a capital
        // letter needs a parenthesis to count.
        if upper && closing == '.' {
            return None;
        }
        let style = if lower { NumberStyle::LowerAlpha } else { NumberStyle::UpperAlpha };
        return Some((style, letter.to_ascii_lowercase() as u32 - 'a' as u32 + 1, roman));
    }
    let style = if lower { NumberStyle::LowerRoman } else { NumberStyle::UpperRoman };
    roman.map(|value| (style, value, None))
}

/// The value of a canonical roman numeral from i to xxxix, either case.
pub(super) fn roman_value(token: &str) -> Option<u32> {
    let lower = token.to_ascii_lowercase();
    let mut total = 0u32;
    let mut largest = 0u32;
    for character in lower.chars().rev() {
        let value = match character {
            'i' => 1,
            'v' => 5,
            'x' => 10,
            'l' => 50,
            'c' => 100,
            'd' => 500,
            'm' => 1000,
            _ => return None,
        };
        if value < largest {
            total = total.checked_sub(value)?;
        } else {
            total += value;
            largest = value;
        }
    }
    // Only the canonical spelling: "iv" but not "iiii", and no words like "mix".
    let mut canonical = String::new();
    let mut rest = total;
    for (unit, numeral) in [(10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while rest >= unit {
            canonical.push_str(numeral);
            rest -= unit;
        }
    }
    ((1..=39).contains(&total) && canonical == lower).then_some(total)
}

/// Tracks nested lists down a page: marker columns give the level, and a run
/// of numbered items at one level shares the number of its first item.
#[derive(Default)]
pub(super) struct ListTracker {
    /// Marker column of each open level and its numbering: style, start, last.
    levels: Vec<(f64, Option<(NumberStyle, u32, u32)>)>,
}

impl ListTracker {
    fn reset(&mut self) {
        self.levels.clear();
    }

    fn place(&mut self, x: f64, size: f64, marker: &Marker) -> ListItem {
        let tolerance = (0.6 * size).max(4.0);
        while self.levels.last().is_some_and(|(column, _)| x < column - tolerance) {
            self.levels.pop();
        }
        if !self.levels.last().is_some_and(|(column, _)| x <= column + tolerance) {
            self.levels.push((x, None));
        }
        let level = self.levels.len() - 1;
        let state = &mut self.levels[level].1;
        match marker.kind {
            MarkerKind::Bullet => {
                *state = None;
                ListItem { kind: ListKind::Bullet, level: level as u32, start: 1, marker: marker.text.clone() }
            }
            MarkerKind::Number { style, value, roman } => {
                let roman_style =
                    if style == NumberStyle::UpperAlpha { NumberStyle::UpperRoman } else { NumberStyle::LowerRoman };
                // "v" after "iv" is a numeral, "i" after "h" is a letter, and a
                // list opening with "i" counts in numerals.
                let (style, value) = match (roman, *state) {
                    (Some(numeral), Some((current, _, last))) if current == roman_style && numeral == last + 1 => {
                        (roman_style, numeral)
                    }
                    (Some(_), Some((current, _, last))) if current == style && value == last + 1 => (style, value),
                    (Some(1), _) => (roman_style, 1),
                    _ => (style, value),
                };
                let start = match *state {
                    Some((current, start, last)) if current == style && value == last + 1 => start,
                    _ => value,
                };
                *state = Some((style, start, value));
                ListItem { kind: ListKind::Numbered(style), level: level as u32, start, marker: marker.text.clone() }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Blocks
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HeadingKind {
    /// Set larger than the body text.
    Large,
    /// A short bold line at body size.
    Bold,
}

pub(super) fn heading_kind(draft: &Draft) -> Option<HeadingKind> {
    if draft.marker.is_some() {
        return None;
    }
    let chars: usize = draft.lines.iter().map(|line| line.text.chars().count()).sum();
    let last = draft.lines.last()?.text.trim_end();
    match draft.class {
        Class::Large if draft.lines.len() <= 3 && chars <= 200 => Some(HeadingKind::Large),
        Class::Bold if draft.lines.len() == 1 && chars <= 100 && !last.ends_with('.') => Some(HeadingKind::Bold),
        _ => None,
    }
}

pub(super) fn finish_blocks(drafts: Vec<Draft>, heading_sizes: &[i64]) -> Vec<LayoutBlock> {
    let mut lists = ListTracker::default();
    let mut blocks = Vec::new();
    for mut draft in drafts {
        let size = draft.size();
        if let Some(table) = draft.table.take() {
            lists.reset();
            blocks.push(LayoutBlock { kind: BlockKind::Table(table), spans: Vec::new(), size });
            continue;
        }
        let mut spans = assemble(draft.lines.iter().map(|line| line.fragments.as_slice()));
        let kind = match &draft.marker {
            Some(marker) => {
                strip_leading(&mut spans, marker.len);
                BlockKind::ListItem(lists.place(draft.lines[0].x0, size, marker))
            }
            None => {
                lists.reset();
                match heading_kind(&draft) {
                    Some(HeadingKind::Large) => {
                        let rank = heading_sizes.iter().position(|key| *key == size_key(size)).unwrap_or(2);
                        BlockKind::Heading(rank.min(2) as u32 + 1)
                    }
                    // Bold body-size headings rank below every larger one.
                    Some(HeadingKind::Bold) => BlockKind::Heading(heading_sizes.len().min(2) as u32 + 1),
                    None => BlockKind::Paragraph,
                }
            }
        };
        trim_spans(&mut spans);
        if !spans.is_empty() {
            blocks.push(LayoutBlock { kind, spans, size });
        }
    }
    blocks
}

/// Joins fragments into styled text: a space where the gap between two
/// fragments is wider than a thin space, and line ends joined with a space or
/// across a hyphen.
pub(super) fn assemble<'a>(lines: impl IntoIterator<Item = &'a [TextFragment]>) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    for (line_index, fragments) in lines.into_iter().enumerate() {
        let mut previous: Option<&TextFragment> = None;
        for fragment in fragments {
            let text = fragment.text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() {
                continue;
            }
            match previous {
                Some(before) => {
                    if fragment.x - (before.x + before.width) > 0.15 * before.size.min(fragment.size) {
                        push_space(&mut spans);
                    }
                }
                None if line_index > 0 => join_line_end(&mut spans, &text),
                None => {}
            }
            match spans.last_mut() {
                Some(last) if last.bold == fragment.bold && last.italic == fragment.italic => last.text.push_str(&text),
                _ => spans.push(Span { text, bold: fragment.bold, italic: fragment.italic }),
            }
            previous = Some(fragment);
        }
    }
    spans
}

fn push_space(spans: &mut [Span]) {
    if let Some(last) = spans.last_mut() {
        if !last.text.ends_with(' ') {
            last.text.push(' ');
        }
    }
}

/// Joins the next line on: across a hyphen when the word goes on in lowercase
/// ("exam-" + "ple"), keeping the hyphen of a compound split before a capital
/// ("Anglo-" + "Saxon"), and with a space otherwise.
fn join_line_end(spans: &mut Vec<Span>, next: &str) {
    let Some(last) = spans.last_mut() else { return };
    let mut ending = last.text.chars().rev();
    let (end, before) = (ending.next(), ending.next());
    match end {
        Some('\u{ad}') => {
            last.text.pop();
        }
        Some('-' | '\u{2010}') if before.is_some_and(char::is_alphabetic) => {
            if next.chars().next().is_some_and(char::is_lowercase) {
                last.text.pop();
            }
        }
        _ => {
            if !last.text.ends_with(' ') {
                last.text.push(' ');
            }
        }
    }
    if last.text.is_empty() {
        spans.pop();
    }
}

/// Removes the first `count` characters (a list marker) from the spans.
fn strip_leading(spans: &mut Vec<Span>, mut count: usize) {
    while count > 0 && !spans.is_empty() {
        let length = spans[0].text.chars().count();
        if length <= count {
            count -= length;
            spans.remove(0);
        } else {
            spans[0].text = spans[0].text.chars().skip(count).collect();
            count = 0;
        }
    }
}

pub(super) fn trim_spans(spans: &mut Vec<Span>) {
    while let Some(first) = spans.first_mut() {
        first.text = first.text.trim_start().to_string();
        if !first.text.is_empty() {
            break;
        }
        spans.remove(0);
    }
    while let Some(last) = spans.last_mut() {
        last.text.truncate(last.text.trim_end().len());
        if !last.text.is_empty() {
            break;
        }
        spans.pop();
    }
}

pub(super) fn spans_text(spans: &[Span]) -> String {
    spans.iter().map(|span| span.text.as_str()).collect()
}

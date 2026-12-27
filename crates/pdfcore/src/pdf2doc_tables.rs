//! Running header/footer removal, column flow discovery, and table detection for [`super`].

use super::*;

// ---------------------------------------------------------------------------
// Running headers, footers and page numbers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Band {
    Top,
    Bottom,
}

/// Removes running headers and footers and bare page numbers.
///
/// Only the two outermost lines in the top and bottom 15% of a page are
/// candidates. A candidate goes when the same text sits in the same band on at
/// least half the pages, when it differs only in its numbers on nearly every
/// page ("Report - page 3"), or when it is a page number set apart from the
/// body.
pub(super) fn drop_running_lines(pages: &[PageText], lines: &mut [Vec<Line>]) {
    let candidates: Vec<Vec<(usize, Band)>> = pages
        .iter()
        .zip(lines.iter())
        .map(|(page, page_lines)| {
            let mut found = Vec::new();
            if page.height <= 0.0 {
                return found;
            }
            for (index, line) in page_lines.iter().enumerate().take(2) {
                if line.y < page.height * 0.85 {
                    break;
                }
                found.push((index, Band::Top));
            }
            for (index, line) in page_lines.iter().enumerate().rev().take(2) {
                if line.y > page.height * 0.15 || found.iter().any(|(taken, _)| *taken == index) {
                    break;
                }
                found.push((index, Band::Bottom));
            }
            found
        })
        .collect();

    let mut exact: HashMap<(Band, String), usize> = HashMap::new();
    let mut loose: HashMap<(Band, String), usize> = HashMap::new();
    for (found, page_lines) in candidates.iter().zip(lines.iter()) {
        let mut seen_exact = HashSet::new();
        let mut seen_loose = HashSet::new();
        for (index, band) in found {
            let (key, numbered) = running_keys(&page_lines[*index].text);
            if seen_exact.insert((*band, key.clone())) {
                *exact.entry((*band, key)).or_default() += 1;
            }
            if seen_loose.insert((*band, numbered.clone())) {
                *loose.entry((*band, numbered)).or_default() += 1;
            }
        }
    }

    let total = pages.len();
    for (found, page_lines) in candidates.into_iter().zip(lines.iter_mut()) {
        let mut drop = BTreeSet::new();
        for (index, band) in found {
            let line = &page_lines[index];
            let (key, numbered) = running_keys(&line.text);
            let repeated = exact.get(&(band, key)).copied().unwrap_or(0);
            let renumbered = loose.get(&(band, numbered)).copied().unwrap_or(0);
            if (repeated >= 2 && repeated * 2 >= total)
                || (renumbered >= 3 && renumbered * 5 >= total * 4)
                || (is_page_number(&line.text) && set_apart(page_lines, index, band))
            {
                drop.insert(index);
            }
        }
        for index in drop.into_iter().rev() {
            page_lines.remove(index);
        }
    }
}

/// The exact text of a line for comparison, and the same with every number
/// replaced by `#`.
fn running_keys(text: &str) -> (String, String) {
    let exact = text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let mut numbered = String::new();
    let mut in_number = false;
    for character in exact.chars() {
        if character.is_ascii_digit() {
            if !in_number {
                numbered.push('#');
            }
            in_number = true;
        } else {
            numbered.push(character);
            in_number = false;
        }
    }
    (exact, numbered)
}

/// "7", "- 7 -", "Page 7", "7 / 12", "Page 7 of 12", "vii".
pub(super) fn is_page_number(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    let core = lower.trim_matches(|character: char| {
        character.is_whitespace() || matches!(character, '-' | '–' | '—' | '|' | '[' | ']' | '(' | ')' | '·' | '•')
    });
    let core = ["page", "pag.", "p.", "sayfa", "seite", "página", "pagina"]
        .iter()
        .find_map(|prefix| core.strip_prefix(prefix))
        .unwrap_or(core)
        .trim();
    let words: Vec<&str> = core
        .split(|character: char| character.is_whitespace() || character == '/')
        .filter(|word| !word.is_empty())
        .collect();
    let number = |word: &str| word.len() <= 4 && word.chars().all(|character| character.is_ascii_digit());
    match words.as_slice() {
        [single] => number(single) || roman_value(single).is_some(),
        [current, total] => number(current) && number(total),
        [current, joiner, total] => number(current) && ["of", "von", "de", "sur"].contains(joiner) && number(total),
        _ => false,
    }
}

/// True when the line is separated from the body by more than a line of space.
fn set_apart(lines: &[Line], index: usize, band: Band) -> bool {
    let line = &lines[index];
    let neighbour = match band {
        Band::Top => lines.get(index + 1),
        Band::Bottom => index.checked_sub(1).and_then(|before| lines.get(before)),
    };
    neighbour.is_none_or(|other| (line.y - other.y).abs() >= 1.6 * line.size.max(other.size))
}

// ---------------------------------------------------------------------------
// Columns
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Column {
    Full,
    Left,
    Right,
}

/// Lines that are read one after the other.
#[derive(Debug, Clone)]
pub(super) struct Flow {
    pub(super) lines: Vec<Line>,
    pub(super) column: Column,
}

/// Orders a page's lines for reading.
///
/// Without a gutter the page is one flow. With one, lines that cross it
/// (a title or an abstract over both columns) are read in place, and each
/// stretch between them is read left column first, then right column.
pub(super) fn reading_flows(lines: Vec<Line>) -> Vec<Flow> {
    let Some((start, end)) = find_gutter(&lines) else {
        return vec![Flow { lines, column: Column::Full }];
    };
    let middle = (start + end) / 2.0;
    let mut flows: Vec<Flow> = Vec::new();
    let mut left: Vec<Line> = Vec::new();
    let mut right: Vec<Line> = Vec::new();
    let flush = |flows: &mut Vec<Flow>, left: &mut Vec<Line>, right: &mut Vec<Line>| {
        if !left.is_empty() {
            flows.push(Flow { lines: std::mem::take(left), column: Column::Left });
        }
        if !right.is_empty() {
            flows.push(Flow { lines: std::mem::take(right), column: Column::Right });
        }
    };
    for line in lines {
        if crosses(&line, start, end) {
            flush(&mut flows, &mut left, &mut right);
            match flows.last_mut() {
                Some(flow) if flow.column == Column::Full => flow.lines.push(line),
                _ => flows.push(Flow { lines: vec![line], column: Column::Full }),
            }
            continue;
        }
        let (in_left, in_right): (Vec<TextFragment>, Vec<TextFragment>) =
            line.fragments.into_iter().partition(|fragment| fragment.x + fragment.width / 2.0 < middle);
        if !in_left.is_empty() {
            left.push(Line::new(in_left));
        }
        if !in_right.is_empty() {
            right.push(Line::new(in_right));
        }
    }
    flush(&mut flows, &mut left, &mut right);
    flows
}

fn crosses(line: &Line, start: f64, end: f64) -> bool {
    line.fragments.iter().any(|fragment| fragment.x < start - 1.0 && fragment.x + fragment.width > end + 1.0)
}

/// Finds the vertical gutter of a two-column page, as an x range.
///
/// The text block is scanned for the widest vertical stretch in its middle
/// half that the fewest lines touch (word gaps are closed first). It counts
/// as a gutter only when at most 40% of the lines cross it and both sides
/// hold prose: a quarter of the lines each, running most of the way to the
/// gutter, and each side is at least a fifth of the text width. The last two
/// tests keep label/value tables in one flow.
pub(super) fn find_gutter(lines: &[Line]) -> Option<(f64, f64)> {
    if lines.len() < 6 {
        return None;
    }
    let left = lines.iter().map(|line| line.x0).fold(f64::INFINITY, f64::min);
    let right = lines.iter().map(|line| line.x1).fold(f64::NEG_INFINITY, f64::max);
    let width = right - left;
    // A range that is not finite, or absurdly wide, is not a page of text.
    if !width.is_finite() || width <= 120.0 || width > MAX_GUTTER_RANGE {
        return None;
    }
    let bins = width.ceil() as usize + 1;
    let mut coverage = vec![0usize; bins];
    for line in lines {
        let mut intervals: Vec<(f64, f64)> = Vec::new();
        for fragment in &line.fragments {
            let (from, to) = (fragment.x, fragment.x + fragment.width);
            match intervals.last_mut() {
                Some(last) if from - last.1 < 0.9 * line.size => last.1 = last.1.max(to),
                _ => intervals.push((from, to)),
            }
        }
        for (from, to) in intervals {
            let first = ((from - left).floor().max(0.0) as usize).min(bins);
            let last = ((to - left).ceil().max(0.0) as usize).min(bins);
            for slot in coverage.iter_mut().take(last).skip(first) {
                *slot += 1;
            }
        }
    }
    let low = (width * 0.25) as usize;
    let high = ((width * 0.75) as usize).min(bins - 1);
    let floor = *coverage[low..=high].iter().min()?;
    if floor * 10 > lines.len() * 4 {
        return None;
    }
    let mut best: Option<(usize, usize)> = None;
    let mut index = low;
    while index <= high {
        if coverage[index] > floor {
            index += 1;
            continue;
        }
        let (mut from, mut to) = (index, index);
        while to + 1 < bins && coverage[to + 1] <= floor {
            to += 1;
        }
        while from > 0 && coverage[from - 1] <= floor {
            from -= 1;
        }
        if best.is_none_or(|(a, b)| to - from > b - a) {
            best = Some((from, to));
        }
        index = to + 1;
    }
    let (from, to) = best?;
    let (start, end) = (left + from as f64, left + to as f64 + 1.0);
    let body = body_size(lines.iter());
    if end - start < (0.8 * body).max(6.0) {
        return None;
    }

    // Each side needs room for prose: a narrow label column is not one.
    if start - left < 0.2 * width || right - end < 0.2 * width {
        return None;
    }

    let middle = (start + end) / 2.0;
    let mut left_fill = Vec::new();
    let mut right_fill = Vec::new();
    for line in lines.iter().filter(|line| !crosses(line, start, end)) {
        let reach = |left_side: bool| {
            line.fragments
                .iter()
                .filter(|fragment| (fragment.x + fragment.width / 2.0 < middle) == left_side)
                .map(|fragment| fragment.x + fragment.width)
                .reduce(f64::max)
        };
        if let Some(reach) = reach(true) {
            left_fill.push((reach - left) / (start - left).max(1.0));
        }
        if let Some(reach) = reach(false) {
            right_fill.push((reach - end) / (right - end).max(1.0));
        }
    }
    let needed = ((lines.len() as f64) * 0.25).ceil().max(3.0) as usize;
    if left_fill.len() < needed || right_fill.len() < needed {
        return None;
    }
    if percentile(&mut left_fill, 0.5)? < 0.6 || percentile(&mut right_fill, 0.5)? < 0.6 {
        return None;
    }
    Some((start, end))
}

// ---------------------------------------------------------------------------
// Tables
// ---------------------------------------------------------------------------

/// A gap wider than this between two fragments opens a new table cell.
const TABLE_X_JUMP_PT: f64 = 18.0;

/// Cell starts of consecutive rows must line up within this many points.
const TABLE_ALIGN_PT: f64 = 6.0;

/// The fewest rows a run of cell lines needs to become a table.
const TABLE_MIN_ROWS: usize = 2;

/// The gap most word pairs are separated by: a proxy for the width of a space.
/// Table column gaps are far wider, so they are left out of the estimate.
pub(super) fn median_space_width(lines: &[Line]) -> f64 {
    let mut gaps: Vec<f64> = Vec::new();
    for line in lines {
        for pair in line.fragments.windows(2) {
            let gap = pair[1].x - (pair[0].x + pair[0].width);
            if gap.is_finite() && gap > 0.0 && gap < TABLE_X_JUMP_PT {
                gaps.push(gap);
            }
        }
    }
    percentile(&mut gaps, 0.5).unwrap_or(3.0)
}

/// Finds table runs in top-to-bottom lines: each start maps to the end of the
/// run (exclusive) and the recovered table. The check is conservative: every
/// row needs at least two cells, consecutive rows must agree on the cell count
/// and their cell starts must line up, so an ordinary sentence never turns
/// into a table.
pub(super) fn table_starts(lines: &[Line], space: f64) -> HashMap<usize, (usize, TableLayout)> {
    let mut tables = HashMap::new();
    let mut index = 0;
    while index < lines.len() {
        let Some(first) = split_cells(&lines[index], space) else {
            index += 1;
            continue;
        };
        let starts: Vec<f64> = first.iter().map(|cell| cell[0].x).collect();
        let mut rows = vec![cells_to_layout(first)];
        let mut end = index + 1;
        while end < lines.len() {
            let Some(cells) = split_cells(&lines[end], space) else { break };
            if cells.len() != starts.len() {
                break;
            }
            if !cells.iter().zip(&starts).all(|(cell, start)| (cell[0].x - start).abs() <= TABLE_ALIGN_PT) {
                break;
            }
            rows.push(cells_to_layout(cells));
            end += 1;
        }
        if rows.len() >= TABLE_MIN_ROWS {
            tables.insert(index, (end, TableLayout { rows }));
            index = end;
        } else {
            index += 1;
        }
    }
    tables
}

/// Splits a line into table cells: a gap wider than 2.5 spaces (or above
/// [`TABLE_X_JUMP_PT`]) opens the next cell. A line that does not split into
/// at least two cells is never a table row.
pub(super) fn split_cells(line: &Line, space: f64) -> Option<Vec<&[TextFragment]>> {
    if line.fragments.len() < 2 {
        return None;
    }
    let limit = (2.5 * space).max(1.0);
    let mut cells: Vec<&[TextFragment]> = Vec::new();
    let mut start = 0;
    for index in 1..line.fragments.len() {
        let before = &line.fragments[index - 1];
        let gap = line.fragments[index].x - (before.x + before.width);
        if gap > limit || gap > TABLE_X_JUMP_PT {
            cells.push(&line.fragments[start..index]);
            start = index;
        }
    }
    cells.push(&line.fragments[start..]);
    (cells.len() >= 2).then_some(cells)
}

/// Builds a row of cells from fragment slices, joining each cell's fragments
/// into styled spans and trimming the result.
pub(super) fn cells_to_layout(cells: Vec<&[TextFragment]>) -> Vec<TableCellLayout> {
    cells
        .into_iter()
        .map(|fragments| {
            let x = fragments.first().map_or(0.0, |fragment| fragment.x);
            let mut spans = assemble([fragments]);
            trim_spans(&mut spans);
            TableCellLayout { spans, x }
        })
        .collect()
}

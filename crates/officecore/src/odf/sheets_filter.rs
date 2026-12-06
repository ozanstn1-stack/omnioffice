//! ODS AutoFilter (`<table:database-range>` / `visibility="filter"`) and vertical cell merge helpers.

use super::*;

pub(super) fn merge_span_attrs(sheet: &Sheet, address: &str) -> String {
    let Some(merge) = sheet.merges.iter().find(|merge| merge.start == address) else {
        return String::new();
    };
    let (Some((r1, c1)), Some((r2, c2))) = (crate::address::parse(&merge.start), crate::address::parse(&merge.end))
    else {
        return String::new();
    };
    let mut attrs = String::new();
    let col_span = c2.saturating_sub(c1) + 1;
    let row_span = r2.saturating_sub(r1) + 1;
    if col_span > 1 {
        attrs.push_str(&format!(" table:number-columns-spanned=\"{col_span}\""));
    }
    if row_span > 1 {
        attrs.push_str(&format!(" table:number-rows-spanned=\"{row_span}\""));
    }
    attrs
}

pub(super) fn read_ods_cell_merge(cell: &XmlNode, row: u32, col: u32) -> Option<MergeRange> {
    let cs = cell
        .attr_any_ns("number-columns-spanned")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1)
        .clamp(1, 256);
    let rs =
        cell.attr_any_ns("number-rows-spanned").and_then(|value| value.parse::<u32>().ok()).unwrap_or(1).clamp(1, 1024);
    (cs > 1 || rs > 1).then(|| MergeRange {
        start: crate::address::format(row, col),
        end: crate::address::format(row + rs - 1, col + cs - 1),
    })
}

pub(super) fn merge_covered_cells(sheet: &Sheet) -> HashSet<(u32, u32)> {
    let mut covered = HashSet::new();
    for merge in &sheet.merges {
        let (Some((r1, c1)), Some((r2, c2))) = (crate::address::parse(&merge.start), crate::address::parse(&merge.end))
        else {
            continue;
        };
        let (sr, er) = (r1.min(r2), r1.max(r2));
        let (sc, ec) = (c1.min(c2), c1.max(c2));
        for r in sr..=er {
            for c in sc..=ec {
                if (r, c) != (sr, sc) {
                    covered.insert((r, c));
                }
            }
        }
    }
    covered
}

pub(super) fn sheet_max_col(
    cells: &BTreeMap<String, Cell>,
    frames: &HashMap<(u32, u32), String>,
    covered: &HashSet<(u32, u32)>,
) -> u32 {
    let mut max_col = 0u32;
    for address in cells.keys() {
        if let Some((_, column)) = crate::address::parse(address) {
            max_col = max_col.max(column);
        }
    }
    for (_, column) in frames.keys() {
        max_col = max_col.max(*column);
    }
    for (_, column) in covered {
        max_col = max_col.max(*column);
    }
    max_col
}

pub(super) fn flush_empty_run(row_output: &mut String, empty_run: &mut u32) {
    if *empty_run > 0 {
        row_output.push_str(&format!("<table:table-cell table:number-columns-repeated=\"{}\"/>", *empty_run));
        *empty_run = 0;
    }
}

fn cell_filter_display(cell: &Cell) -> String {
    match &cell.value {
        CellValue::Empty => String::new(),
        CellValue::Number(number) => {
            if number.fract() == 0.0 && number.abs() < 1e15 {
                format!("{}", *number as i64)
            } else {
                format!("{number}")
            }
        }
        CellValue::Bool(value) => if *value { "TRUE" } else { "FALSE" }.to_string(),
        CellValue::Text(text) | CellValue::Error(text) => text.clone(),
    }
}

pub(super) fn filter_hidden_rows(sheet: &Sheet) -> HashSet<u32> {
    let mut out = HashSet::new();
    let Some(filter) = &sheet.filter else {
        return out;
    };
    let clean = filter.range.trim().replace('$', "");
    let Some(((r1, c1), (r2, c2))) = crate::address::parse_range(&clean) else {
        return out;
    };
    let filter_col = c1.min(c2).saturating_add(filter.column);
    if filter.values.is_empty() {
        return out;
    }
    for row in (r1.min(r2) + 1)..=r2.max(r1) {
        if sheet.row_heights.get(&row).copied().is_some_and(|height| height <= 0.0) {
            let value =
                sheet.cells.get(&crate::address::format(row, filter_col)).map_or(String::new(), cell_filter_display);
            if !filter.values.contains(&value) {
                out.insert(row);
            }
        }
    }
    out
}

pub(super) fn write_ods_database_ranges(workbook: &Workbook) -> String {
    let mut entries = String::new();
    for (idx, sheet) in workbook.sheets.iter().enumerate() {
        let Some(filter) = &sheet.filter else {
            continue;
        };
        let Some(target_range) = ods_range_address(&sheet.name, &filter.range) else {
            continue;
        };
        entries.push_str(&format!(
            "<table:database-range table:name=\"__Anonymous_Sheet_DB__{idx}\" table:target-range-address=\"{}\" table:display-filter-buttons=\"true\">",
            escape(&target_range)
        ));
        if !filter.values.is_empty() {
            entries.push_str("<table:filter>");
            if filter.values.len() > 1 {
                entries.push_str("<table:filter-or>");
            }
            for value in &filter.values {
                entries.push_str(&format!(
                    "<table:filter-condition table:field-number=\"{}\" table:value=\"{}\" table:operator=\"=\"/>",
                    filter.column,
                    escape(value)
                ));
            }
            if filter.values.len() > 1 {
                entries.push_str("</table:filter-or>");
            }
            entries.push_str("</table:filter>");
        }
        entries.push_str("</table:database-range>");
    }
    if entries.is_empty() {
        String::new()
    } else {
        format!("<table:database-ranges>{entries}</table:database-ranges>")
    }
}

fn parse_odf_sheet_and_range(raw: &str) -> Option<(String, String)> {
    let mut first = String::new();
    let mut quoted = false;
    for ch in raw.trim().chars() {
        match ch {
            '\'' => {
                quoted = !quoted;
                first.push(ch);
            }
            ':' if !quoted => break,
            ch if ch.is_whitespace() && !quoted => break,
            ch => first.push(ch),
        }
    }
    let mut dot_pos: Option<usize> = None;
    quoted = false;
    for (idx, ch) in first.char_indices() {
        match ch {
            '\'' => quoted = !quoted,
            '.' if !quoted => {
                dot_pos = Some(idx);
                break;
            }
            _ => {}
        }
    }
    let dot = dot_pos?;
    let sheet_raw = first[..dot].trim().strip_prefix('$').unwrap_or(first[..dot].trim());
    let sheet_name = if let Some(inner) = sheet_raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        inner.replace("''", "'")
    } else {
        sheet_raw.to_string()
    };
    let local_range = ods_range_to_ours(raw);
    crate::address::parse_range(&local_range)?;
    (!sheet_name.is_empty()).then_some((sheet_name, local_range))
}

fn collect_filter_conditions(node: &XmlNode, column: &mut Option<u32>, values: &mut Vec<String>) {
    for child in &node.children {
        match child.local_name() {
            "filter-condition" => {
                if column.is_none() {
                    if let Some(col) = child.attr_any_ns("field-number").and_then(|v| v.parse::<u32>().ok()) {
                        *column = Some(col);
                    }
                }
                if let Some(value) = child.attr_any_ns("value") {
                    values.push(value.to_string());
                }
            }
            "filter-or" | "filter-and" => collect_filter_conditions(child, column, values),
            _ => {}
        }
    }
}

pub(super) fn read_ods_database_ranges(root: &XmlNode, workbook: &mut Workbook) {
    let mut ranges = Vec::new();
    root.find_all("database-range", &mut ranges);
    for range_node in ranges {
        let Some(target) = range_node.attr_any_ns("target-range-address") else {
            continue;
        };
        let Some((sheet_name, local_range)) = parse_odf_sheet_and_range(target) else {
            continue;
        };
        let Some(sheet) = workbook.sheets.iter_mut().find(|s| s.name == sheet_name) else {
            continue;
        };
        let mut column = None;
        let mut values = Vec::new();
        if let Some(filter_node) = range_node.child("filter") {
            collect_filter_conditions(filter_node, &mut column, &mut values);
        }
        sheet.filter = Some(FilterState { range: local_range, column: column.unwrap_or(0), values });
    }
}

/// Whether an ODF row or column element is hidden: `collapse` is a hand-hidden
/// one, `filter` one an AutoFilter hid; both show as size 0 in the editor.
fn ods_collapsed(node: &XmlNode) -> bool {
    matches!(node.attr_any_ns("visibility"), Some("collapse" | "filter"))
}

/// `table:display="false"` on a row or column group: the group is folded.
fn ods_group_folded(group: &XmlNode) -> bool {
    group.attr_any_ns("display") == Some("false")
}

/// The rows of a table in document order with whether each is hidden. Rows may
/// sit in `table-header-rows`, `table-rows` and nested `table-row-group`s; a
/// folded group hides every row it holds.
pub(super) fn collect_ods_rows<'a>(node: &'a XmlNode, hidden: bool, out: &mut Vec<(&'a XmlNode, bool)>) {
    for child in &node.children {
        match child.local_name() {
            "table-row" => out.push((child, hidden || ods_collapsed(child))),
            "table-rows" | "table-header-rows" => collect_ods_rows(child, hidden, out),
            "table-row-group" => collect_ods_rows(child, hidden || ods_group_folded(child), out),
            _ => {}
        }
    }
}

/// Runs of hidden columns as (first column, count), from the column elements of
/// a table, which may sit in `table-columns`, `table-header-columns` and groups.
pub(super) fn ods_hidden_column_runs(table: &XmlNode) -> Vec<(u32, u32)> {
    fn walk(node: &XmlNode, hidden: bool, column: &mut u32, runs: &mut Vec<(u32, u32)>) {
        for child in &node.children {
            match child.local_name() {
                "table-column" => {
                    let repeat = child
                        .attr_any_ns("number-columns-repeated")
                        .and_then(|value| value.parse::<u32>().ok())
                        .unwrap_or(1)
                        .max(1);
                    if hidden || ods_collapsed(child) {
                        runs.push((*column, repeat));
                    }
                    *column = column.saturating_add(repeat);
                }
                "table-columns" | "table-header-columns" => walk(child, hidden, column, runs),
                "table-column-group" => walk(child, hidden || ods_group_folded(child), column, runs),
                _ => {}
            }
        }
    }
    let mut runs = Vec::new();
    walk(table, false, &mut 0, &mut runs);
    runs
}

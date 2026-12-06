//! Pivot table materialization.
//!
//! The editor computes pivots live from their definitions; the exporter cannot
//! run that code, so this module implements the same aggregation over the
//! cached cell values and produces the grid the XLSX writer materialises at
//! the pivot's anchor. Keeping the two engines aligned is covered by tests on
//! both sides with the same fixture.
use crate::address::{format, parse, parse_range};
use crate::model::*;

struct Record {
    row: Vec<String>,
    column: Vec<String>,
    values: Vec<CellValue>,
}

fn cell_text(value: &CellValue) -> String {
    match value {
        CellValue::Empty => String::new(),
        CellValue::Text(text) => text.clone(),
        CellValue::Bool(flag) => if *flag { "TRUE" } else { "FALSE" }.into(),
        CellValue::Error(code) => code.clone(),
        CellValue::Number(number) => {
            if number.fract() == 0.0 && number.abs() < 1e15 {
                format!("{}", *number as i64)
            } else {
                format!("{number}")
            }
        }
    }
}

fn numeric(value: &CellValue) -> Option<f64> {
    match value {
        CellValue::Number(number) => Some(*number),
        CellValue::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        CellValue::Text(text) => {
            let cleaned = text.trim().replace(',', ".");
            if cleaned.is_empty() {
                return None;
            }
            cleaned.parse::<f64>().ok().filter(|value| value.is_finite())
        }
        _ => None,
    }
}

/// Numeric-aware, case-insensitive ordering, mirroring the TS `compareScalars`.
fn compare_keys(left: &str, right: &str) -> std::cmp::Ordering {
    let left_number = left.parse::<f64>();
    let right_number = right.parse::<f64>();
    if let (Ok(a), Ok(b)) = (left_number, right_number) {
        return a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal);
    }
    left.to_uppercase().cmp(&right.to_uppercase())
}

use std::collections::BTreeSet;

fn compare_key_slices(left: &[String], right: &[String]) -> std::cmp::Ordering {
    for index in 0..left.len().max(right.len()) {
        let comparison = compare_keys(
            left.get(index).map(String::as_str).unwrap_or(""),
            right.get(index).map(String::as_str).unwrap_or(""),
        );
        if comparison != std::cmp::Ordering::Equal {
            return comparison;
        }
    }
    std::cmp::Ordering::Equal
}

fn distinct_keys(keys: &[Vec<String>]) -> Vec<Vec<String>> {
    let mut seen: Vec<Vec<String>> = Vec::new();
    for key in keys {
        if !seen.iter().any(|existing| existing == key) {
            seen.push(key.clone());
        }
    }
    seen.sort_by(|left, right| compare_key_slices(left, right));
    seen
}

fn aggregate(records: &[&Record], index: usize, aggregation: &str) -> CellValue {
    if aggregation == "count" {
        return CellValue::Number(
            records.iter().filter(|record| !matches!(record.values.get(index), None | Some(CellValue::Empty))).count()
                as f64,
        );
    }
    if aggregation == "countDistinct" {
        let mut unique = BTreeSet::new();
        for record in records {
            if let Some(value) = record.values.get(index) {
                if !matches!(value, CellValue::Empty | CellValue::Error(_)) {
                    let trimmed = cell_text(value).trim().to_string();
                    if !trimmed.is_empty() {
                        unique.insert(trimmed.to_uppercase());
                    }
                }
            }
        }
        return CellValue::Number(unique.len() as f64);
    }
    let numbers: Vec<f64> = records.iter().filter_map(|record| record.values.get(index).and_then(numeric)).collect();
    if numbers.is_empty() {
        return CellValue::Empty;
    }
    let total: f64 = numbers.iter().sum();
    match aggregation {
        "sum" => CellValue::Number(total),
        "average" => CellValue::Number(total / numbers.len() as f64),
        "min" => CellValue::Number(numbers.iter().copied().fold(f64::INFINITY, f64::min)),
        "max" => CellValue::Number(numbers.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
        _ => CellValue::Empty,
    }
}

fn sort_row_keys(row_keys: &mut [Vec<String>], records: &[Record], first_agg: &str, sort_by: Option<&str>) {
    match sort_by {
        Some("label_desc") => row_keys.sort_by(|left, right| compare_key_slices(right, left)),
        Some(mode @ ("value_asc" | "value_desc")) => {
            let desc = mode == "value_desc";
            let score = |key: &[String]| -> Option<f64> {
                let matching: Vec<&Record> = records.iter().filter(|record| record.row == key).collect();
                match aggregate(&matching, 0, first_agg) {
                    CellValue::Number(value) if value.is_finite() => Some(value),
                    _ => None,
                }
            };
            row_keys.sort_by(|left, right| {
                let ordering = match (score(left), score(right)) {
                    (Some(a), Some(b)) => {
                        if desc {
                            b.partial_cmp(&a).unwrap_or(std::cmp::Ordering::Equal)
                        } else {
                            a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
                        }
                    }
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                };
                if ordering == std::cmp::Ordering::Equal {
                    compare_key_slices(left, right)
                } else {
                    ordering
                }
            });
        }
        _ => {}
    }
}

/// The pivot grid as rows of values, or `None` when the definition cannot be
/// read. Layout matches the TypeScript engine: header row(s), body rows with
/// row-field labels aligned one per column, and optional Grand Totals.
pub fn compute(workbook: &Workbook, pivot: &PivotTable) -> Option<Vec<Vec<CellValue>>> {
    let sheet = workbook.sheets.iter().find(|candidate| candidate.name == pivot.source_sheet)?;
    let ((start_row, start_col), (end_row, end_col)) = parse_range(&pivot.source)?;
    if pivot.values.is_empty() || (pivot.rows.is_empty() && pivot.columns.is_empty()) {
        return None;
    }
    let value_at = |row: u32, column: u32| -> CellValue {
        sheet.get(&format(row, column)).map(|cell| cell.value.clone()).unwrap_or(CellValue::Empty)
    };
    let field_text = |row: u32, column: u32| -> String {
        let text = cell_text(&value_at(row, column)).trim().to_string();
        if text.is_empty() {
            "(blank)".to_string()
        } else {
            text
        }
    };

    let fields: Vec<String> = (start_col..=end_col)
        .map(|column| {
            let text = cell_text(&value_at(start_row, column)).trim().to_string();
            if text.is_empty() {
                format!("Column {}", column + 1)
            } else {
                text
            }
        })
        .collect();
    let index_of = |field: &str| fields.iter().position(|candidate| candidate.eq_ignore_ascii_case(field));
    let value_indexes: Vec<Option<usize>> = pivot.values.iter().map(|entry| index_of(&entry.field)).collect();
    let row_indexes: Vec<Option<usize>> = pivot.rows.iter().map(|field| index_of(field)).collect();
    let column_indexes: Vec<Option<usize>> = pivot.columns.iter().map(|field| index_of(field)).collect();
    if value_indexes.iter().chain(row_indexes.iter()).chain(column_indexes.iter()).any(Option::is_none) {
        return None;
    }
    let value_indexes: Vec<usize> = value_indexes.into_iter().flatten().collect();
    let row_indexes: Vec<usize> = row_indexes.into_iter().flatten().collect();
    let column_indexes: Vec<usize> = column_indexes.into_iter().flatten().collect();

    let mut records: Vec<Record> = Vec::new();
    for row in start_row + 1..=end_row {
        let record = Record {
            row: row_indexes.iter().map(|offset| field_text(row, start_col + *offset as u32)).collect(),
            column: column_indexes.iter().map(|offset| field_text(row, start_col + *offset as u32)).collect(),
            values: value_indexes.iter().map(|offset| value_at(row, start_col + *offset as u32)).collect(),
        };
        let blank = record.row.iter().all(|value| value == "(blank)")
            && record.column.iter().all(|value| value == "(blank)")
            && record.values.iter().all(|value| cell_text(value).is_empty());
        if blank {
            continue;
        }
        let keep = pivot.filters.iter().all(|filter| {
            if filter.values.is_empty() {
                return true;
            }
            match index_of(&filter.field) {
                Some(offset) => {
                    let text = field_text(row, start_col + offset as u32);
                    filter.values.iter().any(|value| value.eq_ignore_ascii_case(&text))
                }
                None => true,
            }
        });
        if keep {
            records.push(record);
        }
    }

    let mut row_keys = distinct_keys(&records.iter().map(|record| record.row.clone()).collect::<Vec<_>>());
    if !pivot.rows.is_empty() {
        sort_row_keys(&mut row_keys, &records, &pivot.values[0].aggregation, pivot.sort_by.as_deref());
    }
    let column_keys = if pivot.columns.is_empty() {
        vec![Vec::new()]
    } else {
        distinct_keys(&records.iter().map(|record| record.column.clone()).collect::<Vec<_>>())
    };
    let value_count = pivot.values.len();
    let label_cols = pivot.rows.len().max(1);
    let add_row_totals = pivot.show_row_totals && !pivot.columns.is_empty();
    let add_col_totals = pivot.show_column_totals && !pivot.rows.is_empty();

    let mut grid: Vec<Vec<CellValue>> = Vec::new();
    let mut header: Vec<CellValue> = if pivot.rows.is_empty() {
        vec![CellValue::Text("Pivot".into())]
    } else {
        pivot.rows.iter().cloned().map(CellValue::Text).collect()
    };
    if !pivot.columns.is_empty() {
        for key in &column_keys {
            for _ in 0..value_count {
                header.push(CellValue::Text(key.join(" / ")));
            }
        }
        if add_row_totals {
            for _ in 0..value_count {
                header.push(CellValue::Text("Grand Total".into()));
            }
        }
        grid.push(header);
        if value_count > 1 {
            let mut labels: Vec<CellValue> = vec![CellValue::Empty; label_cols];
            for _ in &column_keys {
                for entry in &pivot.values {
                    labels.push(CellValue::Text(format!("{} ({})", entry.field, entry.aggregation)));
                }
            }
            if add_row_totals {
                for entry in &pivot.values {
                    labels.push(CellValue::Text(format!("{} ({})", entry.field, entry.aggregation)));
                }
            }
            grid.push(labels);
        }
    } else {
        for entry in &pivot.values {
            header.push(CellValue::Text(format!("{} ({})", entry.field, entry.aggregation)));
        }
        grid.push(header);
    }

    let body_start = grid.len();
    for row_key in &row_keys {
        let mut line: Vec<CellValue> = if pivot.rows.is_empty() {
            vec![CellValue::Text("Total".into())]
        } else {
            row_key.iter().cloned().map(CellValue::Text).collect()
        };
        for column_key in &column_keys {
            let matching: Vec<&Record> =
                records.iter().filter(|record| &record.row == row_key && &record.column == column_key).collect();
            for (value_index, entry) in pivot.values.iter().enumerate() {
                line.push(if matching.is_empty() {
                    CellValue::Empty
                } else {
                    aggregate(&matching, value_index, &entry.aggregation)
                });
            }
        }
        if add_row_totals {
            let row_records: Vec<&Record> = records.iter().filter(|record| &record.row == row_key).collect();
            for (value_index, entry) in pivot.values.iter().enumerate() {
                line.push(if row_records.is_empty() {
                    CellValue::Empty
                } else {
                    aggregate(&row_records, value_index, &entry.aggregation)
                });
            }
        }
        grid.push(line);
    }
    if grid.len() <= body_start {
        return None;
    }
    if add_col_totals {
        let mut total_line = vec![CellValue::Text("Grand Total".into())];
        total_line.extend(vec![CellValue::Empty; label_cols - 1]);
        for column_key in &column_keys {
            let col_records: Vec<&Record> = records.iter().filter(|record| &record.column == column_key).collect();
            for (value_index, entry) in pivot.values.iter().enumerate() {
                total_line.push(if col_records.is_empty() {
                    CellValue::Empty
                } else {
                    aggregate(&col_records, value_index, &entry.aggregation)
                });
            }
        }
        if add_row_totals {
            let all_records: Vec<&Record> = records.iter().collect();
            for (value_index, entry) in pivot.values.iter().enumerate() {
                total_line.push(if all_records.is_empty() {
                    CellValue::Empty
                } else {
                    aggregate(&all_records, value_index, &entry.aggregation)
                });
            }
        }
        grid.push(total_line);
    }
    Some(grid)
}

/// `(address, value)` pairs for every non-empty pivot cell, ready to be merged
/// into the worksheet the exporter writes.
pub fn materialize(workbook: &Workbook, sheet: &Sheet) -> Vec<(String, CellValue)> {
    let mut out = Vec::new();
    for pivot in &sheet.pivot_tables {
        let Some(grid) = compute(workbook, pivot) else { continue };
        let Some((anchor_row, anchor_col)) = parse(&pivot.anchor) else { continue };
        for (row_offset, line) in grid.iter().enumerate() {
            for (col_offset, value) in line.iter().enumerate() {
                if matches!(value, CellValue::Empty) {
                    continue;
                }
                out.push((format(anchor_row + row_offset as u32, anchor_col + col_offset as u32), value.clone()));
            }
        }
    }
    out
}

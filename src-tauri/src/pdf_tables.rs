//! PDF table-to-Calc workbook converter (`pdf2doc::TableLayout` -> `officecore::model::Workbook`).

use officecore::model::{Cell, CellStyle, CellValue, Sheet, Workbook};
use pdfcore::pdf2doc::{BlockKind, RecoveredDocument};

/// Parses a single extracted PDF table cell string into a typed Calc `CellValue`
/// with optional numeric/percent/currency display format (supporting Turkish formats).
pub fn parse_cell_scalar(raw: &str) -> (CellValue, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (CellValue::Empty, None);
    }

    // Percentage: "%18", "18,5%", "18.5%"
    if let Some(rest) = trimmed.strip_prefix('%').or_else(|| trimmed.strip_suffix('%')) {
        if let Some(num) = parse_locale_number(rest.trim()) {
            return (CellValue::Number(num / 100.0), Some("0.00%".to_string()));
        }
    }

    // Currency prefixes / suffixes
    let currencies: &[(&str, &str)] = &[
        ("₺", "#,##0.00 \"₺\""),
        ("TL", "#,##0.00 \"TL\""),
        ("TRY", "#,##0.00 \"TRY\""),
        ("€", "#,##0.00 \"€\""),
        ("$", "\"$\"#,##0.00"),
        ("£", "\"£\"#,##0.00"),
    ];
    for &(sym, fmt) in currencies {
        let stripped = trimmed.strip_prefix(sym).or_else(|| trimmed.strip_suffix(sym));
        if let Some(rest) = stripped {
            if let Some(num) = parse_locale_number(rest.trim()) {
                return (CellValue::Number(num), Some(fmt.to_string()));
            }
        }
    }

    if let Some(num) = parse_locale_number(trimmed) {
        let fmt = if trimmed.contains(',') || trimmed.contains('.') { Some("#,##0.00".to_string()) } else { None };
        return (CellValue::Number(num), fmt);
    }

    (CellValue::Text(trimmed.to_string()), None)
}

fn parse_locale_number(s: &str) -> Option<f64> {
    if s.is_empty() {
        return None;
    }
    let cleaned = s.replace(' ', "");
    if !cleaned.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+')) {
        return None;
    }
    if !cleaned.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let normalized = match (cleaned.rfind('.'), cleaned.rfind(',')) {
        (Some(dot), Some(comma)) => {
            if comma > dot {
                // Turkish / European: 1.234,56
                cleaned.replace('.', "").replace(',', ".")
            } else {
                // US: 1,234.56
                cleaned.replace(',', "")
            }
        }
        (None, Some(_)) => {
            // Single comma decimal: 1234,56 (or repeated thousands 1,234,567)
            let commas = cleaned.matches(',').count();
            if commas == 1 {
                let parts: Vec<&str> = cleaned.split(',').collect();
                if parts.len() == 2 && parts[1].len() == 3 && parts[0].len() <= 3 && !parts[0].starts_with('-') {
                    cleaned.replace(',', "")
                } else {
                    cleaned.replace(',', ".")
                }
            } else {
                cleaned.replace(',', "")
            }
        }
        (Some(_), None) => {
            // Multiple dots => thousands separators (1.234.567)
            if cleaned.matches('.').count() > 1 {
                cleaned.replace('.', "")
            } else {
                // Keep standard float parse for a single dot unless multiple dots confirm thousands grouping.
                cleaned
            }
        }
        (None, None) => cleaned,
    };
    normalized.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn column_letter(mut col: usize) -> String {
    let mut chars = Vec::new();
    loop {
        chars.push((b'A' + (col % 26) as u8) as char);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    chars.into_iter().rev().collect()
}

fn excel_sheet_name(page: u32, table_idx: usize) -> String {
    let name = format!("P{page}_Table{table_idx}");
    name.chars().take(31).collect()
}

/// Converts every recovered PDF table into its own Calc worksheet (falling back
/// to a single `"PDF Text"` sheet when no tables were detected). Returns `(workbook, table_count)`.
pub fn pdf_layout_to_workbook(title: &str, recovered: &RecoveredDocument) -> (Workbook, usize) {
    let mut wb = Workbook::new_blank(title);
    wb.sheets.clear();
    let mut table_count = 0usize;

    for page in &recovered.pages {
        let mut page_table_idx = 0usize;
        for block in &page.blocks {
            if let BlockKind::Table(table) = &block.kind {
                if table.rows.is_empty() {
                    continue;
                }
                page_table_idx += 1;
                table_count += 1;
                let mut sheet = Sheet::new(&excel_sheet_name(page.page, page_table_idx));
                let mut max_cols = 0usize;
                let mut col_widths: std::collections::BTreeMap<usize, f64> = std::collections::BTreeMap::new();

                for (r_idx, row) in table.rows.iter().enumerate() {
                    max_cols = max_cols.max(row.len());
                    for (c_idx, cell_layout) in row.iter().enumerate() {
                        let raw_text: String = cell_layout.spans.iter().map(|s| s.text.as_str()).collect();
                        let (value, num_fmt) = if r_idx == 0 {
                            (CellValue::Text(raw_text.trim().to_string()), None)
                        } else {
                            parse_cell_scalar(&raw_text)
                        };
                        let mut style = CellStyle::default();
                        if r_idx == 0 {
                            style.bold = true;
                            style.fill = Some("#f1f5f9".to_string());
                        }
                        if let Some(fmt) = num_fmt {
                            style.number_format = fmt;
                        }
                        let addr = format!("{}{}", column_letter(c_idx), r_idx + 1);
                        let char_len = raw_text.trim().chars().count().min(48) as f64;
                        let entry = col_widths.entry(c_idx).or_insert(64.0);
                        *entry = entry.max(char_len * 7.2 + 16.0);
                        sheet.cells.insert(addr, Cell { value, style, ..Default::default() });
                    }
                }
                sheet.row_count = table.rows.len().max(1) as u32;
                sheet.col_count = max_cols.max(1) as u32;
                sheet.col_widths = col_widths.into_iter().map(|(k, v)| (k as u32, v)).collect();
                wb.sheets.push(sheet);
            }
        }
    }

    if table_count == 0 {
        let mut sheet = Sheet::new("PDF Text");
        let mut row = 1usize;
        for page in &recovered.pages {
            for block in &page.blocks {
                let text: String = block.spans.iter().map(|s| s.text.as_str()).collect();
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    continue;
                }
                sheet.cells.insert(
                    format!("A{row}"),
                    Cell { value: CellValue::Text(trimmed.to_string()), ..Default::default() },
                );
                row += 1;
            }
        }
        sheet.row_count = row.saturating_sub(1).max(1) as u32;
        sheet.col_count = 1;
        wb.sheets.push(sheet);
    }

    (wb, table_count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfcore::pdf2doc::{LayoutBlock, LayoutPage, Span, TableCellLayout, TableLayout};

    #[test]
    fn parse_cell_scalar_handles_turkish_numbers_currency_and_percent() {
        let (v1, f1) = parse_cell_scalar("1.234,56 ₺");
        assert!(matches!(v1, CellValue::Number(n) if (n - 1234.56).abs() < 1e-6));
        assert_eq!(f1.as_deref(), Some("#,##0.00 \"₺\""));

        let (v2, f2) = parse_cell_scalar("%18,5");
        assert!(matches!(v2, CellValue::Number(n) if (n - 0.185).abs() < 1e-6));
        assert_eq!(f2.as_deref(), Some("0.00%"));

        let (v3, f3) = parse_cell_scalar("12,345.67");
        assert!(matches!(v3, CellValue::Number(n) if (n - 12345.67).abs() < 1e-6));
        assert_eq!(f3.as_deref(), Some("#,##0.00"));

        let (v4, f4) = parse_cell_scalar("Danışmanlık Hizmeti");
        assert!(matches!(v4, CellValue::Text(ref s) if s == "Danışmanlık Hizmeti"));
        assert!(f4.is_none());
    }

    #[test]
    fn pdf_layout_to_workbook_extracts_typed_tables_and_round_trips_xlsx() {
        let cell = |text: &str, x: f64| TableCellLayout {
            x,
            spans: vec![Span { text: text.into(), bold: false, italic: false }],
        };
        let recovered = RecoveredDocument {
            pages: vec![LayoutPage {
                page: 1,
                width: 595.0,
                height: 842.0,
                blocks: vec![LayoutBlock {
                    kind: BlockKind::Table(TableLayout {
                        rows: vec![
                            vec![cell("Kalem", 40.0), cell("Tutar", 240.0), cell("KDV", 380.0)],
                            vec![cell("Yazılım", 40.0), cell("1.500,00 TL", 240.0), cell("20%", 380.0)],
                        ],
                    }),
                    spans: vec![],
                    size: 11.0,
                }],
            }],
            source: pdfcore::pdf2doc::TextSource::ContentStream,
        };

        let (wb, count) = pdf_layout_to_workbook("Fatura", &recovered);
        assert_eq!(count, 1);
        assert_eq!(wb.sheets.len(), 1);
        assert_eq!(wb.sheets[0].name, "P1_Table1");
        assert!(wb.sheets[0].cells["A1"].style.bold);
        assert!(matches!(wb.sheets[0].cells["B2"].value, CellValue::Number(n) if (n - 1500.0).abs() < 1e-6));

        let tmp = std::env::temp_dir().join(format!(
            "omnioffice-pdf-table-{}.xlsx",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        officecore::xlsx::write_xlsx_file(&tmp, &wb).expect("write xlsx");
        let bytes = std::fs::read(&tmp).expect("read xlsx bytes");
        let _ = std::fs::remove_file(&tmp);
        let parsed = officecore::xlsx::read_workbook_bytes(&bytes).expect("parse xlsx").workbook;
        assert_eq!(parsed.sheets[0].name, "P1_Table1");
        assert!(matches!(parsed.sheets[0].cells["B2"].value, CellValue::Number(n) if (n - 1500.0).abs() < 1e-6));
    }
}

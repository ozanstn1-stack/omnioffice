use officecore::address::format;
use officecore::model::*;
use officecore::pivot::{compute, materialize};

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

fn data_workbook() -> Workbook {
    let mut workbook = Workbook::default();
    workbook.sheets[0].name = "Data".into();
    let sheet = &mut workbook.sheets[0];
    let rows = [
        ["Department", "Year", "Sales", "Region"],
        ["Hardware", "2025", "100", "North"],
        ["Hardware", "2025", "150", "South"],
        ["Software", "2025", "200", "North"],
        ["Hardware", "2026", "50", "North"],
        ["Software", "2026", "300", "South"],
    ];
    for (row, line) in rows.iter().enumerate() {
        for (column, value) in line.iter().enumerate() {
            let numeric = value.parse::<f64>().is_ok();
            sheet.set(
                &format(row as u32, column as u32),
                Cell {
                    value: if numeric {
                        CellValue::Number(value.parse().unwrap())
                    } else {
                        CellValue::Text((*value).into())
                    },
                    ..Default::default()
                },
            );
        }
    }
    workbook
}

fn pivot(overrides: impl FnOnce(&mut PivotTable)) -> PivotTable {
    let mut pivot = PivotTable {
        id: "p1".into(),
        name: "Pivot".into(),
        source_sheet: "Data".into(),
        source: "A1:D6".into(),
        rows: vec!["Department".into()],
        columns: vec!["Year".into()],
        values: vec![PivotValueField { field: "Sales".into(), aggregation: "sum".into() }],
        filters: vec![],
        anchor: "F1".into(),
        ..Default::default()
    };
    overrides(&mut pivot);
    pivot
}

fn text_grid(grid: &[Vec<CellValue>]) -> Vec<Vec<String>> {
    grid.iter().map(|row| row.iter().map(cell_text).collect()).collect()
}

#[test]
fn groups_rows_and_columns_like_the_editor() {
    let workbook = data_workbook();
    let grid = compute(&workbook, &pivot(|_| {})).unwrap();
    assert_eq!(
        text_grid(&grid),
        vec![vec!["Department", "2025", "2026"], vec!["Hardware", "250", "50"], vec!["Software", "200", "300"]]
    );
}

#[test]
fn applies_filters_and_aggregations() {
    let workbook = data_workbook();
    let filtered = compute(
        &workbook,
        &pivot(|pivot| {
            pivot.filters = vec![PivotFilter { field: "Region".into(), values: vec!["North".into()] }];
        }),
    )
    .unwrap();
    assert_eq!(
        text_grid(&filtered),
        vec![vec!["Department", "2025", "2026"], vec!["Hardware", "100", "50"], vec!["Software", "200", ""]]
    );
    let counted = compute(
        &workbook,
        &pivot(|pivot| {
            pivot.columns = vec![];
            pivot.values = vec![PivotValueField { field: "Sales".into(), aggregation: "count".into() }];
        }),
    )
    .unwrap();
    assert_eq!(
        text_grid(&counted),
        vec![vec!["Department", "Sales (count)"], vec!["Hardware", "3"], vec!["Software", "2"]]
    );
}

#[test]
fn materializes_cells_at_the_anchor() {
    let workbook = data_workbook();
    let sheet = workbook.sheets[0].clone();
    let sheet = Sheet { pivot_tables: vec![pivot(|_| {})], ..sheet };
    let cells = materialize(&workbook, &sheet);
    assert!(cells.contains(&("F1".to_string(), CellValue::Text("Department".into()))));
    assert!(cells.contains(&("G2".to_string(), CellValue::Number(250.0))));
    assert!(cells.contains(&("H3".to_string(), CellValue::Number(300.0))));
    assert_eq!(cells.len(), 9);
}

#[test]
fn rejects_unreadable_definitions() {
    let workbook = data_workbook();
    assert!(compute(&workbook, &pivot(|pivot| pivot.values.clear())).is_none());
    assert!(compute(
        &workbook,
        &pivot(|pivot| {
            pivot.rows.clear();
            pivot.columns.clear();
        })
    )
    .is_none());
    assert!(compute(&workbook, &pivot(|pivot| pivot.source = "nonsense".into())).is_none());
}

#[test]
fn aligns_multi_row_and_column_only_pivots() {
    let workbook = data_workbook();
    let multi = compute(
        &workbook,
        &pivot(|p| {
            p.rows = vec!["Department".into(), "Region".into()];
            p.columns = vec!["Year".into()];
        }),
    )
    .unwrap();
    assert_eq!(
        text_grid(&multi),
        vec![
            vec!["Department", "Region", "2025", "2026"],
            vec!["Hardware", "North", "100", "50"],
            vec!["Hardware", "South", "150", ""],
            vec!["Software", "North", "200", ""],
            vec!["Software", "South", "", "300"],
        ]
    );

    let col_only = compute(
        &workbook,
        &pivot(|p| {
            p.rows = vec![];
            p.columns = vec!["Year".into()];
        }),
    )
    .unwrap();
    assert_eq!(text_grid(&col_only), vec![vec!["Pivot", "2025", "2026"], vec!["Total", "450", "350"]]);
}

#[test]
fn computes_count_distinct_grand_totals_and_sorting() {
    let workbook = data_workbook();
    let distinct = compute(
        &workbook,
        &pivot(|p| {
            p.columns = vec![];
            p.values = vec![PivotValueField { field: "Year".into(), aggregation: "countDistinct".into() }];
        }),
    )
    .unwrap();
    assert_eq!(
        text_grid(&distinct),
        vec![vec!["Department", "Year (countDistinct)"], vec!["Hardware", "2"], vec!["Software", "2"]]
    );

    let totals = compute(
        &workbook,
        &pivot(|p| {
            p.values = vec![PivotValueField { field: "Sales".into(), aggregation: "average".into() }];
            p.show_row_totals = true;
            p.show_column_totals = true;
            p.sort_by = Some("value_desc".into());
        }),
    )
    .unwrap();
    // Software avg = (200+300)/2 = 250; Hardware avg = (100+150+50)/3 = 100 -> Software first.
    // Grand Total col 2025 avg = (100+150+200)/3 = 150, 2026 avg = (50+300)/2 = 175, overall avg = 800/5 = 160.
    assert_eq!(
        text_grid(&totals),
        vec![
            vec!["Department", "2025", "2026", "Grand Total"],
            vec!["Software", "200", "300", "250"],
            vec!["Hardware", "125", "50", "100"],
            vec!["Grand Total", "150", "175", "160"],
        ]
    );

    let desc_labels = compute(
        &workbook,
        &pivot(|p| {
            p.columns = vec![];
            p.sort_by = Some("label_desc".into());
        }),
    )
    .unwrap();
    assert_eq!(
        text_grid(&desc_labels),
        vec![vec!["Department", "Sales (sum)"], vec!["Software", "500"], vec!["Hardware", "300"]]
    );
}

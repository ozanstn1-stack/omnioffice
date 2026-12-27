//! Unit tests for PDF layout recovery (`pdf2doc`).

use super::*;

/// A fragment whose width follows Helvetica's metrics, like a real word.
fn word(text: &str, x: f64, y: f64, size: f64) -> TextFragment {
    let width = crate::numbering::helvetica_text_width(text, size);
    TextFragment { text: text.into(), x, width, y, size, bold: false, italic: false }
}

fn bold(mut fragment: TextFragment) -> TextFragment {
    fragment.bold = true;
    fragment
}

/// One fragment per word of `text`, laid out from `x` on baseline `y`.
fn line(text: &str, x: f64, y: f64, size: f64) -> Vec<TextFragment> {
    let space = crate::numbering::helvetica_text_width(" ", size);
    let mut cursor = x;
    text.split(' ')
        .map(|part| {
            let fragment = word(part, cursor, y, size);
            cursor += fragment.width + space;
            fragment
        })
        .collect()
}

fn page(number: u32, lines: Vec<Vec<TextFragment>>) -> PageText {
    PageText { page: number, width: 595.0, height: 842.0, fragments: lines.into_iter().flatten().collect() }
}

fn texts(page: &LayoutPage) -> Vec<String> {
    page.blocks.iter().map(LayoutBlock::text).collect()
}

const BODY: [&str; 6] = [
    "Field teams measured the water level at every station along the river during",
    "the spring survey and compared the readings with the records of the previous",
    "year, which showed a steady rise.",
    "The second paragraph starts after a larger gap and explains how the sensors",
    "were calibrated before each run.",
    "Short closing line.",
];

#[test]
fn merges_wrapped_lines_and_splits_on_spacing_and_short_lines() {
    let pages = vec![page(
        1,
        vec![
            line(BODY[0], 72.0, 700.0, 11.0),
            line(BODY[1], 72.0, 686.0, 11.0),
            line(BODY[2], 72.0, 672.0, 11.0),
            line(BODY[3], 72.0, 648.0, 11.0),
            line(BODY[4], 72.0, 634.0, 11.0),
            line(BODY[5], 72.0, 620.0, 11.0),
        ],
    )];
    let recovered = recover_pages(&pages);
    let blocks = texts(&recovered[0]);
    assert_eq!(blocks.len(), 3, "{blocks:#?}");
    assert_eq!(blocks[0], format!("{} {} {}", BODY[0], BODY[1], BODY[2]));
    assert_eq!(blocks[1], format!("{} {}", BODY[3], BODY[4]));
    assert_eq!(blocks[2], BODY[5]);
    assert!(recovered[0].blocks.iter().all(|block| block.kind == BlockKind::Paragraph));
}

#[test]
fn a_first_line_indent_starts_a_paragraph() {
    let pages = vec![page(
        1,
        vec![
            line(BODY[0], 90.0, 700.0, 11.0),
            line(BODY[1], 72.0, 686.0, 11.0),
            line(BODY[0], 90.0, 672.0, 11.0),
            line(BODY[1], 72.0, 658.0, 11.0),
        ],
    )];
    let blocks = texts(&recover_pages(&pages)[0]);
    assert_eq!(blocks.len(), 2, "{blocks:#?}");
}

#[test]
fn joins_hyphenated_line_ends_only_before_lowercase() {
    let pages = vec![page(
        1,
        vec![
            line("This sentence is long enough to wrap and ends with an exam-", 72.0, 700.0, 11.0),
            line("ple that continues here, followed by a long tail of Anglo-", 72.0, 686.0, 11.0),
            line("Saxon words.", 72.0, 672.0, 11.0),
        ],
    )];
    let blocks = texts(&recover_pages(&pages)[0]);
    assert_eq!(blocks.len(), 1, "{blocks:#?}");
    assert!(blocks[0].contains(" example that"), "{}", blocks[0]);
    assert!(blocks[0].contains("Anglo-Saxon words."), "{}", blocks[0]);
}

#[test]
fn larger_lines_become_headings_ranked_by_size() {
    let pages = vec![
        page(
            1,
            vec![
                line("Annual Report", 72.0, 760.0, 24.0),
                line("Overview", 72.0, 720.0, 16.0),
                line(BODY[0], 72.0, 700.0, 11.0),
                line(BODY[2], 72.0, 686.0, 11.0),
            ],
        ),
        page(
            2,
            vec![
                line("Details", 72.0, 760.0, 16.0),
                vec![bold(word("Method", 72.0, 740.0, 11.0))],
                line(BODY[3], 72.0, 724.0, 11.0),
                line(BODY[4], 72.0, 710.0, 11.0),
            ],
        ),
    ];
    let recovered = recover_pages(&pages);
    let kinds: Vec<&BlockKind> =
        recovered.iter().flat_map(|page| page.blocks.iter().map(|block| &block.kind)).collect();
    assert_eq!(
        kinds,
        vec![
            &BlockKind::Heading(1),
            &BlockKind::Heading(2),
            &BlockKind::Paragraph,
            &BlockKind::Heading(2),
            &BlockKind::Heading(3),
            &BlockKind::Paragraph,
        ]
    );
    assert_eq!(recovered[1].blocks[1].text(), "Method");
    assert!(recovered[1].blocks[1].spans[0].bold);
}

#[test]
fn detects_bullets_and_numbered_items_and_strips_markers() {
    let pages = vec![page(
        1,
        vec![
            line("Before the list comes a sentence that introduces it:", 72.0, 700.0, 11.0),
            line("• First point", 72.0, 686.0, 11.0),
            line("• Second point that is long enough to wrap onto a second line in", 72.0, 672.0, 11.0),
            line("the column", 82.0, 658.0, 11.0),
            line("1. Collect samples", 72.0, 634.0, 11.0),
            line("2. Label them", 72.0, 620.0, 11.0),
            line("a) by site", 90.0, 606.0, 11.0),
            line("b) by date", 90.0, 592.0, 11.0),
            line("3. Ship them", 72.0, 578.0, 11.0),
        ],
    )];
    let recovered = recover_pages(&pages);
    let blocks = &recovered[0].blocks;
    assert_eq!(
        texts(&recovered[0])[1..],
        [
            "First point",
            "Second point that is long enough to wrap onto a second line in the column",
            "Collect samples",
            "Label them",
            "by site",
            "by date",
            "Ship them"
        ]
    );
    let item = |index: usize| match &blocks[index].kind {
        BlockKind::ListItem(item) => item.clone(),
        other => panic!("block {index} is {other:?}"),
    };
    assert_eq!(item(1).kind, ListKind::Bullet);
    assert_eq!(item(2).kind, ListKind::Bullet);
    assert_eq!((item(3).kind, item(3).level, item(3).start), (ListKind::Numbered(NumberStyle::Decimal), 0, 1));
    assert_eq!((item(4).start, item(4).marker.as_str()), (1, "2."));
    assert_eq!((item(5).kind, item(5).level), (ListKind::Numbered(NumberStyle::LowerAlpha), 1));
    assert_eq!(item(6).marker, "b)");
    assert_eq!((item(7).level, item(7).start), (0, 1));
}

#[test]
fn markers_need_a_space_and_dashes_need_a_paragraph_boundary() {
    assert!(parse_marker("1.5 million people").is_none());
    assert!(parse_marker("2024. The year").is_none());
    assert!(parse_marker("e.g. this").is_none());
    assert!(parse_marker("A. Smith wrote").is_none());
    assert!(parse_marker("-5 degrees").is_none());
    assert!(parse_marker("mix. it").is_none());
    assert_eq!(
        parse_marker("(iv) fourth").map(|marker| marker.kind),
        Some(MarkerKind::Number { style: NumberStyle::LowerRoman, value: 4, roman: None })
    );
    assert_eq!(parse_marker("•item").map(|marker| marker.len), Some(1));
    assert_eq!(parse_marker("\u{f0b7}\titem").map(|marker| marker.text), Some("•".to_string()));

    // "– and" opening a wrapped line is an en dash in the sentence.
    let pages = vec![page(
        1,
        vec![
            line("The survey covered every station on the river from the source to the", 72.0, 700.0, 11.0),
            line("– and this matters – the delta, where readings were taken twice a day.", 72.0, 686.0, 11.0),
        ],
    )];
    let recovered = recover_pages(&pages);
    assert_eq!(recovered[0].blocks.len(), 1);
    assert_eq!(recovered[0].blocks[0].kind, BlockKind::Paragraph);
}

#[test]
fn roman_numerals_and_letters_are_told_apart_by_context() {
    let numerals = vec![page(
        1,
        vec![
            line("i. one", 72.0, 700.0, 11.0),
            line("ii. two", 72.0, 686.0, 11.0),
            line("iii. three", 72.0, 672.0, 11.0),
        ],
    )];
    let recovered = recover_pages(&numerals);
    assert!(recovered[0].blocks.iter().all(|block| matches!(&block.kind, BlockKind::ListItem(item) if item.kind == ListKind::Numbered(NumberStyle::LowerRoman))));
    let letters = vec![page(1, vec![line("h) eighth", 72.0, 700.0, 11.0), line("i) ninth", 72.0, 686.0, 11.0)])];
    let recovered = recover_pages(&letters);
    assert!(
        matches!(&recovered[0].blocks[1].kind, BlockKind::ListItem(item) if item.kind == ListKind::Numbered(NumberStyle::LowerAlpha))
    );
}

#[test]
fn reads_the_left_column_before_the_right() {
    let left = [
        "Left column text starts the",
        "article and runs down the",
        "page in narrow lines that",
        "fill the column width well",
        "until this sentence ends.",
    ];
    let right = [
        "Right column text continues",
        "with its own paragraph that",
        "also runs in narrow lines to",
        "the bottom of the page where",
        "the right column ends too.",
    ];
    let mut lines = vec![line("Two Column Article", 72.0, 760.0, 20.0)];
    for (row, (l, r)) in left.iter().zip(right.iter()).enumerate() {
        let y = 720.0 - row as f64 * 13.0;
        lines.push(line(l, 72.0, y, 10.0));
        lines.push(line(r, 320.0, y, 10.0));
    }
    let recovered = recover_pages(&[page(1, lines)]);
    let blocks = texts(&recovered[0]);
    assert_eq!(blocks.len(), 3, "{blocks:#?}");
    assert_eq!(blocks[0], "Two Column Article");
    assert_eq!(blocks[1], left.join(" "));
    assert_eq!(blocks[2], right.join(" "));
}

#[test]
fn a_sentence_carries_over_from_the_left_column_to_the_right() {
    let left = [
        "Earlier text opens the left",
        "column.",
        "The first column holds",
        "a sentence that does not",
        "end at the foot of the",
        "column but carries on to",
        "the top of the next one",
    ];
    let right = [
        "and finishes there.",
        "Another paragraph then",
        "runs down the column in",
        "lines of similar width to",
        "the lines on the left.",
        "A closing line follows",
        "and then the page ends.",
    ];
    let (left, right) = (&left[..], &right[..]);
    let mut lines = Vec::new();
    for (row, (l, r)) in left.iter().zip(right.iter()).enumerate() {
        let y = 720.0 - row as f64 * 13.0;
        lines.push(line(l, 72.0, y, 10.0));
        lines.push(line(r, 320.0, y, 10.0));
    }
    let blocks = texts(&recover_pages(&[page(1, lines)])[0]);
    assert_eq!(blocks[1], format!("{} {}", left[2..].join(" "), "and finishes there."), "{blocks:#?}");
}

#[test]
fn a_label_value_table_is_not_read_as_columns() {
    let mut lines = Vec::new();
    for row in 0..8 {
        let y = 720.0 - row as f64 * 14.0;
        lines.push(line("Label", 72.0, y, 10.0));
        lines.push(line("A value that is long enough to fill the right side", 320.0, y, 10.0));
    }
    let page_lines = build_lines(&page(1, lines).fragments);
    assert!(find_gutter(&page_lines).is_none());
}

#[test]
fn drops_running_headers_footers_and_page_numbers() {
    let pages: Vec<PageText> = (1..=3)
        .map(|number| {
            page(
                number,
                vec![
                    line("ACME Quarterly Review", 72.0, 805.0, 9.0),
                    line(BODY[0], 72.0, 700.0, 11.0),
                    line(BODY[2], 72.0, 686.0, 11.0),
                    line(&format!("Confidential draft {number}"), 72.0, 50.0, 9.0),
                    line(&format!("- {number} -"), 290.0, 30.0, 9.0),
                ],
            )
        })
        .collect();
    for page in recover_pages(&pages) {
        assert_eq!(texts(&page), vec![format!("{} {}", BODY[0], BODY[2])]);
    }
}

#[test]
fn keeps_a_number_that_is_part_of_the_body() {
    let pages = vec![page(
        1,
        vec![
            line(BODY[0], 72.0, 700.0, 11.0),
            line(BODY[2], 72.0, 686.0, 11.0),
            line("Total", 72.0, 120.0, 11.0),
            line("42", 72.0, 106.0, 11.0),
        ],
    )];
    assert!(texts(&recover_pages(&pages)[0]).iter().any(|text| text.contains("42")));
}

#[test]
fn keeps_bold_and_italic_runs() {
    let mut first = line("plain words then", 72.0, 700.0, 11.0);
    let mut emphasis = word("bold", 72.0 + 90.0, 700.0, 11.0);
    emphasis.bold = true;
    let mut slanted = word("slanted", 72.0 + 120.0, 700.0, 11.0);
    slanted.italic = true;
    first.push(emphasis);
    first.push(slanted);
    let recovered = recover_pages(&[page(1, vec![first])]);
    let spans = &recovered[0].blocks[0].spans;
    assert_eq!(spans.len(), 3, "{spans:#?}");
    assert_eq!((spans[1].text.trim(), spans[1].bold), ("bold", true));
    assert_eq!((spans[2].text.as_str(), spans[2].italic), ("slanted", true));
}

#[test]
fn font_names_carry_the_style() {
    assert_eq!(font_style("ABCDEF+Arial-BoldMT"), (true, false));
    assert_eq!(font_style("Helvetica-BoldOblique"), (true, true));
    assert_eq!(font_style("TimesNewRomanPS-ItalicMT"), (false, true));
    assert_eq!(font_style("MinionPro-It"), (false, true));
    assert_eq!(font_style("CMBX10"), (true, false));
    assert_eq!(font_style("Helvetica"), (false, false));
}

/// A table row: the words of a left and a right cell on one baseline.
fn row(left: &str, x: f64, right: &str, rx: f64, y: f64, bold_left: bool) -> Vec<TextFragment> {
    let mut fragments: Vec<TextFragment> = line(left, x, y, 11.0);
    if bold_left {
        fragments = fragments.into_iter().map(bold).collect();
    }
    fragments.extend(line(right, rx, y, 11.0));
    fragments
}

#[test]
fn recovers_a_two_column_table_from_aligned_rows() {
    let pages = vec![page(
        1,
        vec![
            row("Station", 72.0, "Flow rate", 300.0, 700.0, true),
            row("North bridge", 72.0, "12", 300.0, 686.0, false),
            row("Old mill", 72.0, "9", 300.0, 672.0, false),
        ],
    )];
    let recovered = recover_pages(&pages);
    assert_eq!(recovered[0].blocks.len(), 1, "{:#?}", recovered[0].blocks);
    let BlockKind::Table(table) = &recovered[0].blocks[0].kind else {
        panic!("a table block, got {:?}", recovered[0].blocks[0].kind);
    };
    assert_eq!(table.rows.len(), 3);
    let cell = |row: usize, column: usize| {
        table.rows[row][column].spans.iter().map(|span| span.text.as_str()).collect::<String>()
    };
    assert_eq!(cell(0, 0), "Station");
    assert_eq!(cell(0, 1), "Flow rate");
    assert_eq!(cell(1, 0), "North bridge");
    assert_eq!(cell(1, 1), "12");
    assert_eq!(cell(2, 0), "Old mill");
    assert_eq!(cell(2, 1), "9");
    assert!(table.rows[0][0].spans.iter().all(|span| span.bold));
    assert!(!table.rows[1][0].spans.iter().any(|span| span.bold));
}

#[test]
fn doubled_spaces_in_prose_do_not_make_a_table() {
    let pages = vec![page(
        1,
        vec![
            line("The gauges were read twice a day and the readings were", 72.0, 700.0, 11.0),
            line("checked against a reference stick  before every run at noon", 72.0, 686.0, 11.0),
        ],
    )];
    let recovered = recover_pages(&pages);
    assert!(recovered[0].blocks.iter().all(|block| block.kind == BlockKind::Paragraph), "{:#?}", recovered[0].blocks);
}

#[test]
fn rows_whose_cells_do_not_line_up_stay_prose() {
    let pages = vec![page(
        1,
        vec![
            row("Alpha", 72.0, "first value", 300.0, 700.0, false),
            row("Beta", 140.0, "second value", 360.0, 686.0, false),
        ],
    )];
    let recovered = recover_pages(&pages);
    assert!(recovered[0].blocks.iter().all(|block| block.kind == BlockKind::Paragraph), "{:#?}", recovered[0].blocks);
}

#[test]
fn page_numbers_in_common_forms() {
    for text in ["7", "- 7 -", "Page 7", "page 7 of 12", "7 / 12", "vii", "Sayfa 3"] {
        assert!(is_page_number(text), "{text}");
    }
    for text in ["Chapter 7", "7 apples", "Total 42 units"] {
        assert!(!is_page_number(text), "{text}");
    }
}

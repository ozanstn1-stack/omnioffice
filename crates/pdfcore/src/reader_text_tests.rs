use super::*;

fn glyph(ch: char, left: f64, top: f64, right: f64, bottom: f64, has_box: bool) -> MappedChar {
    MappedChar { ch, left, top, right, bottom, has_box, font_size_pt: bottom - top, invisible: false, generated: false }
}

fn run(text: &str, x: f64, y: f64) -> TextRunInfo {
    TextRunInfo {
        page: 1,
        index: 0,
        text: text.into(),
        font: None,
        font_size_pt: 12.0,
        x,
        y,
        width_pt: 60.0,
        render_mode: 0,
        editable: false,
        note: None,
    }
}

#[test]
fn groups_chars_spaces_lines_and_columns() {
    let mut chars: Vec<MappedChar> = (0..3)
        .zip("Abc".chars())
        .map(|(i, ch)| glyph(ch, 50.0 + i as f64 * 7.0, 100.0, 56.0 + i as f64 * 7.0, 112.0, true))
        .collect();
    chars.extend([
        glyph(' ', 72.0, 100.0, 75.0, 112.0, true),
        glyph('D', 76.0, 100.0, 84.0, 112.0, true),
        glyph('X', 300.0, 100.0, 308.0, 112.0, true),
        glyph('\n', 0.0, 0.0, 0.0, 0.0, false),
        glyph('Y', 50.0, 124.0, 58.0, 136.0, true),
    ]);
    let runs = group_chars_into_runs(1, 800.0, &chars);
    assert_eq!(runs.iter().map(|item| item.text.as_str()).collect::<Vec<_>>(), vec!["Abc D", "X", "Y"]);
    assert!((runs[0].x - 50.0).abs() < 1e-6 && (runs[0].width_pt - 34.0).abs() < 1e-6);
    assert!((runs[0].y - (800.0 - 112.0)).abs() < 1e-6);
}

#[test]
fn preserves_turkish_combining_marks_and_ligature_overlaps() {
    let chars = vec![
        glyph('f', 40.0, 50.0, 46.0, 62.0, true),
        glyph('i', 44.0, 50.0, 49.0, 62.0, true),
        glyph(' ', 49.0, 50.0, 52.0, 62.0, true),
        glyph('g', 53.0, 50.0, 60.0, 62.0, true),
        glyph('\u{0306}', 0.0, 0.0, 0.0, 0.0, false),
        glyph('ü', 60.0, 50.0, 67.0, 62.0, true),
    ];
    assert_eq!(group_chars_into_runs(1, 800.0, &chars)[0].text, "fi g\u{0306}ü");
}

#[test]
fn filters_bad_codepoints_and_deduplicates_fake_bold() {
    assert!(usable_char(0).is_none() && usable_char(0xFFFD).is_none() && usable_char(7).is_none());
    assert_eq!(usable_char('ş' as u32), Some('ş'));
    assert_eq!(dedup_adjacent_and_reindex(vec![run("Başlık", 50.0, 700.0), run("Başlık", 50.3, 700.0)]).len(), 1);
}

#[test]
fn reorders_scrambled_streams_but_keeps_two_column_flow() {
    let scrambled = order_page_runs(800.0, vec![run("bottom", 50.0, 200.0), run("top", 50.0, 700.0)]);
    assert_eq!(scrambled.iter().map(|item| item.text.as_str()).collect::<Vec<_>>(), vec!["top", "bottom"]);
    let two_col =
        order_page_runs(800.0, vec![run("c1a", 40.0, 700.0), run("c1b", 40.0, 680.0), run("c2a", 320.0, 700.0)]);
    assert_eq!(two_col.iter().map(|item| item.text.as_str()).collect::<Vec<_>>(), vec!["c1a", "c1b", "c2a"]);
}

#[test]
fn sanitize_fallback_drops_cid_nul_garbage() {
    let out = sanitize_fallback_runs(vec![run("\0A\0B", 40.0, 700.0), run("Temiz\u{fffd} metin", 40.0, 680.0)]);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].text, "Temiz metin");
}

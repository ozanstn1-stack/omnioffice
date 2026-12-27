//! Unit tests for PDF redaction.

use super::*;
use crate::textbox::TextChar;

fn character(code: char, left: f64) -> TextChar {
    TextChar {
        code: code as u32,
        index: 0,
        box_rect: CharBox { left, bottom: 0.0, right: left + 5.0, top: 10.0 },
        font_size_pt: 10.0,
        font_name: "Helvetica".into(),
        invisible: false,
        generated: false,
        hyphen: false,
    }
}

fn page_from(text: &str) -> PageChars {
    let mut chars: Vec<TextChar> = Vec::new();
    for (index, value) in text.chars().enumerate() {
        let left = index as f64 * 6.0;
        let mut entry = character(value, left);
        entry.index = index as u32;
        chars.push(entry);
    }
    PageChars { page: 1, chars }
}

#[test]
fn emails_are_detected_and_lookalikes_are_not() {
    assert!(looks_like_email("ada@example.com"));
    assert!(looks_like_email("ada.lovelace+tag@mail.example.co.uk"));
    assert!(!looks_like_email("@example.com"));
    assert!(!looks_like_email("ada@localhost"));
    assert!(!looks_like_email("ada example.com"));
    assert!(!looks_like_email("notanemail"));
    assert!(!looks_like_email("a@b.c1"));
}

#[test]
fn ibans_pass_the_mod_97_check() {
    assert!(looks_like_iban("GB82WEST12345698765432"));
    assert!(!looks_like_iban("GB82WEST12345698765433"));
    assert!(!looks_like_iban("8212WEST12345698765432"));
}

#[test]
fn card_numbers_use_luhn() {
    assert!(looks_like_card("4111111111111111"));
    assert!(!looks_like_card("4111111111111112"));
    assert!(!looks_like_card("12345"));
    assert!(!looks_like_card("4111-1111-1111-1111"), "a separator means it is not a bare number");
}

#[test]
fn phone_numbers_need_a_separator() {
    assert!(looks_like_phone("+90 532 123 45 67"));
    assert!(looks_like_phone("0532-123-4567"));
    assert!(!looks_like_phone("1234567890"));
}

#[test]
fn passport_numbers_need_two_letters_then_digits() {
    assert!(looks_like_passport("TR1234567"));
    assert!(!looks_like_passport("T1234567"));
    assert!(!looks_like_passport("TR12345"));
    assert!(!looks_like_passport("12345678"));
}

#[test]
fn tckn_and_vkn_check_digits_are_enforced() {
    assert!(looks_like_tckn("10000000146"));
    assert!(!looks_like_tckn("10000000148"));
    assert!(!looks_like_tckn("00000000000"));
    assert!(!looks_like_tckn("1234567890"));
    // The worked example from the VKN algorithm description.
    assert!(looks_like_vkn("1000036109"));
    assert!(!looks_like_vkn("1000036108"));
    assert!(!looks_like_vkn("4444444444"));
    assert!(!looks_like_vkn("123456789"));
}

#[test]
fn tr_iban_requires_the_country_prefix_and_mod_97() {
    assert!(looks_like_tr_iban("TR330006100519786457841326"));
    assert!(!looks_like_tr_iban("TR340006100519786457841326"));
    assert!(!looks_like_tr_iban("GB82WEST12345698765432"));
    assert!(!looks_like_tr_iban("TR33000610051978645784132"));
}

#[test]
fn plates_need_a_valid_province_and_shape() {
    assert!(looks_like_tr_plate("34ABC123"));
    assert!(looks_like_tr_plate("06AB1234"));
    assert!(looks_like_tr_plate("81A1234"));
    assert!(!looks_like_tr_plate("82ABC123"), "province 82 does not exist");
    assert!(!looks_like_tr_plate("00ABC123"));
    assert!(!looks_like_tr_plate("34ABCD123"), "four letters");
    assert!(!looks_like_tr_plate("34ABC1"), "one digit");
}

#[test]
fn tr_phones_accept_the_national_shapes() {
    assert!(looks_like_tr_phone("+90 532 123 45 67"));
    assert!(looks_like_tr_phone("0532 123 45 67"));
    assert!(looks_like_tr_phone("5321234567"));
    assert!(!looks_like_tr_phone("0212 123 45 67"), "landline, not 5xx");
    assert!(!looks_like_tr_phone("1234567890"));
}

#[test]
fn classify_labels_the_turkish_identifiers() {
    assert_eq!(classify("10000000146"), Some("tckn"));
    assert_eq!(classify("1000036109"), Some("vkn"));
    assert_eq!(classify("TR33 0006 1005 1978 6457 8413 26"), Some("iban"));
    assert_eq!(classify("34 ABC 123"), Some("plate"));
    assert_eq!(classify("0532 123 45 67"), Some("phone"));
}

#[test]
fn classify_handles_punctuation_and_rejects_placeholders() {
    // Punctuation or a label glued to the number must not hide it.
    assert_eq!(classify("(10000000146)"), Some("tckn"));
    assert_eq!(classify("VKN:1000036109"), Some("vkn"));
    // Placeholders and oil grades are not personal data.
    assert_eq!(classify("1234567890"), None);
    assert_eq!(classify("15W40"), None);
    // Real plates still match, with or without a separator.
    assert_eq!(classify("34 AB 123"), Some("plate"));
    assert_eq!(classify("34AB123"), Some("plate"));
}

/// Ordinary text and near-misses that must never be auto-redacted; a
/// detector that fires here would silently destroy content.
#[test]
fn the_false_positive_corpus_stays_clean() {
    let corpus = [
        "İstanbul",
        "Şişli",
        "Güneş",
        "11.10.2026", // a date, not a phone
        "1.250,00",
        "1.234.567", // thousands separators
        "2026",
        "12345",
        "1234567890123", // 13 digits that fail Luhn
        "1234567891",    // 10 digits that fail the VKN check
        "1000000014",    // 10 digits, invalid VKN
        "12345678901",   // 11 digits, invalid TCKN
        "TR12345",       // two letters, too short for a passport
        "ABC123",
        "34ABC",                  // plate with no digits
        "821ABC12",               // province 821 -> not 01-81
        "GB82WEST12345698765433", // IBAN with a broken check digit
    ];
    for token in corpus {
        assert_eq!(classify(token), None, "{token} must not be flagged");
    }
}

#[test]
fn classify_prefers_the_strongest_match() {
    assert_eq!(classify("ada@example.com"), Some("email"));
    assert_eq!(classify("GB82WEST12345698765432"), Some("iban"));
    assert_eq!(classify("4111111111111111"), Some("card"));
    assert_eq!(classify("+90 532 123 45 67"), Some("phone"));
    assert_eq!(classify("TR1234567"), Some("passport"));
    assert_eq!(classify("Hello"), None);
    assert_eq!(classify(""), None);
    assert_eq!(classify("   "), None);
}

#[test]
fn detect_finds_a_single_word_match() {
    let page = page_from("mail ada@example.com now");
    let found = detect_sensitive(&page);
    let emails: Vec<&RedactionMatch> = found.iter().filter(|entry| entry.kind == "email").collect();
    assert_eq!(emails.len(), 1);
    assert_eq!(emails[0].text, "ada@example.com");
}

#[test]
fn detect_joins_a_number_split_across_words() {
    let page = page_from("call 0532 123 4567 now");
    let found = detect_sensitive(&page);
    assert!(found.iter().any(|entry| entry.kind == "phone"), "expected a phone match, got {found:?}");
}

#[test]
fn detect_ignores_ordinary_prose() {
    let page = page_from("This invoice is due in thirty days.");
    assert!(detect_sensitive(&page).is_empty());
}

#[test]
fn detect_on_an_empty_page_is_empty() {
    assert!(detect_sensitive(&PageChars { page: 1, chars: Vec::new() }).is_empty());
}

fn keyword_options(keywords: &[&str]) -> PatternOptions {
    PatternOptions {
        keywords: keywords.iter().map(|value| value.to_string()).collect(),
        pattern: None,
        case_sensitive: false,
    }
}

fn regex_options(pattern: &str) -> PatternOptions {
    PatternOptions { keywords: Vec::new(), pattern: Some(pattern.to_string()), case_sensitive: false }
}

#[test]
fn keyword_matches_are_case_insensitive_with_correct_boxes() {
    let page = page_from("the SECRET value");
    let found = detect_patterns(&page, &keyword_options(&["secret"])).expect("detection must run");
    assert_eq!(found.len(), 1);
    let entry = &found[0];
    assert_eq!(entry.page, 1);
    assert_eq!(entry.text, "SECRET");
    assert_eq!(entry.kind, "keyword");
    assert_eq!(entry.left, 24.0);
    assert_eq!(entry.right, 59.0);
    assert_eq!(entry.bottom, 0.0);
    assert_eq!(entry.top, 10.0);
}

#[test]
fn case_sensitive_mode_matches_only_the_exact_case() {
    let page = page_from("Secret SECRET secret");
    let mut options = keyword_options(&["Secret"]);
    options.case_sensitive = true;
    let found = detect_patterns(&page, &options).expect("detection must run");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text, "Secret");
    options.keywords = vec!["SeCre".to_string()];
    assert!(detect_patterns(&page, &options).expect("detection must run").is_empty());
}

#[test]
fn overlapping_keywords_are_all_reported() {
    let page = page_from("aaaa");
    let found = detect_patterns(&page, &keyword_options(&["aa"])).expect("detection must run");
    let texts: Vec<&str> = found.iter().map(|entry| entry.text.as_str()).collect();
    assert_eq!(texts, ["aa", "aa", "aa"]);
    assert_eq!(found[0].left, 0.0);
    assert_eq!(found[1].left, 6.0);
    assert_eq!(found[2].left, 12.0);
}

#[test]
fn turkish_text_keeps_the_index_mapping() {
    let page = page_from("İstanbul ığü");
    let found = detect_patterns(&page, &keyword_options(&["istanbul", "ığü"])).expect("detection must run");
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].text, "İstanbul");
    assert_eq!(found[0].left, 0.0);
    assert_eq!(found[0].right, 47.0);
    assert_eq!(found[1].text, "ığü");
    // 'ı' is the tenth character; `İ` is two bytes but one box.
    assert_eq!(found[1].left, 54.0);
    assert_eq!(found[1].right, 71.0);

    let found = detect_patterns(&page, &keyword_options(&["stanbul"])).expect("detection must run");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text, "stanbul");
    // `s` is the second character, so byte offsets are not used as boxes.
    assert_eq!(found[0].left, 6.0);
}

#[test]
fn multibyte_characters_map_to_the_right_boxes() {
    let page = page_from("ş😀 gizli😀");
    let found = detect_patterns(&page, &keyword_options(&["gizli"])).expect("detection must run");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text, "gizli");
    assert_eq!(found[0].left, 18.0);
    assert_eq!(found[0].right, 47.0);
}

#[test]
fn regex_groups_and_alternation_find_every_variant() {
    let page = page_from("cat bat car");
    let found = detect_patterns(&page, &regex_options("(c|b)at")).expect("detection must run");
    let texts: Vec<&str> = found.iter().map(|entry| entry.text.as_str()).collect();
    assert_eq!(texts, ["cat", "bat"]);
    assert!(found.iter().all(|entry| entry.kind == "regex"));
    assert_eq!(found[0].left, 0.0);
    assert_eq!(found[1].left, 24.0);
}

#[test]
fn regex_case_insensitivity_follows_the_option() {
    let page = page_from("Token token");
    let mut options = regex_options("token");
    assert_eq!(detect_patterns(&page, &options).expect("detection must run").len(), 2);
    options.case_sensitive = true;
    let found = detect_patterns(&page, &options).expect("detection must run");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text, "token");
}

#[test]
fn an_invalid_regex_is_an_invalid_input_error() {
    let page = page_from("anything");
    let error = detect_patterns(&page, &regex_options("(")).expect_err("an unbalanced group must fail");
    assert!(matches!(&error, PdfError::InvalidInput(_)));
    assert_eq!(error.code(), crate::error::ErrorCode::InvalidInput);
}

#[test]
fn a_pattern_that_can_match_empty_text_skips_empty_matches() {
    let page = page_from("bbb");
    assert!(detect_patterns(&page, &regex_options("a*")).expect("detection must run").is_empty());
    let page = page_from("ba");
    let found = detect_patterns(&page, &regex_options("a*")).expect("detection must run");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text, "a");
}

#[test]
fn an_over_long_pattern_is_rejected() {
    let page = page_from("short");
    let error = detect_patterns(&page, &regex_options(&"a".repeat(2001))).expect_err("must be refused");
    assert!(matches!(&error, PdfError::InvalidInput(_)));
}

#[test]
fn the_match_cap_is_respected() {
    let page = page_from(&"a".repeat(12_000));
    let found = detect_patterns(&page, &keyword_options(&["a"])).expect("detection must run");
    assert_eq!(found.len(), 10_000);
    let found = detect_patterns(&page, &regex_options("a")).expect("detection must run");
    assert_eq!(found.len(), 10_000);
}

#[test]
fn whitespace_only_matches_are_skipped() {
    let page = page_from("a   b");
    assert!(detect_patterns(&page, &keyword_options(&[" "])).expect("detection must run").is_empty());
    assert!(detect_patterns(&page, &regex_options(r"\s+")).expect("detection must run").is_empty());
}

#[test]
fn a_keyword_wins_over_a_regex_on_the_same_span() {
    let page = page_from("secret secret");
    let options = PatternOptions {
        keywords: vec!["secret".to_string()],
        pattern: Some("secret".to_string()),
        case_sensitive: false,
    };
    let found = detect_patterns(&page, &options).expect("detection must run");
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|entry| entry.kind == "keyword"));
}

#[test]
fn detect_patterns_on_an_empty_page_is_empty() {
    let page = PageChars { page: 1, chars: Vec::new() };
    let options =
        PatternOptions { keywords: vec!["a".to_string()], pattern: Some("a".to_string()), case_sensitive: false };
    assert!(detect_patterns(&page, &options).expect("detection must run").is_empty());
}

#[test]
fn locate_finds_an_exact_substring() {
    assert_eq!(locate("Total: 42 EUR", "42"), Some((7, 9)));
}

#[test]
fn locate_falls_back_to_collapsed_whitespace() {
    let haystack = "Call 0532  123 4567 now";
    let (start, end) = locate(haystack, "0532 123 4567").expect("must match across runs");
    assert_eq!(&haystack[start..end], "0532  123 4567");
}

#[test]
fn locate_handles_multibyte_text() {
    let haystack = "Fatura Ada Lovelace 42";
    let (start, end) = locate(haystack, "Lovelace").expect("must match");
    assert_eq!(&haystack[start..end], "Lovelace");
}

#[test]
fn locate_reports_nothing_for_an_absent_needle() {
    assert_eq!(locate("hello world", "zzz"), None);
    assert_eq!(locate("hello", ""), None);
    assert_eq!(locate("hello", "   "), None);
}

#[test]
fn decode_with_reads_a_utf16_byte_order_mark() {
    // A Document is needed for the font lookup, and an empty one is fine
    // because the fallback runs when no font is supplied.
    let doc = Document::with_version("1.7");
    let page: ObjectId = (0, 0);
    let big_endian = vec![0xFE, 0xFF, 0x00, 0x41, 0x00, 0x42];
    assert_eq!(decode_with(&doc, page, None, &big_endian), "AB");
    let little_endian = vec![0xFF, 0xFE, 0x41, 0x00, 0x42, 0x00];
    assert_eq!(decode_with(&doc, page, None, &little_endian), "AB");
}

#[test]
fn decode_with_falls_back_to_single_bytes() {
    let doc = Document::with_version("1.7");
    let page: ObjectId = (0, 0);
    assert_eq!(decode_with(&doc, page, None, b"Hi"), "Hi");
}

#[test]
fn blank_range_replaces_only_the_covered_characters() {
    let doc = Document::with_version("1.7");
    let page: ObjectId = (0, 0);
    let operands = vec![Object::String(b"Hello world".to_vec(), lopdf::StringFormat::Literal)];
    let out = blank_range(&doc, page, &operands, None, 6, 11);
    let text = match &out[0] {
        Object::String(bytes, _) => String::from_utf8_lossy(bytes).to_string(),
        _ => panic!("expected a string operand"),
    };
    assert_eq!(text, "Hello      ");
    assert_eq!(text.chars().count(), "Hello world".chars().count());
}

#[test]
fn blank_range_keeps_the_prefix_and_suffix() {
    let doc = Document::with_version("1.7");
    let page: ObjectId = (0, 0);
    let operands = vec![Object::String(b"abcdef".to_vec(), lopdf::StringFormat::Literal)];
    let out = blank_range(&doc, page, &operands, None, 2, 4);
    match &out[0] {
        Object::String(bytes, _) => assert_eq!(String::from_utf8_lossy(bytes), "ab  ef"),
        _ => panic!("expected a string operand"),
    }
}

#[test]
fn blank_range_clamps_to_the_string_length() {
    let doc = Document::with_version("1.7");
    let page: ObjectId = (0, 0);
    let operands = vec![Object::String(b"abc".to_vec(), lopdf::StringFormat::Literal)];
    let out = blank_range(&doc, page, &operands, None, 1, 99);
    match &out[0] {
        Object::String(bytes, _) => assert_eq!(String::from_utf8_lossy(bytes), "a  "),
        _ => panic!("expected a string operand"),
    }
}

#[test]
fn blank_range_is_a_no_op_beyond_the_end() {
    let doc = Document::with_version("1.7");
    let page: ObjectId = (0, 0);
    let operands = vec![Object::String(b"abc".to_vec(), lopdf::StringFormat::Literal)];
    let out = blank_range(&doc, page, &operands, None, 9, 12);
    match &out[0] {
        Object::String(bytes, _) => assert_eq!(String::from_utf8_lossy(bytes), "abc"),
        _ => panic!("expected a string operand"),
    }
}

#[test]
fn same_line_tolerates_small_baseline_differences() {
    let a = CharBox { left: 0.0, bottom: 100.0, right: 10.0, top: 110.0 };
    let b = CharBox { left: 10.0, bottom: 101.0, right: 20.0, top: 111.0 };
    let c = CharBox { left: 10.0, bottom: 200.0, right: 20.0, top: 210.0 };
    assert!(same_line(&a, &b));
    assert!(!same_line(&a, &c));
}

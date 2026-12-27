//! Sensitive data pattern detection for PDF redaction.

use super::*;

/// One rectangle with the text it is meant to hide.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionMatch {
    pub page: u32,
    pub text: String,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub left: f64,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub bottom: f64,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub right: f64,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub top: f64,
    /// Which detector produced the match.
    pub kind: String,
}

// ---------------------------------------------------------------------------
// Automatic detection
// ---------------------------------------------------------------------------

/// Looks for common personal data in one page's words.
///
/// Deliberately conservative: a pattern that fires on ordinary text would
/// silently destroy content, which is worse than a detection the user adds by
/// hand.
pub fn detect_sensitive(page: &PageChars) -> Vec<RedactionMatch> {
    let words = page.words();
    if words.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<RedactionMatch> = Vec::new();
    for word in &words {
        if let Some(kind) = classify(&word.text) {
            out.push(match_entry(page.page, &word.text, &word.box_rect, kind));
        }
    }
    // Multi-word patterns: a phone number or IBAN is often broken into several
    // runs by the layout engine, so single words never match.
    for start in 0..words.len() {
        for span in [2usize, 3, 4] {
            if start + span > words.len() {
                break;
            }
            let slice = &words[start..start + span];
            if !slice.windows(2).all(|pair| same_line(&pair[0].box_rect, &pair[1].box_rect)) {
                continue;
            }
            let joined: String = slice.iter().map(|entry| entry.text.clone()).collect::<Vec<_>>().join(" ");
            let kind = match classify(&joined) {
                Some(value) if matches!(value, "phone" | "iban" | "card" | "tckn" | "vkn" | "plate") => value,
                _ => continue,
            };
            let left = slice.iter().map(|entry| entry.box_rect.left).fold(f64::INFINITY, f64::min);
            let right = slice.iter().map(|entry| entry.box_rect.right).fold(f64::NEG_INFINITY, f64::max);
            let bottom = slice.iter().map(|entry| entry.box_rect.bottom).fold(f64::INFINITY, f64::min);
            let top = slice.iter().map(|entry| entry.box_rect.top).fold(f64::NEG_INFINITY, f64::max);
            let rect = CharBox { left, bottom, right, top };
            out.push(match_entry(page.page, &joined, &rect, kind));
        }
    }
    out
}

fn match_entry(page: u32, text: &str, rect: &CharBox, kind: &str) -> RedactionMatch {
    RedactionMatch {
        page,
        text: text.to_string(),
        left: rect.left,
        bottom: rect.bottom,
        right: rect.right,
        top: rect.top,
        kind: kind.to_string(),
    }
}

/// Two boxes are on the same visual line when their baselines are close.
pub(super) fn same_line(a: &CharBox, b: &CharBox) -> bool {
    let tolerance = a.height().max(4.0) * 0.6;
    (a.bottom - b.bottom).abs() <= tolerance
}

/// Classifies one token (or one joined line) as sensitive, or `None`.
pub fn classify(token: &str) -> Option<&'static str> {
    let compact: String = token.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return None;
    }
    if looks_like_email(token) {
        return Some("email");
    }
    // Numbers are often glued to punctuation or a label ("(12345678901)",
    // "VKN:1000036109"), which the length checks would miss. The numeric
    // identifiers use the digit run; IBAN, plate and passport need the letters.
    let alnum: String = token.chars().filter(|c| c.is_alphanumeric()).collect();
    let digits: String = token.chars().filter(|c| c.is_ascii_digit()).collect();
    if alnum.is_empty() {
        return None;
    }
    // Turkish identifiers first: their check digits are stronger evidence than
    // the generic length-based rules below.
    if looks_like_tckn(&digits) {
        return Some("tckn");
    }
    if looks_like_vkn(&digits) {
        return Some("vkn");
    }
    if looks_like_tr_iban(&alnum) || looks_like_iban(&alnum) {
        return Some("iban");
    }
    if looks_like_card(&digits) {
        return Some("card");
    }
    // A single-letter plate is ambiguous ("15W40" is an oil grade, not a plate),
    // so require two letters unless the token is written with a separator.
    let plate_letters = alnum.chars().filter(|c| c.is_ascii_uppercase()).count();
    if looks_like_tr_plate(&alnum) && (token.contains(' ') || plate_letters >= 2) {
        return Some("plate");
    }
    // The spaces between words are exactly the separators a phone number needs,
    // so test the original token before compacting it.
    if looks_like_tr_phone(&compact) || looks_like_phone(token) || looks_like_phone(&compact) {
        return Some("phone");
    }
    if looks_like_passport(&alnum) {
        return Some("passport");
    }
    None
}

/// 11 digits that pass the TCKN check digits (first digit non-zero).
pub fn looks_like_tckn(compact: &str) -> bool {
    if compact.len() != 11 || !compact.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let digits: Vec<i64> = compact.chars().map(|c| c.to_digit(10).unwrap_or(0) as i64).collect();
    if digits[0] == 0 {
        return false;
    }
    let odd = digits[0] + digits[2] + digits[4] + digits[6] + digits[8];
    let even = digits[1] + digits[3] + digits[5] + digits[7];
    if (odd * 7 - even).rem_euclid(10) != digits[9] {
        return false;
    }
    digits[..10].iter().sum::<i64>() % 10 == digits[10]
}

/// 10 digits that pass the weighted VKN check digit. The all-same number
/// `4444444444` passes the checksum but is not a valid VKN.
pub fn looks_like_vkn(compact: &str) -> bool {
    if compact.len() != 10 || !compact.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let digits: Vec<u32> = compact.chars().map(|c| c.to_digit(10).unwrap_or(0)).collect();
    if digits.iter().all(|digit| *digit == digits[0]) {
        return false;
    }
    // A strictly sequential number (1234567890, 9876543210) is a placeholder,
    // not a tax number, even though it can pass the checksum. The modulo covers
    // the wrap at nine (…9, 0).
    let ascending = digits.windows(2).all(|pair| (pair[0] + 1) % 10 == pair[1]);
    let descending = digits.windows(2).all(|pair| (pair[1] + 1) % 10 == pair[0]);
    if ascending || descending {
        return false;
    }
    let mut total = 0u32;
    for (index, digit) in digits.iter().enumerate().take(9) {
        let tmp = (*digit + (9 - index as u32)) % 10;
        let mut contribution = (tmp * 2u32.pow(9 - index as u32)) % 9;
        if tmp != 0 && contribution == 0 {
            contribution = 9;
        }
        total += contribution;
    }
    (10 - (total % 10)) % 10 == digits[9]
}

/// A Turkish IBAN: `TR` + 24 digits that pass the ISO 13616 modulo-97 check.
pub fn looks_like_tr_iban(compact: &str) -> bool {
    compact.len() == 26 && compact.starts_with("TR") && looks_like_iban(compact)
}

/// Turkish plate: province 01-81, 1-3 letters, 2-4 digits (`34ABC123`).
pub fn looks_like_tr_plate(compact: &str) -> bool {
    let characters: Vec<char> = compact.chars().collect();
    if characters.len() < 5 || characters.len() > 9 {
        return false;
    }
    let province: String = characters[..2].iter().collect();
    let Ok(province) = province.parse::<u32>() else {
        return false;
    };
    if !(1..=81).contains(&province) {
        return false;
    }
    let mut index = 2;
    let mut letters = 0;
    while index < characters.len() && characters[index].is_ascii_uppercase() {
        letters += 1;
        index += 1;
        if letters > 3 {
            return false;
        }
    }
    if letters == 0 {
        return false;
    }
    let tail = &characters[index..];
    (2..=4).contains(&tail.len()) && tail.iter().all(|c| c.is_ascii_digit())
}

/// Turkish phone number: `5XX XXX XX XX`, with an optional `0` or `+90`
/// prefix. A bare 10-digit number that starts with 5 is accepted.
pub fn looks_like_tr_phone(compact: &str) -> bool {
    if compact.chars().any(|c| !c.is_ascii_digit() && !" -+()./".contains(c)) {
        return false;
    }
    let digits: String = compact.chars().filter(|c| c.is_ascii_digit()).collect();
    let national = digits.strip_prefix("90").unwrap_or(&digits);
    let national = national.strip_prefix('0').unwrap_or(national);
    national.len() == 10 && national.starts_with('5')
}

/// `name@host.tld` with a plausible local part and a dotted host.
pub fn looks_like_email(token: &str) -> bool {
    let characters: Vec<char> = token.chars().collect();
    let at = match characters.iter().position(|c| *c == '@') {
        Some(position) => position,
        None => return false,
    };
    if at == 0 || at + 1 >= characters.len() {
        return false;
    }
    let local: String = characters[..at].iter().collect();
    let host: String = characters[at + 1..].iter().collect();
    if local.len() > 64 || host.len() > 255 || host.contains('@') || host.contains(' ') {
        return false;
    }
    if !local.chars().all(|c| c.is_ascii_alphanumeric() || "._%+-".contains(c)) {
        return false;
    }
    match host.split_once('.') {
        Some((name, rest)) => {
            name.len() >= 2
                && !rest.is_empty()
                && !rest.starts_with('.')
                && !rest.ends_with('.')
                && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        }
        None => false,
    }
}

/// 15-34 alphanumerics that pass the ISO 13616 mod-97 check.
pub fn looks_like_iban(compact: &str) -> bool {
    let characters: Vec<char> = compact.chars().filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit()).collect();
    if characters.len() < 15 || characters.len() > 34 {
        return false;
    }
    if !characters[0].is_ascii_alphabetic() || !characters[1].is_ascii_alphabetic() {
        return false;
    }
    let mut rearranged: String = characters[4..].iter().collect();
    rearranged.extend(characters[..4].iter());
    let mut remainder: u32 = 0;
    for character in rearranged.chars() {
        if character.is_ascii_digit() {
            remainder = (remainder * 10 + character.to_digit(10).unwrap_or(0)) % 97;
        } else {
            // A letter is two decimal digits (A = 10 ... Z = 35), so it shifts
            // the running remainder by 100. Using 10 here made every real IBAN
            // fail the check.
            let value = (character as u32) - ('A' as u32 - 10);
            remainder = (remainder * 100 + value) % 97;
        }
    }
    remainder == 1
}

/// 13-19 digits that pass the Luhn check.
pub fn looks_like_card(compact: &str) -> bool {
    if !compact.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let digits: Vec<u32> = compact.chars().map(|c| c.to_digit(10).unwrap_or(0)).collect();
    if digits.len() < 13 || digits.len() > 19 {
        return false;
    }
    let mut sum: u32 = 0;
    let last = digits.len() - 1;
    for (index, digit) in digits.iter().enumerate() {
        let mut value = *digit;
        // Luhn doubles every second digit counted from the right, so the parity
        // depends on the total length.
        if (last - index) % 2 == 1 {
            value *= 2;
            if value > 9 {
                value -= 9;
            }
        }
        sum += value;
    }
    sum.is_multiple_of(10)
}

/// 7-15 digits with at least one separator.
///
/// A bare run of digits with no `+`, space, dash, dot or bracket is far more
/// likely to be an account or customer number, so it is not treated as a phone.
pub fn looks_like_phone(compact: &str) -> bool {
    let separators = compact.chars().filter(|c| " -+()./".contains(*c)).count();
    let digits = compact.chars().filter(|c| c.is_ascii_digit()).count();
    if !(7..=15).contains(&digits) {
        return false;
    }
    if separators == 0 {
        return false;
    }
    // Dots alone are thousands or date separators (`1.234.567`,
    // `11.10.2026`), not phone separators.
    if compact.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return false;
    }
    if !compact.starts_with("+") && separators > 5 {
        return false;
    }
    true
}

/// Two letters followed by 6-9 digits.
pub fn looks_like_passport(compact: &str) -> bool {
    let characters: Vec<char> = compact.chars().collect();
    if characters.len() < 8 || characters.len() > 11 {
        return false;
    }
    if !characters[0].is_ascii_alphabetic() || !characters[1].is_ascii_alphabetic() {
        return false;
    }
    let rest = &characters[2..];
    rest.len() >= 6 && rest.iter().all(|c| c.is_ascii_digit())
}

// ---------------------------------------------------------------------------
// Keyword and regular-expression detection
// ---------------------------------------------------------------------------

/// How keyword and regex detection should run. Plain keywords are matched
/// case-insensitively unless `case_sensitive` says otherwise.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PatternOptions {
    /// Plain keywords; matched case-insensitively unless `case_sensitive`.
    pub keywords: Vec<String>,
    /// Optional regular expression.
    pub pattern: Option<String>,
    pub case_sensitive: bool,
}

/// Upper bound on the matches returned for one page. Ten thousand rectangles
/// is already far more than a person can review; the rest are dropped.
const MAX_PATTERN_MATCHES: usize = 10_000;

/// A pattern longer than this is refused before the regex engine sees it:
/// `size_limit` bounds the compiled program, but parsing a pathological
/// pattern still costs time.
const MAX_PATTERN_CHARS: usize = 2000;

/// The page text, with the maps needed to turn a match offset back into the
/// characters that produced it.
///
/// Characters pdfium could not map to Unicode are left out of the text, so a
/// position in the text and the position of its box in `page.chars` are
/// different numbers. `boundaries` records the byte offset of every text
/// character and `source` the index of its `TextChar`; together they keep both
/// string slicing and the geometry lookup correct for multi-byte text and for
/// skipped unmapped glyphs.
struct PageText {
    text: String,
    boundaries: Vec<usize>,
    source: Vec<usize>,
}

impl PageText {
    fn build(page: &PageChars) -> Self {
        let mut text = String::with_capacity(page.chars.len());
        let mut boundaries = Vec::with_capacity(page.chars.len());
        let mut source = Vec::with_capacity(page.chars.len());
        for (position, entry) in page.chars.iter().enumerate() {
            let Some(value) = entry.as_char() else {
                continue;
            };
            boundaries.push(text.len());
            text.push(value);
            source.push(position);
        }
        Self { text, boundaries, source }
    }

    /// The byte range of the text characters `[from, to)`.
    fn byte_range(&self, from: usize, to: usize) -> Option<Range<usize>> {
        let start = *self.boundaries.get(from)?;
        let end = match self.boundaries.get(to) {
            Some(offset) => *offset,
            None if to == self.boundaries.len() => self.text.len(),
            None => return None,
        };
        Some(start..end)
    }

    /// The character range covering the byte range `[start, end)`. Regex
    /// matches always fall on character boundaries, so both lookups land
    /// exactly and no byte is ever split.
    fn char_range(&self, start: usize, end: usize) -> Option<(usize, usize)> {
        let from = self.boundaries.partition_point(|offset| *offset < start);
        let to = self.boundaries.partition_point(|offset| *offset < end);
        if from < to {
            Some((from, to))
        } else {
            None
        }
    }

    /// The tightest box over the text characters `[from, to)`, or `None` when
    /// nothing covered by them can be painted.
    fn bounds(&self, page: &PageChars, from: usize, to: usize) -> Option<CharBox> {
        let mut left = f64::INFINITY;
        let mut bottom = f64::INFINITY;
        let mut right = f64::NEG_INFINITY;
        let mut top = f64::NEG_INFINITY;
        for &position in self.source.get(from..to)? {
            let entry = page.chars.get(position)?;
            if entry.box_rect.width() <= 0.0 && entry.box_rect.height() <= 0.0 {
                continue;
            }
            left = left.min(entry.box_rect.left);
            bottom = bottom.min(entry.box_rect.bottom);
            right = right.max(entry.box_rect.right);
            top = top.max(entry.box_rect.top);
        }
        if !left.is_finite() || !right.is_finite() || right <= left || top <= bottom {
            return None;
        }
        Some(CharBox { left, bottom, right, top })
    }
}

/// Collects matches for one page, dropping character ranges already seen and
/// stopping at [`MAX_PATTERN_MATCHES`]. Keywords run before the regex, so on a
/// tie the keyword entry is the one kept.
#[derive(Default)]
struct MatchCollector {
    ranges: HashSet<(usize, usize)>,
    matches: Vec<RedactionMatch>,
}

impl MatchCollector {
    fn push(&mut self, from: usize, to: usize, entry: Option<RedactionMatch>) {
        if self.matches.len() >= MAX_PATTERN_MATCHES {
            return;
        }
        if let Some(entry) = entry {
            if self.ranges.insert((from, to)) {
                self.matches.push(entry);
            }
        }
    }

    fn is_full(&self) -> bool {
        self.matches.len() >= MAX_PATTERN_MATCHES
    }
}

/// Finds keyword and regular-expression matches in one page's character boxes.
///
/// `kind` is `"keyword"` or `"regex"`. A keyword is matched as plain text
/// (case-insensitively unless `case_sensitive`); a pattern is compiled by the
/// linear-time Rust regex engine, so no timeout is needed. An invalid or
/// over-long pattern returns [`PdfError::InvalidInput`]. Duplicate character
/// ranges are dropped (keywords first), matches are capped at
/// [`MAX_PATTERN_MATCHES`], and matches that cover only whitespace or have no
/// paintable box are skipped.
pub fn detect_patterns(page: &PageChars, options: &PatternOptions) -> PdfResult<Vec<RedactionMatch>> {
    let text = PageText::build(page);
    let mut collector = MatchCollector::default();

    let compare: Vec<char> =
        if options.case_sensitive { text.text.chars().collect() } else { text.text.chars().map(lower_first).collect() };
    for keyword in &options.keywords {
        if keyword.is_empty() || collector.is_full() {
            continue;
        }
        let needle: Vec<char> =
            if options.case_sensitive { keyword.chars().collect() } else { keyword.chars().map(lower_first).collect() };
        if needle.len() > compare.len() {
            continue;
        }
        for start in 0..=compare.len() - needle.len() {
            if collector.is_full() {
                break;
            }
            if compare[start..start + needle.len()] != needle[..] {
                continue;
            }
            let entry = pattern_entry(page, &text, start, start + needle.len(), "keyword");
            collector.push(start, start + needle.len(), entry);
        }
    }

    if let Some(pattern) = options.pattern.as_deref().filter(|value| !value.is_empty()) {
        if pattern.chars().count() > MAX_PATTERN_CHARS {
            return Err(PdfError::InvalidInput(format!(
                "the search pattern is longer than {MAX_PATTERN_CHARS} characters"
            )));
        }
        let compiled = RegexBuilder::new(pattern)
            .case_insensitive(!options.case_sensitive)
            .size_limit(1 << 20)
            .build()
            .map_err(|error| PdfError::InvalidInput(format!("invalid search pattern: {error}")))?;
        for found in compiled.find_iter(&text.text) {
            if collector.is_full() {
                break;
            }
            // A pattern like `a*` also matches the empty string between
            // characters; an empty rectangle is not a redaction.
            if found.start() == found.end() {
                continue;
            }
            if let Some((from, to)) = text.char_range(found.start(), found.end()) {
                let entry = pattern_entry(page, &text, from, to, "regex");
                collector.push(from, to, entry);
            }
        }
    }

    Ok(collector.matches)
}

/// Lowercases a character to exactly one character.
///
/// `char::to_lowercase` can expand (`İ` becomes `i` plus a combining dot), and
/// an expansion would shift the index mapping that points a match back at its
/// character boxes. Taking the first result keeps one input character to one
/// comparison character; `İ` folds to `i` and `ı` stays `ı`, which is what a
/// case-insensitive search over Turkish text wants.
fn lower_first(value: char) -> char {
    value.to_lowercase().next().unwrap_or(value)
}

/// Builds a match when the character range covers paintable, non-whitespace
/// text, and `None` otherwise.
fn pattern_entry(page: &PageChars, text: &PageText, from: usize, to: usize, kind: &str) -> Option<RedactionMatch> {
    let bytes = text.byte_range(from, to)?;
    let value = text.text.get(bytes)?;
    if value.trim().is_empty() {
        return None;
    }
    let rect = text.bounds(page, from, to)?;
    Some(match_entry(page.page, value, &rect, kind))
}

// ---------------------------------------------------------------------------
// Content stream surgery
// ---------------------------------------------------------------------------

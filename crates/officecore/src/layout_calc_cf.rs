//! Conditional formatting evaluation, Excel serial date/time formatting,
//! and `&L`/`&C`/`&R` header/footer expansion for Calc PDF Export v3.

use crate::address::parse as parse_addr;
use crate::model::{CellValue, CondRule, Sheet};
use crate::pdfcanvas::{parse_hex, Rgb};
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub(crate) struct CellCondStyle {
    pub fill: Option<Rgb>,
    pub text_color: Option<Rgb>,
    pub bold: bool,
    pub italic: bool,
    pub data_bar: Option<(f64, Rgb)>,
}

fn parse_range_bounds(raw: &str) -> Option<(u32, u32, u32, u32)> {
    let clean = raw.trim().rsplit_once('!').map_or(raw.trim(), |(_, r)| r).replace('$', "");
    let (a, b) = clean.split_once(':').unwrap_or((clean.as_str(), clean.as_str()));
    let (r1, c1) = parse_addr(a.trim())?;
    let (r2, c2) = parse_addr(b.trim())?;
    Some((r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2)))
}

fn numeric_of(value: &CellValue) -> Option<f64> {
    match value {
        CellValue::Number(n) if n.is_finite() => Some(*n),
        CellValue::Text(s) => s.trim().replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite()),
        _ => None,
    }
}

fn lerp_rgb(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round().clamp(0.0, 255.0) as u8;
    Rgb(ch(a.0, b.0), ch(a.1, b.1), ch(a.2, b.2))
}

fn color_scale_fill(rule: &CondRule, value: f64, min_v: f64, max_v: f64) -> Option<Rgb> {
    if rule.thresholds.len() < 2 {
        return None;
    }
    let span = (max_v - min_v).max(1e-9);
    let t = ((value - min_v) / span).clamp(0.0, 1.0);
    let low = rule.thresholds[0].color.as_deref().and_then(parse_hex).unwrap_or(Rgb(248, 105, 107));
    if rule.thresholds.len() >= 3 {
        let mid = rule.thresholds[1].color.as_deref().and_then(parse_hex).unwrap_or(Rgb(255, 235, 132));
        let high = rule.thresholds[2].color.as_deref().and_then(parse_hex).unwrap_or(Rgb(99, 190, 123));
        return Some(if t <= 0.5 { lerp_rgb(low, mid, t * 2.0) } else { lerp_rgb(mid, high, (t - 0.5) * 2.0) });
    }
    let high = rule.thresholds[1].color.as_deref().and_then(parse_hex).unwrap_or(Rgb(99, 190, 123));
    Some(lerp_rgb(low, high, t))
}

fn display_of(value: &CellValue) -> String {
    match value {
        CellValue::Empty => String::new(),
        CellValue::Text(s) => s.clone(),
        CellValue::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                n.to_string()
            }
        }
        CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        CellValue::Error(e) => e.clone(),
    }
}

fn matches_highlight(rule: &CondRule, value: &CellValue, counts: &HashMap<String, usize>) -> bool {
    let first_num = rule.values.first().and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok());
    let second_num = rule.values.get(1).and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok());
    match rule.kind.as_str() {
        "greater" | "greaterThan" => numeric_of(value).zip(first_num).is_some_and(|(v, t)| v > t),
        "greaterOrEqual" => numeric_of(value).zip(first_num).is_some_and(|(v, t)| v >= t),
        "less" | "lessThan" => numeric_of(value).zip(first_num).is_some_and(|(v, t)| v < t),
        "lessOrEqual" => numeric_of(value).zip(first_num).is_some_and(|(v, t)| v <= t),
        "equal" => match (numeric_of(value), first_num) {
            (Some(v), Some(t)) => (v - t).abs() < 1e-9,
            _ => display_of(value).eq_ignore_ascii_case(rule.values.first().map_or("", String::as_str)),
        },
        "between" => {
            numeric_of(value).zip(first_num.zip(second_num)).is_some_and(|(v, (a, b))| v >= a.min(b) && v <= a.max(b))
        }
        "textContains" => {
            let needle = rule.values.first().map_or("", String::as_str).to_lowercase();
            !needle.is_empty() && display_of(value).to_lowercase().contains(&needle)
        }
        "duplicate" => {
            let key = display_of(value).to_lowercase();
            !key.is_empty() && counts.get(&key).copied().unwrap_or(0) > 1
        }
        _ => false,
    }
}

/// Evaluates `sheet.conditional` into a lookup map keyed by `(row, col)`.
pub(crate) fn evaluate_conditional_styles(sheet: &Sheet) -> HashMap<(u32, u32), CellCondStyle> {
    let mut out: HashMap<(u32, u32), CellCondStyle> = HashMap::new();
    for rule in &sheet.conditional {
        let Some((r1, c1, r2, c2)) = parse_range_bounds(&rule.range) else {
            continue;
        };
        if (r2.saturating_sub(r1) + 1).saturating_mul(c2.saturating_sub(c1) + 1) > 20_000 {
            continue;
        }
        let mut nums = Vec::new();
        let mut counts: HashMap<String, usize> = HashMap::new();
        for r in r1..=r2 {
            for c in c1..=c2 {
                if let Some(cell) = sheet.cells.get(&crate::address::format(r, c)) {
                    if let Some(n) = numeric_of(&cell.value) {
                        nums.push(n);
                    }
                    let txt = display_of(&cell.value).to_lowercase();
                    if !txt.is_empty() {
                        *counts.entry(txt).or_insert(0) += 1;
                    }
                }
            }
        }
        let (min_v, max_v) = if nums.is_empty() {
            (0.0, 1.0)
        } else {
            let mn = nums.iter().copied().fold(f64::INFINITY, f64::min);
            let mx = nums.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            (mn, mx)
        };
        for r in r1..=r2 {
            for c in c1..=c2 {
                let Some(cell) = sheet.cells.get(&crate::address::format(r, c)) else {
                    continue;
                };
                match rule.kind.as_str() {
                    "colorScale" => {
                        if let Some(n) = numeric_of(&cell.value) {
                            if let Some(rgb) = color_scale_fill(rule, n, min_v, max_v) {
                                out.entry((r, c)).or_default().fill = Some(rgb);
                            }
                        }
                    }
                    "dataBar" => {
                        if let Some(n) = numeric_of(&cell.value) {
                            let lo = min_v.min(0.0);
                            let span = (max_v - lo).max(1e-9);
                            let ratio = ((n - lo) / span).clamp(0.0, 1.0);
                            let rgb = rule.fill.as_deref().and_then(parse_hex).unwrap_or(Rgb(99, 142, 198));
                            out.entry((r, c)).or_default().data_bar = Some((ratio, rgb));
                        }
                    }
                    _ if matches_highlight(rule, &cell.value, &counts) => {
                        let entry = out.entry((r, c)).or_default();
                        if let Some(fill) = rule.fill.as_deref().and_then(parse_hex) {
                            entry.fill = Some(fill);
                        }
                        if let Some(color) = rule.color.as_deref().and_then(parse_hex) {
                            entry.text_color = Some(color);
                        }
                        entry.bold |= rule.bold;
                        entry.italic |= rule.italic;
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

/// Converts an Excel 1900 serial date (including the 1900 leap-year bug offset)
/// into a `(year, month, day)` triple using Howard Hinnant's civil-from-days.
fn civil_from_excel_serial(serial: f64) -> Option<(i32, u32, u32)> {
    if !serial.is_finite() || serial < 1.0 || serial > 2_958_465.0 {
        return None;
    }
    let days = serial.floor() as i64;
    // Excel epoch 1900-01-01 = serial 1, with fictitious 1900-02-29 at serial 60.
    // Unix epoch 1970-01-01 corresponds to Excel serial 25569.
    let adjusted = if days >= 60 { days - 1 } else { days };
    let z = adjusted - 25568 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    Some((year as i32, m as u32, d as u32))
}

/// Formats an Excel serial number when `fmt` looks like a date/time pattern.
pub(crate) fn format_excel_serial_date(serial: f64, fmt: &str) -> Option<String> {
    let lower = fmt.split(';').next().unwrap_or(fmt).to_ascii_lowercase();
    if lower.contains('%') || lower.contains('$') || lower.contains('€') || lower.contains('₺') || lower.contains('£')
    {
        return None;
    }
    let has_date = lower.contains("yy") || lower.contains("dd") || (lower.contains('d') && lower.contains('m'));
    let has_time = lower.contains("hh") || lower.contains(":mm") || lower.contains("mm:") || lower.contains("ss");
    if !has_date && !has_time {
        return None;
    }
    let mut parts = Vec::new();
    if has_date {
        let (y, m, d) = civil_from_excel_serial(serial)?;
        if lower.contains("yyyy-mm-dd") || lower.contains("yy-mm-dd") {
            parts.push(format!("{y:04}-{m:02}-{d:02}"));
        } else if lower.contains("mm/dd/yyyy") || lower.contains("m/d/yyyy") {
            parts.push(format!("{m:02}/{d:02}/{y:04}"));
        } else if lower.contains("dd/mm/yyyy") || lower.contains("d/m/yyyy") {
            parts.push(format!("{d:02}/{m:02}/{y:04}"));
        } else {
            parts.push(format!("{d:02}.{m:02}.{y:04}"));
        }
    }
    if has_time {
        let frac = serial.rem_euclid(1.0);
        let total_secs = (frac * 86_400.0).round() as u32 % 86_400;
        let hh = total_secs / 3600;
        let mm = (total_secs % 3600) / 60;
        let ss = total_secs % 60;
        if lower.contains("ss") {
            parts.push(format!("{hh:02}:{mm:02}:{ss:02}"));
        } else {
            parts.push(format!("{hh:02}:{mm:02}"));
        }
    }
    Some(parts.join(" "))
}

//! XLSX `<extLst>` `<x14:sparklineGroups>` round-trip writer and reader.

use crate::model::{Sheet, Sparkline};
use crate::xml::{escape_text, XmlNode};

const SPARKLINE_EXT_URI: &str = "{05C60535-1F16-4fd2-B633-F4F36F0B64E0}";

fn to_argb_ff(hex: &str) -> Option<String> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("FF{}", clean.to_ascii_uppercase()))
    } else if clean.len() == 8 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(clean.to_ascii_uppercase())
    } else {
        None
    }
}

fn from_argb(argb: &str) -> Option<String> {
    let clean = argb.trim();
    if clean.len() == 8 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("#{}", &clean[2..]))
    } else if clean.len() == 6 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("#{clean}"))
    } else {
        None
    }
}

fn xml_kind(kind: &str) -> &'static str {
    match kind {
        "column" => "column",
        "winLoss" | "stacked" => "stacked",
        _ => "line",
    }
}

fn model_kind(raw: &str) -> String {
    match raw {
        "column" => "column".into(),
        "stacked" | "winLoss" => "winLoss".into(),
        _ => "line".into(),
    }
}

/// Emits `<extLst><ext uri="..."><x14:sparklineGroups>...</x14:sparklineGroups></ext></extLst>`
/// when the sheet has at least one valid sparkline.
pub(super) fn sparklines_ext_xml(sheet: &Sheet) -> String {
    if sheet.sparklines.is_empty() {
        return String::new();
    }
    let mut xml = format!(
        "<extLst><ext uri=\"{SPARKLINE_EXT_URI}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\">"
    );
    xml.push_str("<x14:sparklineGroups xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\">");
    for sp in &sheet.sparklines {
        if sp.location.trim().is_empty() || sp.range.trim().is_empty() {
            continue;
        }
        let kind = xml_kind(&sp.kind);
        let markers = if sp.show_markers { " markers=\"1\"" } else { "" };
        xml.push_str(&format!("<x14:sparklineGroup type=\"{kind}\"{markers}>"));
        if let Some(rgb) = sp.color.as_deref().and_then(to_argb_ff) {
            xml.push_str(&format!("<x14:colorSeries rgb=\"{rgb}\"/>"));
        }
        if let Some(rgb) = sp.negative_color.as_deref().and_then(to_argb_ff) {
            xml.push_str(&format!("<x14:colorNegative rgb=\"{rgb}\"/>"));
        }
        xml.push_str("<x14:sparklines><x14:sparkline>");
        xml.push_str(&format!("<xm:f>{}</xm:f>", escape_text(sp.range.trim())));
        xml.push_str(&format!("<xm:sqref>{}</xm:sqref>", escape_text(sp.location.trim())));
        xml.push_str("</x14:sparkline></x14:sparklines></x14:sparklineGroup>");
    }
    xml.push_str("</x14:sparklineGroups></ext></extLst>");
    xml
}

/// Parses `<extLst>` -> `<x14:sparklineGroups>` back onto `sheet.sparklines`.
pub(super) fn apply_sparklines(root: &XmlNode, sheet: &mut Sheet) {
    for ext_lst in root.children_of("extLst") {
        for ext in ext_lst.children_of("ext") {
            for groups in ext.children_of("sparklineGroups") {
                for group in groups.children_of("sparklineGroup") {
                    let kind = model_kind(group.attr("type").unwrap_or("line"));
                    let show_markers =
                        group.attr("markers").is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
                    let color = group.child("colorSeries").and_then(|c| c.attr("rgb")).and_then(from_argb);
                    let negative_color = group.child("colorNegative").and_then(|c| c.attr("rgb")).and_then(from_argb);
                    if let Some(list) = group.child("sparklines") {
                        for item in list.children_of("sparkline") {
                            let range = item.child("f").map(XmlNode::deep_text).unwrap_or_default().trim().to_string();
                            let location =
                                item.child("sqref").map(XmlNode::deep_text).unwrap_or_default().trim().to_string();
                            if !location.is_empty() && !range.is_empty() {
                                sheet.sparklines.push(Sparkline {
                                    location,
                                    range,
                                    kind: kind.clone(),
                                    color: color.clone(),
                                    negative_color: negative_color.clone(),
                                    show_markers,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
}

//! AcroForm field validation (no PDF JavaScript is ever executed).

use super::*;

// ---------------------------------------------------------------------------
// Validation (no PDF JavaScript is ever executed)
// ---------------------------------------------------------------------------

/// Checks the provable constraints of `values` against the form in `doc`.
pub fn validate_fields(doc: &Document, values: &[FieldValue]) -> Vec<FieldIssue> {
    let nodes = collect_field_nodes(doc);
    let mut by_name: HashMap<&str, &FieldNode> = HashMap::new();
    for node in &nodes {
        by_name.entry(node.full_name.as_str()).or_insert(node);
    }
    let mut issues: Vec<FieldIssue> = Vec::new();

    // Required fields: either a provided value or the current /V must satisfy
    // the field. A checkbox counts as filled only in a non-Off state.
    for node in &nodes {
        if node.ff & FLAG_REQUIRED == 0 {
            continue;
        }
        let provided = values.iter().find(|value| value.name == node.full_name);
        let effective: Vec<String> = match provided {
            Some(value) if !value.values.is_empty() => value.values.clone(),
            Some(value) if !value.value.is_empty() => vec![value.value.clone()],
            Some(_) => Vec::new(),
            None => node_values(doc, node),
        };
        let field_type = node_field_type(node);
        let filled = match field_type {
            "checkbox" => effective.iter().any(|value| !value.is_empty() && !value.eq_ignore_ascii_case("off")),
            _ => effective.iter().any(|value| !value.is_empty()),
        };
        if !filled {
            issues.push(FieldIssue {
                field: node.full_name.clone(),
                code: "required".into(),
                severity: "error".into(),
                message: format!("The required field '{}' has no value.", node.full_name),
            });
        }
    }

    for value in values {
        let node = match by_name.get(value.name.as_str()) {
            Some(node) => *node,
            None => {
                issues.push(FieldIssue {
                    field: value.name.clone(),
                    code: "unknown_field".into(),
                    severity: "error".into(),
                    message: format!("The document has no form field named '{}'.", value.name),
                });
                continue;
            }
        };
        if node.ff & FLAG_READ_ONLY != 0 && (!value.value.is_empty() || !value.values.is_empty()) {
            issues.push(FieldIssue {
                field: value.name.clone(),
                code: "read_only".into(),
                severity: "error".into(),
                message: format!("'{}' is read-only; a value cannot be accepted for it.", value.name),
            });
        }
        if node.dict.get(b"AA").is_ok() {
            issues.push(FieldIssue {
                field: value.name.clone(),
                code: "scripted_format".into(),
                severity: "warning".into(),
                message: format!(
                    "'{}' declares a JavaScript format/validation action. JavaScript is never executed here, so only the structural checks below were applied.",
                    value.name
                ),
            });
        }
        let field_type = node_field_type(node);
        match field_type {
            "text" => {
                let text = if value.values.is_empty() { value.value.clone() } else { value.values.join(", ") };
                if let Some(max) = node.max_len {
                    if text.chars().count() > max.max(0) as usize {
                        issues.push(FieldIssue {
                            field: value.name.clone(),
                            code: "max_length".into(),
                            severity: "error".into(),
                            message: format!(
                                "'{}' accepts at most {} characters; the value has {}.",
                                value.name,
                                max,
                                text.chars().count()
                            ),
                        });
                    }
                }
                if !text.is_empty() {
                    check_name_based_format(doc, node, &value.name, &text, &mut issues);
                }
            }
            "checkbox" => {
                let raw = value.value.trim();
                if !raw.is_empty() {
                    let states = checkbox_states(doc, node);
                    let lower = raw.to_lowercase();
                    let boolean_word = matches!(
                        lower.as_str(),
                        "off" | "false" | "0" | "no" | "unchecked" | "on" | "true" | "1" | "yes" | "checked"
                    );
                    if !boolean_word && !states.iter().any(|state| state == raw) {
                        issues.push(FieldIssue {
                            field: value.name.clone(),
                            code: "option_not_in_list".into(),
                            severity: "error".into(),
                            message: format!("'{raw}' is not a declared state of the checkbox '{}'.", value.name),
                        });
                    }
                }
            }
            "radio" => {
                let raw = value.value.trim();
                if !raw.is_empty() && !raw.eq_ignore_ascii_case("off") {
                    let states = checkbox_states(doc, node);
                    // A group with no declared states can only be validated
                    // against itself; staying silent would be dishonest, so it
                    // is reported as "cannot check" via a warning instead.
                    if states.is_empty() {
                        issues.push(FieldIssue {
                            field: value.name.clone(),
                            code: "scripted_format".into(),
                            severity: "warning".into(),
                            message: format!(
                                "'{}' declares no radio appearance states; the value cannot be verified against the file.",
                                value.name
                            ),
                        });
                    } else if !states.iter().any(|state| state == raw) {
                        issues.push(FieldIssue {
                            field: value.name.clone(),
                            code: "option_not_in_list".into(),
                            severity: "error".into(),
                            message: format!(
                                "'{raw}' is not a declared option of '{}' (declared: {}).",
                                value.name,
                                states.join(", ")
                            ),
                        });
                    }
                }
            }
            "choice" => {
                let selected: Vec<String> = if !value.values.is_empty() {
                    value.values.clone()
                } else if value.value.is_empty() {
                    Vec::new()
                } else {
                    vec![value.value.clone()]
                };
                if node.ff & FLAG_MULTI_SELECT == 0 && selected.len() > 1 {
                    issues.push(FieldIssue {
                        field: value.name.clone(),
                        code: "multi_select_not_allowed".into(),
                        severity: "error".into(),
                        message: format!("'{}' does not allow multiple selections.", value.name),
                    });
                }
                if node.ff & FLAG_EDIT == 0 {
                    for entry in &selected {
                        if !node.options.iter().any(|option| &option.value == entry) {
                            issues.push(FieldIssue {
                                field: value.name.clone(),
                                code: "option_not_in_list".into(),
                                severity: "error".into(),
                                message: format!(
                                    "'{entry}' is not in the option list of '{}' ({}).",
                                    value.name,
                                    node.options
                                        .iter()
                                        .map(|option| option.value.as_str())
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                ),
                            });
                        }
                    }
                }
            }
            "pushbutton" | "signature" if (!value.value.is_empty() || !value.values.is_empty()) => {
                issues.push(FieldIssue {
                    field: value.name.clone(),
                    code: "not_fillable".into(),
                    severity: "error".into(),
                    message: format!("'{}' is a {} field and cannot take a value.", value.name, field_type),
                });
            }
            _ => {}
        }
    }
    issues
}

/// Heuristic date/number checks driven by the field name or tooltip.
///
/// These never run scripts; a value that does not look like a date/number is
/// only a `warning`, because the name is a guess, not a contract.
fn check_name_based_format(doc: &Document, node: &FieldNode, name: &str, text: &str, issues: &mut Vec<FieldIssue>) {
    let tooltip = dict_text(doc, &node.dict, b"TU").unwrap_or_default();
    let hint = format!("{} {}", name, tooltip).to_lowercase();
    let date_hint = ["date", "tarih", "birth", "dogum", "doğum", "validuntil", "expiry", "geçerlilik"]
        .iter()
        .any(|needle| hint.contains(needle));
    let number_hint =
        ["amount", "total", "price", "tutar", "fiyat", "toplam", "number", "sayı", "sayi", "quantity", "adet"]
            .iter()
            .any(|needle| hint.contains(needle));
    if date_hint && !looks_like_date(text) {
        issues.push(FieldIssue {
            field: name.to_string(),
            code: "invalid_date".into(),
            severity: "warning".into(),
            message: format!(
                "'{text}' does not look like a date; the field name suggests one (checked without scripts)."
            ),
        });
    } else if number_hint && !looks_like_number(text) {
        issues.push(FieldIssue {
            field: name.to_string(),
            code: "invalid_number".into(),
            severity: "warning".into(),
            message: format!(
                "'{text}' does not look like a number; the field name suggests one (checked without scripts)."
            ),
        });
    }
}

/// ISO (`yyyy-mm-dd`), dotted/slashed day-month-year (both orders), and
/// compact `yyyymmdd` - the common shapes, with range checks.
fn looks_like_date(value: &str) -> bool {
    // ISO date-times are accepted on their date part; the time part is not
    // validated because nothing here executes a format script.
    let text = value.trim().split(['T', 't', ' ']).next().unwrap_or(value.trim());
    if text.is_empty() {
        return false;
    }
    let separators = ['.', '/', '-'];
    for separator in separators {
        let parts: Vec<&str> = text.split(separator).collect();
        if parts.len() == 3 && parts.iter().all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())) {
            let numbers: Vec<u32> = parts.iter().filter_map(|part| part.parse::<u32>().ok()).collect();
            if numbers.len() != 3 {
                continue;
            }
            let plausible =
                |year: u32, month: u32, day: u32| (1..=12).contains(&month) && (1..=31).contains(&day) && year <= 9999;
            let (a, b, c) = (numbers[0], numbers[1], numbers[2]);
            // y-m-d or d-m-y / m-d-y; accept when either reading is plausible.
            if plausible(a, b, c) || plausible(c, b, a) || plausible(c, a, b) {
                return true;
            }
        }
    }
    if text.len() == 8 && text.chars().all(|c| c.is_ascii_digit()) {
        let year: u32 = text[0..4].parse().unwrap_or(0);
        let month: u32 = text[4..6].parse().unwrap_or(0);
        let day: u32 = text[6..8].parse().unwrap_or(0);
        return (1..=12).contains(&month) && (1..=31).contains(&day) && year <= 9999;
    }
    false
}

/// Accepts plain numbers with either decimal separator, optional sign, and
/// dot/comma thousands groups. Deliberately conservative.
fn looks_like_number(value: &str) -> bool {
    let text = value.trim().replace(' ', "");
    if text.is_empty() {
        return false;
    }
    let unsigned = text.trim_start_matches(['+', '-']);
    if unsigned.is_empty() {
        return false;
    }
    if unsigned.matches(['.', ',']).count() <= 1 {
        return unsigned.chars().filter(|c| *c != '.' && *c != ',').all(|c| c.is_ascii_digit())
            && unsigned.chars().any(|c| c.is_ascii_digit());
    }
    // Thousands groups: 1.234.567 or 1,234,567 (consistent separator).
    let (separator, others): (char, &[char]) =
        if unsigned.contains('.') { ('.', &['.', ',']) } else { (',', &['.', ',']) };
    let parts: Vec<&str> = unsigned.split(separator).collect();
    !parts.is_empty()
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.chars().all(|c| c.is_ascii_digit())
                && !others.iter().any(|other| part.contains(*other))
        })
}

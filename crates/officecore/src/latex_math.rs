//! Lightweight LaTeX math to readable Unicode converter for PDF/text exports.

fn read_group(chars: &[char], mut i: usize) -> (String, usize) {
    while i < chars.len() && chars[i] == ' ' {
        i += 1;
    }
    if i >= chars.len() {
        return (String::new(), i);
    }
    if chars[i] != '{' {
        return (chars[i].to_string(), i + 1);
    }
    let mut depth = 0usize;
    let start = i + 1;
    while i < chars.len() {
        match chars[i] {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return (chars[start..i].iter().collect(), i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    (chars[start..].iter().collect(), chars.len())
}

pub(crate) fn symbol(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" | "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" => "θ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "pi" => "π",
        "rho" => "ρ",
        "sigma" => "σ",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" | "varphi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        "pm" => "±",
        "mp" => "∓",
        "times" => "×",
        "cdot" => "·",
        "div" => "÷",
        "leq" | "le" => "≤",
        "geq" | "ge" => "≥",
        "neq" | "ne" => "≠",
        "approx" => "≈",
        "equiv" => "≡",
        "infty" => "∞",
        "sum" => "∑",
        "prod" => "∏",
        "int" => "∫",
        "partial" => "∂",
        "nabla" => "∇",
        "to" | "rightarrow" => "→",
        "leftarrow" => "←",
        "Rightarrow" => "⇒",
        "Leftrightarrow" => "⇔",
        "forall" => "∀",
        "exists" => "∃",
        "in" => "∈",
        "notin" => "∉",
        "subset" => "⊂",
        "subseteq" => "⊆",
        "cup" => "∪",
        "cap" => "∩",
        "emptyset" => "∅",
        "dots" | "ldots" => "…",
        "cdots" => "⋯",
        "quad" => "  ",
        "qquad" => "    ",
        _ => return None,
    })
}

/// Inverse mapping from common math Unicode glyphs back to LaTeX commands.
pub(crate) fn unicode_to_latex(ch: char) -> Option<&'static str> {
    Some(match ch {
        'α' => r"\alpha",
        'β' => r"\beta",
        'γ' => r"\gamma",
        'δ' => r"\delta",
        'ε' => r"\epsilon",
        'ζ' => r"\zeta",
        'η' => r"\eta",
        'θ' => r"\theta",
        'ι' => r"\iota",
        'κ' => r"\kappa",
        'λ' => r"\lambda",
        'μ' => r"\mu",
        'ν' => r"\nu",
        'ξ' => r"\xi",
        'π' => r"\pi",
        'ρ' => r"\rho",
        'σ' => r"\sigma",
        'τ' => r"\tau",
        'υ' => r"\upsilon",
        'φ' => r"\phi",
        'χ' => r"\chi",
        'ψ' => r"\psi",
        'ω' => r"\omega",
        'Γ' => r"\Gamma",
        'Δ' => r"\Delta",
        'Θ' => r"\Theta",
        'Λ' => r"\Lambda",
        'Ξ' => r"\Xi",
        'Π' => r"\Pi",
        'Σ' => r"\Sigma",
        'Φ' => r"\Phi",
        'Ψ' => r"\Psi",
        'Ω' => r"\Omega",
        '±' => r"\pm",
        '∓' => r"\mp",
        '×' => r"\times",
        '·' => r"\cdot",
        '÷' => r"\div",
        '≤' => r"\leq",
        '≥' => r"\geq",
        '≠' => r"\neq",
        '≈' => r"\approx",
        '≡' => r"\equiv",
        '∞' => r"\infty",
        '∑' => r"\sum",
        '∏' => r"\prod",
        '∫' => r"\int",
        '∂' => r"\partial",
        '∇' => r"\nabla",
        '→' => r"\to",
        '←' => r"\leftarrow",
        '⇒' => r"\Rightarrow",
        '⇔' => r"\Leftrightarrow",
        '∀' => r"\forall",
        '∃' => r"\exists",
        '∈' => r"\in",
        '∉' => r"\notin",
        '⊂' => r"\subset",
        '⊆' => r"\subseteq",
        '∪' => r"\cup",
        '∩' => r"\cap",
        '∅' => r"\emptyset",
        '…' => r"\dots",
        '⋯' => r"\cdots",
        _ => return None,
    })
}

fn superscript_char(ch: char) -> Option<char> {
    Some(match ch {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4' => '⁴',
        '5' => '⁵',
        '6' => '⁶',
        '7' => '⁷',
        '8' => '⁸',
        '9' => '⁹',
        '+' => '⁺',
        '-' => '⁻',
        '=' => '⁼',
        '(' => '⁽',
        ')' => '⁾',
        'n' => 'ⁿ',
        'i' => 'ⁱ',
        _ => return None,
    })
}

fn subscript_char(ch: char) -> Option<char> {
    Some(match ch {
        '0' => '₀',
        '1' => '₁',
        '2' => '₂',
        '3' => '₃',
        '4' => '₄',
        '5' => '₅',
        '6' => '₆',
        '7' => '₇',
        '8' => '₈',
        '9' => '₉',
        '+' => '₊',
        '-' => '₋',
        '=' => '₌',
        '(' => '₍',
        ')' => '₎',
        _ => return None,
    })
}

fn map_script(value: &str, mapper: fn(char) -> Option<char>, prefix: char) -> String {
    let mut mapped = String::with_capacity(value.len());
    for ch in value.chars() {
        match mapper(ch) {
            Some(c) => mapped.push(c),
            None => return format!("{prefix}({value})"),
        }
    }
    mapped
}

/// Converts a LaTeX math expression into readable plain Unicode text.
pub fn latex_to_unicode(latex: &str) -> String {
    let chars: Vec<char> = latex.chars().collect();
    let mut out = String::with_capacity(latex.len());
    let mut i = 0usize;
    while i < chars.len() {
        match chars[i] {
            '\\' => {
                let mut end = i + 1;
                while end < chars.len() && chars[end].is_ascii_alphabetic() {
                    end += 1;
                }
                if end == i + 1 {
                    if let Some(&next) = chars.get(i + 1) {
                        out.push(next);
                    }
                    i += 2;
                    continue;
                }
                let cmd: String = chars[i + 1..end].iter().collect();
                match cmd.as_str() {
                    "left" | "right" => i = end,
                    "frac" | "dfrac" => {
                        let (num, after_num) = read_group(&chars, end);
                        let (den, after_den) = read_group(&chars, after_num);
                        out.push_str(&format!("({})/({})", latex_to_unicode(&num), latex_to_unicode(&den)));
                        i = after_den;
                    }
                    "sqrt" => {
                        let (arg, after) = read_group(&chars, end);
                        out.push_str(&format!("√({})", latex_to_unicode(&arg)));
                        i = after;
                    }
                    "text" | "mathrm" | "mathbf" => {
                        let (arg, after) = read_group(&chars, end);
                        out.push_str(&arg);
                        i = after;
                    }
                    other => {
                        out.push_str(symbol(other).unwrap_or(other));
                        i = end;
                    }
                }
            }
            '^' => {
                let (arg, after) = read_group(&chars, i + 1);
                let inner = latex_to_unicode(&arg);
                out.push_str(&map_script(&inner, superscript_char, '^'));
                i = after;
            }
            '_' => {
                let (arg, after) = read_group(&chars, i + 1);
                let inner = latex_to_unicode(&arg);
                out.push_str(&map_script(&inner, subscript_char, '_'));
                i = after;
            }
            '{' | '}' => i += 1,
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

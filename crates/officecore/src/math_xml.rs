//! LaTeX ↔ OOXML OMML (`<m:oMathPara>`) and ODF MathML (`<math:math>`) round-trip.

use crate::latex_math::symbol;
use crate::xml::escape_text;

pub use crate::math_xml_read::{mathml_to_latex, omml_to_latex};

#[derive(Debug, Clone)]
enum MathNode {
    Text(String),
    Frac(Vec<MathNode>, Vec<MathNode>),
    Sqrt(Option<Vec<MathNode>>, Vec<MathNode>),
    Sup(Vec<MathNode>, Vec<MathNode>),
    Sub(Vec<MathNode>, Vec<MathNode>),
    SubSup(Vec<MathNode>, Vec<MathNode>, Vec<MathNode>),
}

fn skip_spaces(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    i
}

fn read_group(chars: &[char], i: usize, open: char, close: char) -> (String, usize) {
    let i = skip_spaces(chars, i);
    if i >= chars.len() {
        return (String::new(), i);
    }
    if chars[i] != open {
        return (chars[i].to_string(), i + 1);
    }
    let mut depth = 0usize;
    let start = i + 1;
    let mut pos = i;
    while pos < chars.len() {
        if chars[pos] == open {
            depth += 1;
        } else if chars[pos] == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return (chars[start..pos].iter().collect(), pos + 1);
            }
        }
        pos += 1;
    }
    (chars[start..].iter().collect(), chars.len())
}

fn push_text(nodes: &mut Vec<MathNode>, buf: &mut String) {
    if !buf.is_empty() {
        nodes.push(MathNode::Text(std::mem::take(buf)));
    }
}

fn parse_atom(chars: &[char], i: usize) -> (Option<Vec<MathNode>>, usize) {
    let i = skip_spaces(chars, i);
    if i >= chars.len() {
        return (None, i);
    }
    if chars[i] == '{' {
        let (inner, next) = read_group(chars, i, '{', '}');
        return (Some(parse_latex(&inner)), next);
    }
    if chars[i] == '\\' {
        let mut end = i + 1;
        while end < chars.len() && chars[end].is_ascii_alphabetic() {
            end += 1;
        }
        if end == i + 1 {
            return if let Some(&ch) = chars.get(i + 1) {
                (Some(vec![MathNode::Text(ch.to_string())]), i + 2)
            } else {
                (None, end)
            };
        }
        let cmd: String = chars[i + 1..end].iter().collect();
        match cmd.as_str() {
            "left" | "right" => return (Some(Vec::new()), end),
            "frac" | "dfrac" => {
                let (num, after_num) = read_group(chars, end, '{', '}');
                let (den, after_den) = read_group(chars, after_num, '{', '}');
                return (Some(vec![MathNode::Frac(parse_latex(&num), parse_latex(&den))]), after_den);
            }
            "sqrt" => {
                let probe = skip_spaces(chars, end);
                let (deg, arg_start) = if chars.get(probe) == Some(&'[') {
                    let (d, next) = read_group(chars, probe, '[', ']');
                    (Some(parse_latex(&d)), next)
                } else {
                    (None, end)
                };
                let (arg, after) = read_group(chars, arg_start, '{', '}');
                return (Some(vec![MathNode::Sqrt(deg, parse_latex(&arg))]), after);
            }
            "text" | "mathrm" | "mathbf" => {
                let (arg, after) = read_group(chars, end, '{', '}');
                return (Some(vec![MathNode::Text(arg)]), after);
            }
            other => {
                let text = symbol(other).unwrap_or(other).to_string();
                return (Some(vec![MathNode::Text(text)]), end);
            }
        }
    }
    (Some(vec![MathNode::Text(chars[i].to_string())]), i + 1)
}

fn parse_latex(input: &str) -> Vec<MathNode> {
    let chars: Vec<char> = input.chars().collect();
    let mut nodes: Vec<MathNode> = Vec::new();
    let mut buf = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '^' || ch == '_' {
            let base = if !buf.is_empty() {
                if buf.chars().count() > 1 {
                    let last = buf.pop().unwrap_or_default();
                    push_text(&mut nodes, &mut buf);
                    vec![MathNode::Text(last.to_string())]
                } else {
                    vec![MathNode::Text(std::mem::take(&mut buf))]
                }
            } else if let Some(prev) = nodes.pop() {
                vec![prev]
            } else {
                vec![MathNode::Text(String::new())]
            };
            let mut sub: Option<Vec<MathNode>> = None;
            let mut sup: Option<Vec<MathNode>> = None;
            let mut pos = i;
            while pos < chars.len() && (chars[pos] == '_' || chars[pos] == '^') {
                let is_sup = chars[pos] == '^';
                let (arg, next) = read_group(&chars, pos + 1, '{', '}');
                let parsed = parse_latex(&arg);
                if is_sup {
                    sup = Some(parsed);
                } else {
                    sub = Some(parsed);
                }
                pos = skip_spaces(&chars, next);
            }
            match (sub, sup) {
                (Some(s), Some(p)) => nodes.push(MathNode::SubSup(base, s, p)),
                (Some(s), None) => nodes.push(MathNode::Sub(base, s)),
                (None, Some(p)) => nodes.push(MathNode::Sup(base, p)),
                (None, None) => {}
            }
            i = pos;
            continue;
        }
        if ch == '\\' || ch == '{' {
            push_text(&mut nodes, &mut buf);
            let (atom, next) = parse_atom(&chars, i);
            if let Some(items) = atom {
                nodes.extend(items);
            }
            i = next;
            continue;
        }
        if ch == '}' {
            i += 1;
            continue;
        }
        buf.push(ch);
        i += 1;
    }
    push_text(&mut nodes, &mut buf);
    nodes
}

fn omml_nodes(nodes: &[MathNode]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            MathNode::Text(text) => {
                if !text.is_empty() {
                    out.push_str(&format!("<m:r><m:t xml:space=\"preserve\">{}</m:t></m:r>", escape_text(text)));
                }
            }
            MathNode::Frac(num, den) => {
                out.push_str(&format!(
                    "<m:f><m:num>{}</m:num><m:den>{}</m:den></m:f>",
                    omml_nodes(num),
                    omml_nodes(den)
                ));
            }
            MathNode::Sqrt(deg, arg) => match deg {
                Some(d) => out.push_str(&format!(
                    "<m:rad><m:deg>{}</m:deg><m:e>{}</m:e></m:rad>",
                    omml_nodes(d),
                    omml_nodes(arg)
                )),
                None => out.push_str(&format!(
                    "<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e>{}</m:e></m:rad>",
                    omml_nodes(arg)
                )),
            },
            MathNode::Sup(base, sup) => {
                out.push_str(&format!(
                    "<m:sSup><m:e>{}</m:e><m:sup>{}</m:sup></m:sSup>",
                    omml_nodes(base),
                    omml_nodes(sup)
                ));
            }
            MathNode::Sub(base, sub) => {
                out.push_str(&format!(
                    "<m:sSub><m:e>{}</m:e><m:sub>{}</m:sub></m:sSub>",
                    omml_nodes(base),
                    omml_nodes(sub)
                ));
            }
            MathNode::SubSup(base, sub, sup) => {
                out.push_str(&format!(
                    "<m:sSubSup><m:e>{}</m:e><m:sub>{}</m:sub><m:sup>{}</m:sup></m:sSubSup>",
                    omml_nodes(base),
                    omml_nodes(sub),
                    omml_nodes(sup)
                ));
            }
        }
    }
    out
}

/// Converts a LaTeX math expression into an OOXML `<m:oMathPara>` element.
pub fn latex_to_omml(latex: &str) -> String {
    let nodes = parse_latex(latex.trim());
    format!("<m:oMathPara><m:oMath>{}</m:oMath></m:oMathPara>", omml_nodes(&nodes))
}

fn mathml_nodes(nodes: &[MathNode]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            MathNode::Text(text) => {
                let mut buf = String::new();
                for ch in text.chars() {
                    if ch.is_whitespace() {
                        continue;
                    }
                    if ch.is_ascii_digit() || ch == '.' {
                        buf.push(ch);
                        continue;
                    }
                    if !buf.is_empty() {
                        out.push_str(&format!("<math:mn>{}</math:mn>", escape_text(&buf)));
                        buf.clear();
                    }
                    let tag = if ch.is_alphabetic() { "mi" } else { "mo" };
                    out.push_str(&format!("<math:{tag}>{}</math:{tag}>", escape_text(&ch.to_string())));
                }
                if !buf.is_empty() {
                    out.push_str(&format!("<math:mn>{}</math:mn>", escape_text(&buf)));
                }
            }
            MathNode::Frac(num, den) => {
                out.push_str(&format!(
                    "<math:mfrac><math:mrow>{}</math:mrow><math:mrow>{}</math:mrow></math:mfrac>",
                    mathml_nodes(num),
                    mathml_nodes(den)
                ));
            }
            MathNode::Sqrt(deg, arg) => match deg {
                Some(d) => out.push_str(&format!(
                    "<math:mroot><math:mrow>{}</math:mrow><math:mrow>{}</math:mrow></math:mroot>",
                    mathml_nodes(arg),
                    mathml_nodes(d)
                )),
                None => out.push_str(&format!("<math:msqrt><math:mrow>{}</math:mrow></math:msqrt>", mathml_nodes(arg))),
            },
            MathNode::Sup(base, sup) => {
                out.push_str(&format!(
                    "<math:msup><math:mrow>{}</math:mrow><math:mrow>{}</math:mrow></math:msup>",
                    mathml_nodes(base),
                    mathml_nodes(sup)
                ));
            }
            MathNode::Sub(base, sub) => {
                out.push_str(&format!(
                    "<math:msub><math:mrow>{}</math:mrow><math:mrow>{}</math:mrow></math:msub>",
                    mathml_nodes(base),
                    mathml_nodes(sub)
                ));
            }
            MathNode::SubSup(base, sub, sup) => {
                out.push_str(&format!(
                    "<math:msubsup><math:mrow>{}</math:mrow><math:mrow>{}</math:mrow><math:mrow>{}</math:mrow></math:msubsup>",
                    mathml_nodes(base),
                    mathml_nodes(sub),
                    mathml_nodes(sup)
                ));
            }
        }
    }
    out
}

/// Converts a LaTeX math expression into an ODF/MathML `<math:math>` element.
pub fn latex_to_mathml(latex: &str) -> String {
    let nodes = parse_latex(latex.trim());
    format!(
        "<math:math xmlns:math=\"http://www.w3.org/1998/Math/MathML\" display=\"block\"><math:mrow>{}</math:mrow></math:math>",
        mathml_nodes(&nodes)
    )
}

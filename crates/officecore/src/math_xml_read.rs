use crate::latex_math::unicode_to_latex;
use crate::xml::XmlNode;

fn unmap_unicode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if let Some(cmd) = unicode_to_latex(ch) {
            if out.ends_with(|c: char| c.is_ascii_alphabetic()) {
                out.push(' ');
            }
            out.push_str(cmd);
        } else {
            out.push(ch);
        }
    }
    out
}

fn omml_children(node: &XmlNode) -> String {
    let mut out = String::new();
    for child in &node.children {
        out.push_str(&omml_to_latex(child));
    }
    out
}

/// Converts an OOXML `m:oMathPara` or `m:oMath` node back into LaTeX.
pub fn omml_to_latex(node: &XmlNode) -> String {
    match node.local_name() {
        "oMathPara" | "oMath" | "e" | "num" | "den" | "sup" | "sub" | "deg" => omml_children(node),
        "r" => node
            .children
            .iter()
            .filter(|child| child.local_name() == "t")
            .map(|child| unmap_unicode(&child.deep_text()))
            .collect::<Vec<_>>()
            .join(""),
        "t" => unmap_unicode(&node.deep_text()),
        "f" => {
            let num = node.child("num").map(omml_to_latex).unwrap_or_default();
            let den = node.child("den").map(omml_to_latex).unwrap_or_default();
            format!(r"\frac{{{num}}}{{{den}}}")
        }
        "rad" => {
            let arg = node.child("e").map(omml_to_latex).unwrap_or_default();
            let deg = node.child("deg").map(omml_to_latex).unwrap_or_default();
            if deg.trim().is_empty() {
                format!(r"\sqrt{{{arg}}}")
            } else {
                format!(r"\sqrt[{deg}]{{{arg}}}")
            }
        }
        "sSup" => {
            let e = node.child("e").map(omml_to_latex).unwrap_or_default();
            let sup = node.child("sup").map(omml_to_latex).unwrap_or_default();
            format!("{e}^{{{sup}}}")
        }
        "sSub" => {
            let e = node.child("e").map(omml_to_latex).unwrap_or_default();
            let sub = node.child("sub").map(omml_to_latex).unwrap_or_default();
            format!("{e}_{{{sub}}}")
        }
        "sSubSup" => {
            let e = node.child("e").map(omml_to_latex).unwrap_or_default();
            let sub = node.child("sub").map(omml_to_latex).unwrap_or_default();
            let sup = node.child("sup").map(omml_to_latex).unwrap_or_default();
            format!("{e}_{{{sub}}}^{{{sup}}}")
        }
        "d" => {
            let inner = node.child("e").map(omml_to_latex).unwrap_or_default();
            format!("({inner})")
        }
        "nary" => {
            let sub = node.child("sub").map(omml_to_latex).unwrap_or_default();
            let sup = node.child("sup").map(omml_to_latex).unwrap_or_default();
            let e = node.child("e").map(omml_to_latex).unwrap_or_default();
            let mut out = String::from(r"\sum");
            if !sub.is_empty() {
                out.push_str(&format!("_{{{sub}}}"));
            }
            if !sup.is_empty() {
                out.push_str(&format!("^{{{sup}}}"));
            }
            out.push_str(&e);
            out
        }
        _ => omml_children(node),
    }
}

fn mathml_children(node: &XmlNode) -> String {
    let mut out = String::new();
    for child in &node.children {
        out.push_str(&mathml_to_latex(child));
    }
    out
}

/// Converts an ODF/MathML `<math:math>` node back into LaTeX.
pub fn mathml_to_latex(node: &XmlNode) -> String {
    match node.local_name() {
        "math" | "semantics" | "mrow" => mathml_children(node),
        "mi" | "mn" | "mo" | "mtext" => unmap_unicode(node.deep_text().trim()),
        "mfrac" => {
            let num = node.children.first().map(mathml_to_latex).unwrap_or_default();
            let den = node.children.get(1).map(mathml_to_latex).unwrap_or_default();
            format!(r"\frac{{{num}}}{{{den}}}")
        }
        "msqrt" => format!(r"\sqrt{{{}}}", mathml_children(node)),
        "mroot" => {
            let arg = node.children.first().map(mathml_to_latex).unwrap_or_default();
            let deg = node.children.get(1).map(mathml_to_latex).unwrap_or_default();
            format!(r"\sqrt[{deg}]{{{arg}}}")
        }
        "msup" => {
            let base = node.children.first().map(mathml_to_latex).unwrap_or_default();
            let sup = node.children.get(1).map(mathml_to_latex).unwrap_or_default();
            format!("{base}^{{{sup}}}")
        }
        "msub" => {
            let base = node.children.first().map(mathml_to_latex).unwrap_or_default();
            let sub = node.children.get(1).map(mathml_to_latex).unwrap_or_default();
            format!("{base}_{{{sub}}}")
        }
        "msubsup" => {
            let base = node.children.first().map(mathml_to_latex).unwrap_or_default();
            let sub = node.children.get(1).map(mathml_to_latex).unwrap_or_default();
            let sup = node.children.get(2).map(mathml_to_latex).unwrap_or_default();
            format!("{base}_{{{sub}}}^{{{sup}}}")
        }
        "annotation" => String::new(),
        _ => mathml_children(node),
    }
}

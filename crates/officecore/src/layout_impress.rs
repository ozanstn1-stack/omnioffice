//! Impress PDF export with clickable external/internal slide hyperlinks
//! and Speaker Notes handout mode (`deck_to_pdf_with_notes`).

use crate::layout::draw_slide_table;
use crate::model::*;
use crate::pdfcanvas::{parse_hex, Canvas, FontSet, Rgb, TextStyle};

pub use crate::layout_impress_notes::{deck_to_handout_pdf, deck_to_pdf, deck_to_pdf_with_notes};

pub(crate) struct SlideRenderContext<'a> {
    pub slide_number: u32,
    pub footer: Option<&'a SlideFooter>,
}

pub(crate) fn collect_slide_objects(deck: &Deck, slide: &Slide) -> Vec<SlideObject> {
    let slide_roles: Vec<&str> = slide.objects.iter().filter_map(|o| o.placeholder.as_deref()).collect();
    let mut inherited = deck.inherited_objects(slide);
    inherited.retain(|o| match o.placeholder.as_deref() {
        Some(role) => !slide_roles.contains(&role),
        None => true,
    });
    let mut master: Vec<SlideObject> = inherited.iter().filter(|o| o.id.starts_with("master:")).cloned().collect();
    let mut layout: Vec<SlideObject> = inherited.iter().filter(|o| o.id.starts_with("layout:")).cloned().collect();
    master.sort_by_key(|o| o.z);
    layout.sort_by_key(|o| o.z);
    let mut objects = master;
    objects.extend(layout);
    let mut own: Vec<SlideObject> = slide.objects.clone();
    own.sort_by_key(|o| o.z);
    objects.extend(own);
    objects
}

pub(crate) fn theme_background(deck: &Deck) -> Rgb {
    if let Some(rgb) = deck.custom_theme.as_ref().and_then(|c| c.background.as_deref()).and_then(parse_hex) {
        return rgb;
    }
    match deck.theme.as_str() {
        "dark" => Rgb(15, 23, 42),
        "business" => Rgb(248, 250, 252),
        "modern" => Rgb(255, 255, 255),
        "education" => Rgb(254, 252, 232),
        _ => Rgb(255, 255, 255),
    }
}

pub(crate) fn placeholder_text(placeholder: &str, context: &SlideRenderContext<'_>) -> Option<String> {
    let footer = context.footer.filter(|footer| footer.enabled)?;
    match placeholder {
        "slideNumber" => Some(context.slide_number.to_string()),
        "footer" if footer.show_text => Some(footer.text.clone()),
        "date" if footer.show_date => Some(footer.date_text.clone()),
        _ => None,
    }
}

fn frame_with_value(frame: &TextFrame, value: &str) -> TextFrame {
    let mut resolved = frame.clone();
    match resolved.paragraphs.first_mut() {
        Some(first) => {
            first.text = value.to_string();
            first.runs.clear();
            for extra in resolved.paragraphs.iter_mut().skip(1) {
                extra.text.clear();
                extra.runs.clear();
            }
        }
        None => resolved.paragraphs.push(TextParagraph { text: value.to_string(), ..Default::default() }),
    }
    resolved
}

pub(crate) fn draw_slide_object(
    canvas: &mut Canvas<'_>,
    object: &SlideObject,
    slide_height: f64,
    fonts: &FontSet,
    context: &SlideRenderContext<'_>,
    slide_pending: &mut Vec<(f64, f64, f64, f64, usize)>,
) {
    let style = object.style.clone().unwrap_or_default();
    let fill = style.fill.as_deref().and_then(parse_hex);
    let stroke = style.stroke.as_deref().and_then(parse_hex).map(|c| (c, style.stroke_width_pt.max(0.5)));
    let opacity = if style.opacity > 0.0 { style.opacity } else { 1.0 };
    let is_footer = matches!(object.placeholder.as_deref(), Some("footer" | "date" | "slideNumber"));
    canvas.save();
    if object.rotation.abs() > 0.01 {
        let (cx, cy) = (object.x + object.w / 2.0, object.y + object.h / 2.0);
        let (sin, cos) = object.rotation.to_radians().sin_cos();
        let (px, py) = (cx, slide_height - cy);
        canvas.page.ops.push_str(&format!(
            "q\n{cos:.5} {sin:.5} {:.5} {cos:.5} {:.2} {:.2} cm\n",
            -sin,
            px - cos * px + sin * py,
            py - sin * px - cos * py
        ));
    }
    if is_footer {
        canvas.begin_pagination_artifact("Footer");
    }
    match object.kind.as_str() {
        "ellipse" => canvas.ellipse(object.x, object.y, object.w, object.h, fill, stroke),
        "line" | "arrow" => {
            let line = object.line.clone().unwrap_or_default();
            let color = fill.or(stroke.map(|(c, _)| c)).unwrap_or(Rgb(30, 41, 59));
            let width = if style.stroke_width_pt > 0.0 { style.stroke_width_pt } else { 2.0 };
            let (x2, y2) = (object.x + line.x2, object.y + line.y2);
            canvas.line(object.x, object.y, x2, y2, color, width, &line.dash);
            if line.end_arrow {
                draw_arrow_head(canvas, object.x, object.y, x2, y2, color, width);
            }
            if line.begin_arrow {
                draw_arrow_head(canvas, x2, y2, object.x, object.y, color, width);
            }
        }
        "rect" => {
            if style.corner_radius_pt > 0.5 {
                canvas.rounded_rect(object.x, object.y, object.w, object.h, style.corner_radius_pt, fill, stroke);
            } else {
                if let Some(c) = fill {
                    canvas.fill_rect(object.x, object.y, object.w, object.h, c, opacity);
                }
                if let Some((c, w)) = stroke {
                    canvas.stroke_rect(object.x, object.y, object.w, object.h, c, w);
                }
            }
        }
        "image" => {
            if let Some(image) = &object.image {
                let bytes = image.bytes();
                if !bytes.is_empty() {
                    if !is_footer {
                        canvas.begin_marked("Figure", (!image.alt.trim().is_empty()).then_some(image.alt.as_str()));
                    }
                    if let Some(crop) =
                        image.crop.as_ref().filter(|c| c.left > 0.0 || c.top > 0.0 || c.right > 0.0 || c.bottom > 0.0)
                    {
                        let (vw, vh) =
                            ((1.0 - crop.left - crop.right).max(0.02), (1.0 - crop.top - crop.bottom).max(0.02));
                        let (fw, fh) = (object.w / vw, object.h / vh);
                        canvas.clip_rect(object.x, object.y, object.w, object.h);
                        canvas.image(object.x - crop.left * fw, object.y - crop.top * fh, fw, fh, &bytes, &image.mime);
                        canvas.restore();
                    } else {
                        canvas.image(object.x, object.y, object.w, object.h, &bytes, &image.mime);
                    }
                    if !is_footer {
                        canvas.end_marked();
                    }
                }
            }
        }
        "table" => {
            if let Some(table) = &object.table {
                draw_slide_table(canvas, object, table, fonts, !is_footer);
            }
        }
        "chart" => {
            if let Some(chart) = &object.chart {
                let alt = if chart.title.trim().is_empty() { Some("Chart") } else { Some(chart.title.as_str()) };
                if !is_footer {
                    canvas.begin_marked("Figure", alt);
                }
                crate::pdfchart::draw_chart(
                    canvas,
                    fonts,
                    crate::pdfchart::ChartRect { x: object.x, y: object.y, w: object.w, h: object.h },
                    chart,
                    None,
                );
                if !is_footer {
                    canvas.end_marked();
                }
            }
        }
        _ => {}
    }
    let text_tag = match object.placeholder.as_deref() {
        Some("title") => "H1",
        Some("subtitle") => "H2",
        _ => "P",
    };
    let resolved = object.placeholder.as_deref().and_then(|role| placeholder_text(role, context));
    if let Some(frame) = &object.text {
        let has_text = resolved.is_some()
            || frame
                .paragraphs
                .iter()
                .any(|p| !p.text.trim().is_empty() || p.runs.iter().any(|r| !r.text.trim().is_empty()));
        if !is_footer && has_text {
            canvas.begin_marked(text_tag, None);
        }
        let effective = resolved.as_ref().map(|v| frame_with_value(frame, v));
        draw_text_frame(canvas, object, effective.as_ref().unwrap_or(frame), fonts, slide_pending);
        if !is_footer && has_text {
            canvas.end_marked();
        }
    } else if let Some(value) = &resolved {
        let frame = TextFrame {
            paragraphs: vec![TextParagraph { text: value.clone(), ..Default::default() }],
            ..Default::default()
        };
        if !is_footer && !value.trim().is_empty() {
            canvas.begin_marked(text_tag, None);
        }
        draw_text_frame(canvas, object, &frame, fonts, slide_pending);
        if !is_footer && !value.trim().is_empty() {
            canvas.end_marked();
        }
    }
    if is_footer {
        canvas.end_artifact();
    }
    if object.rotation.abs() > 0.01 {
        canvas.page.ops.push_str("Q\n");
    }
    canvas.restore();
}

fn draw_arrow_head(canvas: &mut Canvas<'_>, x1: f64, y1: f64, x2: f64, y2: f64, color: Rgb, width: f64) {
    let angle = (y2 - y1).atan2(x2 - x1);
    let size = (width * 4.0).max(6.0);
    let l = (x2 - angle.cos() * size + angle.sin() * size * 0.5, y2 - angle.sin() * size - angle.cos() * size * 0.5);
    let r = (x2 - angle.cos() * size - angle.sin() * size * 0.5, y2 - angle.sin() * size + angle.cos() * size * 0.5);
    canvas.polygon(&[(x2, y2), l, r], Some(color), None);
}

struct SlideWord {
    text: String,
    style: TextStyle,
    link: Option<String>,
}
struct SlideLine {
    words: Vec<SlideWord>,
    height: f64,
    indent: f64,
}

fn slide_paragraph_style(paragraph: &TextParagraph, frame: &TextFrame) -> TextStyle {
    let size = paragraph.size_pt.or(frame.size_pt).unwrap_or(16.0);
    let color = paragraph
        .color
        .as_deref()
        .and_then(parse_hex)
        .or_else(|| frame.color.as_deref().and_then(parse_hex))
        .unwrap_or(Rgb::BLACK);
    TextStyle {
        size_pt: size,
        bold: paragraph.bold,
        italic: paragraph.italic,
        underline: paragraph.underline,
        color,
        ..Default::default()
    }
}

fn slide_run_style(run: &Run, paragraph: &TextParagraph, frame: &TextFrame, has_link: bool) -> TextStyle {
    let mut style = slide_paragraph_style(paragraph, frame);
    style.bold |= run.bold;
    style.italic |= run.italic;
    style.underline |= run.underline || has_link;
    style.strike = run.strike;
    style.highlight = run.highlight.as_deref().and_then(parse_hex);
    if let Some(size) = run.size_pt {
        style.size_pt = size;
    }
    if let Some(color) = run.color.as_deref().and_then(parse_hex) {
        style.color = color;
    } else if has_link {
        style.color = Rgb(29, 78, 216);
    }
    style
}

fn slide_line_width(fonts: &FontSet, words: &[SlideWord]) -> f64 {
    words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let f = fonts.pick(w.style.bold);
            (if i > 0 { f.advance_pt(" ", w.style.size_pt) } else { 0.0 }) + f.advance_pt(&w.text, w.style.size_pt)
        })
        .sum()
}

fn slide_line_height(fonts: &FontSet, words: &[SlideWord], fallback: f64) -> f64 {
    words.iter().map(|w| fonts.pick(w.style.bold).line_height_pt(w.style.size_pt, 1.2)).fold(fallback, f64::max)
}

fn draw_text_frame(
    canvas: &mut Canvas<'_>,
    object: &SlideObject,
    frame: &TextFrame,
    fonts: &FontSet,
    slide_pending: &mut Vec<(f64, f64, f64, f64, usize)>,
) {
    let padding = 6.0;
    let align = if frame.align.is_empty() { "left" } else { frame.align.as_str() };
    let valign = if frame.valign.is_empty() { "top" } else { frame.valign.as_str() };
    let mut lines: Vec<SlideLine> = Vec::new();
    for paragraph in &frame.paragraphs {
        let indent = paragraph.level as f64 * 18.0;
        let base = slide_paragraph_style(paragraph, frame);
        let fallback_h = fonts.pick(base.bold).line_height_pt(base.size_pt, 1.2);
        let available = (object.w - padding * 2.0 - indent).max(20.0);
        let mut words: Vec<SlideWord> = Vec::new();
        if paragraph.bullet && !paragraph.text.starts_with('•') {
            words.push(SlideWord { text: "• ".into(), style: base.clone(), link: None });
        }
        if paragraph.runs.is_empty() {
            words.extend(paragraph.text.split_whitespace().map(|w| SlideWord {
                text: w.into(),
                style: base.clone(),
                link: None,
            }));
        } else {
            for run in &paragraph.runs {
                let link = run.link.as_deref().and_then(safe_link_target);
                let style = slide_run_style(run, paragraph, frame, link.is_some());
                words.extend(run.text.split_whitespace().map(|w| SlideWord {
                    text: w.into(),
                    style: style.clone(),
                    link: link.clone(),
                }));
            }
        }
        let (mut current, mut cur_w) = (Vec::new(), 0.0);
        for word in words {
            let ww = fonts.pick(word.style.bold).advance_pt(&word.text, word.style.size_pt)
                + fonts.pick(word.style.bold).advance_pt(" ", word.style.size_pt);
            if cur_w + ww > available && !current.is_empty() {
                let h = slide_line_height(fonts, &current, fallback_h);
                lines.push(SlideLine { words: std::mem::take(&mut current), height: h, indent });
                cur_w = 0.0;
            }
            cur_w += ww;
            current.push(word);
        }
        let h = slide_line_height(fonts, &current, fallback_h);
        lines.push(SlideLine { words: current, height: h, indent });
    }
    let total_h: f64 = lines.iter().map(|l| l.height).sum();
    let mut y = match valign {
        "middle" => object.y + (object.h - total_h) / 2.0,
        "bottom" => object.y + object.h - total_h - padding,
        _ => object.y + padding,
    };
    for line in lines {
        if line.words.is_empty() {
            y += line.height;
            continue;
        }
        let width = slide_line_width(fonts, &line.words);
        let available = (object.w - padding * 2.0 - line.indent).max(20.0);
        let mut cursor = match align {
            "center" => object.x + padding + line.indent + (available - width) / 2.0,
            "right" => object.x + padding + line.indent + available - width,
            _ => object.x + padding + line.indent,
        };
        for (i, word) in line.words.iter().enumerate() {
            if i > 0 {
                cursor += fonts.pick(word.style.bold).advance_pt(" ", word.style.size_pt);
            }
            let word_w = fonts.pick(word.style.bold).advance_pt(&word.text, word.style.size_pt);
            canvas.text(cursor, y + word.style.size_pt, &word.text, &word.style);
            if let Some(target) = &word.link {
                if let Some(dest) =
                    target.strip_prefix("#slide-").and_then(|s| s.parse::<usize>().ok()).filter(|&n| n >= 1)
                {
                    slide_pending.push((cursor, y, word_w, line.height, dest));
                } else {
                    canvas.link(cursor, y, word_w, line.height, target);
                }
            }
            cursor += word_w;
        }
        y += line.height;
    }
}

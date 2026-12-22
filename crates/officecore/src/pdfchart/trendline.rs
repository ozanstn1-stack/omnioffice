//! Regression trendline fitting & vector rendering for PDF charts.

use super::cartesian::{value_to_y, AxisScale};
use super::ChartRect;
use crate::model::ChartData;
use crate::pdfcanvas::{Canvas, FontSet, Rgb, TextStyle};

/// Fits linear (`y = mx + b`) or exponential (`y = a * e^(bx)`) trendline over `(x, y)` pairs.
/// Returns `(slope, intercept_or_coeff, r2, is_exp)`.
pub(crate) fn fit_trendline(points: &[(f64, f64)], kind: &str) -> Option<(f64, f64, f64, bool)> {
    let is_exp = match kind {
        "linear" => false,
        "exponential" => true,
        _ => return None,
    };
    let valid: Vec<(f64, f64)> =
        points.iter().copied().filter(|(x, y)| x.is_finite() && y.is_finite() && (!is_exp || *y > 0.0)).collect();
    if valid.len() < 2 {
        return None;
    }
    let n = valid.len() as f64;
    let ys: Vec<f64> = valid.iter().map(|(_, y)| if is_exp { y.ln() } else { *y }).collect();
    let mean_x = valid.iter().map(|(x, _)| *x).sum::<f64>() / n;
    let mean_y = ys.iter().sum::<f64>() / n;
    let mut ss_xx = 0.0;
    let mut ss_xy = 0.0;
    let mut ss_yy = 0.0;
    for ((x, _), y) in valid.iter().zip(ys.iter()) {
        let dx = x - mean_x;
        let dy = y - mean_y;
        ss_xx += dx * dx;
        ss_xy += dx * dy;
        ss_yy += dy * dy;
    }
    if ss_xx == 0.0 {
        return None;
    }
    let slope = ss_xy / ss_xx;
    let intercept = mean_y - slope * mean_x;
    let ss_res: f64 = valid
        .iter()
        .zip(ys.iter())
        .map(|((x, _), y)| {
            let err = y - (slope * x + intercept);
            err * err
        })
        .sum();
    let r2 = if ss_yy == 0.0 { 1.0 } else { (1.0 - ss_res / ss_yy).clamp(0.0, 1.0) };
    let coeff = if is_exp { intercept.exp() } else { intercept };
    Some((slope, coeff, r2, is_exp))
}

/// Draws a dashed trendline for the first series and optional `R²` badge.
pub(crate) fn draw_trendline(
    canvas: &mut Canvas<'_>,
    fonts: &FontSet,
    area: ChartRect,
    chart: &ChartData,
    data_points: &[(f64, f64)],
    x_to_px: impl Fn(f64) -> f64,
    y_scale: AxisScale,
) {
    let Some(kind) = chart.trendline.as_deref() else { return };
    let Some((slope, coeff, r2, is_exp)) = fit_trendline(data_points, kind) else { return };
    let min_x = data_points.iter().map(|(x, _)| *x).fold(f64::INFINITY, f64::min);
    let max_x = data_points.iter().map(|(x, _)| *x).fold(f64::NEG_INFINITY, f64::max);
    if !min_x.is_finite() || !max_x.is_finite() || max_x <= min_x {
        return;
    }
    let eval = |x: f64| if is_exp { coeff * (slope * x).exp() } else { slope * x + coeff };
    let segments = if is_exp { 16usize } else { 1usize };
    let mut pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let x = min_x + (max_x - min_x) * (i as f64 / segments as f64);
        pts.push((x_to_px(x), value_to_y(y_scale, area, eval(x))));
    }
    let color = Rgb(100, 116, 139);
    for pair in pts.windows(2) {
        canvas.line(pair[0].0, pair[0].1, pair[1].0, pair[1].1, color, 1.1, "dashed");
    }
    if chart.show_r2 {
        let label = format!("R^2 = {r2:.3}");
        let style = TextStyle { size_pt: 7.0, bold: true, color, ..Default::default() };
        let lw = fonts.pick(true).advance_pt(&label, style.size_pt);
        canvas.text(area.x + area.w - lw - 4.0, area.y + 10.0, &label, &style);
    }
}

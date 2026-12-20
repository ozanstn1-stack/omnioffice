//! True `square` image text-wrap exclusion tracker for Writer PDF layout.
//!
//! When a floated image (`wrap == "square"`, `align == "left" | "right"`) occupies
//! less than 75% of the column width, adjacent paragraphs narrow their line width
//! (and shift `x` past a left float) while `y < bottom_y`, then seamlessly resume
//! full column width below the image.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloatSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct FloatExclusion {
    pub side: FloatSide,
    pub inset_width: f64,
    pub bottom_y: f64,
}

impl FloatExclusion {
    pub(crate) fn for_image(align: &str, width: f64, top_y: f64, height: f64, column_width: f64) -> Option<Self> {
        if width <= 0.0 || height <= 0.0 || width >= column_width * 0.75 {
            return None;
        }
        let side = match align {
            "left" => FloatSide::Left,
            "right" => FloatSide::Right,
            _ => return None,
        };
        Some(Self { side, inset_width: width + 10.0, bottom_y: top_y + height + 6.0 })
    }

    /// Returns `(extra_left_x, narrowed_width)` for a text line starting at `y`.
    pub(crate) fn line_adjustment(self, y: f64, base_available: f64) -> Option<(f64, f64)> {
        if y >= self.bottom_y {
            return None;
        }
        let narrowed = (base_available - self.inset_width).max(24.0);
        let shift_x = match self.side {
            FloatSide::Left => self.inset_width,
            FloatSide::Right => 0.0,
        };
        Some((shift_x, narrowed))
    }
}

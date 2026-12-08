//! Text alignment and deterministic text measurement shared by layout and paint.

use serde::{Deserialize, Serialize};

use crate::geometry::Size;

/// Horizontal alignment of text inside a node's content box.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

/// Font weight of a text run, on the CSS numeric scale.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FontWeight {
    /// 400 — body copy and secondary labels.
    #[default]
    Regular,
    /// 500 — buttons, badges, and active tabs.
    Medium,
    /// 600 — card titles and dialog titles.
    SemiBold,
    /// 700 — page headings.
    Bold,
}

impl FontWeight {
    /// Numeric CSS weight (`400.0` through `700.0`).
    #[must_use]
    pub const fn value(self) -> f32 {
        match self {
            Self::Regular => 400.0,
            Self::Medium => 500.0,
            Self::SemiBold => 600.0,
            Self::Bold => 700.0,
        }
    }

    /// Advance-width multiplier for metrics computed without a font database.
    ///
    /// Heavier faces set slightly wider, so the deterministic fallback keeps
    /// layout and paint agreeing on the same line breaks.
    #[must_use]
    pub const fn advance_scale(self) -> f32 {
        match self {
            Self::Regular => 1.0,
            Self::Medium => 1.02,
            Self::SemiBold => 1.05,
            Self::Bold => 1.09,
        }
    }
}

/// Measures shaped text so layout and paint agree on line breaks and extents.
///
/// `zelo-core` never links a shaping engine; the CPU text engine (or any other
/// backend) injects itself when layout runs.
pub trait TextMeasure {
    /// Returns the logical-pixel extent of `text` wrapped at `max_width`.
    ///
    /// A `max_width` of [`None`] means "no wrapping" (intrinsic width).
    fn measure_text(&mut self, text: &str, font_size: f32, max_width: Option<f32>) -> Size;

    /// Returns the logical-pixel extent of `text` at `weight`, wrapped at `max_width`.
    ///
    /// The default ignores the weight, so a measure without weight-aware
    /// metrics keeps working while still being called with a weight.
    fn measure_text_styled(
        &mut self,
        text: &str,
        font_size: f32,
        weight: FontWeight,
        max_width: Option<f32>,
    ) -> Size {
        let _ = weight;
        self.measure_text(text, font_size, max_width)
    }
}

/// Deterministic fallback metrics used when no shaping engine is attached.
///
/// Layout in `zelo-core` tests, the CLI, and any headless run without a font
/// database stays stable because the estimate is a pure function of the input.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ApproxTextMeasure;

impl ApproxTextMeasure {
    /// Mean glyph advance as a fraction of the font size.
    pub const ADVANCE_RATIO: f32 = 0.55;
    /// Line height as a multiple of the font size.
    pub const LINE_HEIGHT_RATIO: f32 = 1.32;
}

impl TextMeasure for ApproxTextMeasure {
    fn measure_text(&mut self, text: &str, font_size: f32, max_width: Option<f32>) -> Size {
        self.measure_text_styled(text, font_size, FontWeight::Regular, max_width)
    }

    fn measure_text_styled(
        &mut self,
        text: &str,
        font_size: f32,
        weight: FontWeight,
        max_width: Option<f32>,
    ) -> Size {
        let font_size = if font_size.is_finite() && font_size > 0.0 {
            font_size
        } else {
            14.0
        };
        let advance = font_size * Self::ADVANCE_RATIO * weight.advance_scale();
        let line_height = font_size * Self::LINE_HEIGHT_RATIO;
        let max_units = match max_width {
            Some(width) if width.is_finite() && width > 0.0 => width / advance,
            _ => f32::INFINITY,
        };

        let mut lines = 0.0_f32;
        let mut widest = 0.0_f32;
        for paragraph in text.split('\n') {
            let (paragraph_lines, paragraph_widest) = wrap_paragraph(paragraph, max_units);
            lines += paragraph_lines;
            widest = widest.max(paragraph_widest);
        }

        Size::new(widest * advance, lines.max(1.0) * line_height)
    }
}

/// Greedy word wrap returning `(line_count, widest_line_in_advance_units)`.
fn wrap_paragraph(paragraph: &str, max_units: f32) -> (f32, f32) {
    let mut lines = 0.0_f32;
    let mut widest = 0.0_f32;
    let mut current = 0.0_f32;

    for word in paragraph.split_whitespace() {
        let units = word.chars().count() as f32;
        if current <= 0.0 {
            current = units;
        } else if current + 1.0 + units <= max_units {
            current += 1.0 + units;
        } else {
            widest = widest.max(current);
            lines += 1.0;
            current = units;
        }
    }

    widest = widest.max(current);
    (lines + 1.0, widest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approximation_wraps_at_max_width_and_reports_taller_box() {
        let mut measure = ApproxTextMeasure;
        let unwrapped = measure.measure_text("the quick brown fox jumps", 16.0, None);
        let wrapped = measure.measure_text("the quick brown fox jumps", 16.0, Some(80.0));

        assert!(wrapped.width <= unwrapped.width);
        assert!(wrapped.height > unwrapped.height);
        assert!(wrapped.height >= 16.0 * ApproxTextMeasure::LINE_HEIGHT_RATIO);
    }

    #[test]
    fn explicit_newlines_and_empty_text_stay_stable() {
        let mut measure = ApproxTextMeasure;
        let one = measure.measure_text("a", 20.0, None);
        let three = measure.measure_text("a\nb\nc", 20.0, None);
        let empty = measure.measure_text("", 20.0, None);

        assert!((three.height - one.height * 3.0).abs() < 1e-3);
        assert!(empty.height >= one.height);
        assert!((one.width - 20.0 * ApproxTextMeasure::ADVANCE_RATIO).abs() < 1e-3);
    }

    #[test]
    fn heavier_weights_measure_wider_and_wrap_earlier() {
        let mut measure = ApproxTextMeasure;
        let regular =
            measure.measure_text_styled("Semibold label", 16.0, FontWeight::Regular, None);
        let medium = measure.measure_text_styled("Semibold label", 16.0, FontWeight::Medium, None);
        let semi_bold =
            measure.measure_text_styled("Semibold label", 16.0, FontWeight::SemiBold, None);
        let bold = measure.measure_text_styled("Semibold label", 16.0, FontWeight::Bold, None);

        assert!(regular.width < medium.width);
        assert!(medium.width < semi_bold.width);
        assert!(semi_bold.width < bold.width);
        assert!(
            (bold.height - regular.height).abs() < 1e-3,
            "weights never change line height"
        );

        // A width that fits the regular run wraps once the run is bold.
        let fitted = regular.width + 1.0;
        let wrapped =
            measure.measure_text_styled("Semibold label", 16.0, FontWeight::Bold, Some(fitted));
        assert!(wrapped.height > bold.height);
    }
}

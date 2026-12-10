//! Text alignment and deterministic text measurement shared by layout and paint.

use serde::{Deserialize, Serialize};

use crate::geometry::{Edges, Point, Rect, Size};

/// Horizontal alignment of text inside a node's content box.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

/// Font family of a text run: the proportional UI sans, or a monospace
/// face where column alignment matters (code, tabular figures). Which
/// concrete face backs each family is the shaping backend's decision
/// (bundled fonts register deterministically; otherwise the platform
/// generic families resolve).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FontFamily {
    /// Proportional sans (the default everywhere).
    #[default]
    Sans,
    /// Monospace: every glyph advances the same amount.
    Monospace,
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

    /// Nearest named weight to a CSS numeric weight (e.g. from font attrs).
    #[must_use]
    pub fn nearest(value: f32) -> Self {
        if value >= 650.0 {
            Self::Bold
        } else if value >= 550.0 {
            Self::SemiBold
        } else if value >= 450.0 {
            Self::Medium
        } else {
            Self::Regular
        }
    }
}

/// Inline rich-text styling over a byte range of a node's text.
///
/// `None` fields inherit the run's own colour/weight, so a span only carries
/// the properties it actually overrides.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TextSpan {
    pub start: usize,
    pub end: usize,
    pub color: Option<crate::geometry::Color>,
    pub weight: Option<FontWeight>,
    pub underline: bool,
}

impl TextSpan {
    /// A span over `start..end` (byte indices into the run text); a reversed
    /// range is normalized so `start <= end` always holds.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        let (start, end) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        Self {
            start,
            end,
            color: None,
            weight: None,
            underline: false,
        }
    }

    #[must_use]
    pub const fn color(mut self, color: crate::geometry::Color) -> Self {
        self.color = Some(color);
        self
    }

    #[must_use]
    pub const fn weight(mut self, weight: FontWeight) -> Self {
        self.weight = Some(weight);
        self
    }

    #[must_use]
    pub const fn underline(mut self, underline: bool) -> Self {
        self.underline = underline;
        self
    }
}

/// Overflow behaviour for single-line text wider than its frame (T33c).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextOverflow {
    /// Paint past the frame (clipped only by ancestors).
    #[default]
    Visible,
    /// Truncate at a grapheme boundary with an ellipsis so the result fits.
    Ellipsis,
}

/// Per-run typographic style inputs beyond weight/family/spans (T33a/b/c):
/// `line_height` is a multiple of the font size (`None` = engine default),
/// `letter_spacing` is extra advance in logical pixels per gap between
/// characters (`None` = engine default tracking).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TextStyle {
    pub line_height: Option<f32>,
    pub letter_spacing: Option<f32>,
    pub overflow: Option<TextOverflow>,
}

/// Everything a measure needs besides the text itself (T33).
#[derive(Debug, Clone, Copy)]
pub struct MeasureSpec<'a> {
    pub weight: FontWeight,
    pub family: FontFamily,
    pub spans: &'a [TextSpan],
    pub style: TextStyle,
}

/// Measures shaped text so layout and paint agree on line breaks and extents.
///
/// `zelo-core` never links a shaping engine; the CPU text engine (or any other
/// backend) injects itself when layout runs.
pub trait TextMeasure: Send {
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

    /// Like [`Self::measure_text_styled`], at an explicit [`FontFamily`].
    /// The default ignores the family; shaping backends with a real
    /// monospace face override it so layout reserves the painted width.
    fn measure_text_family(
        &mut self,
        text: &str,
        font_size: f32,
        weight: FontWeight,
        family: FontFamily,
        max_width: Option<f32>,
    ) -> Size {
        let _ = family;
        self.measure_text_styled(text, font_size, weight, max_width)
    }

    /// Like [`Self::measure_text_family`], with the node's inline rich-text
    /// `spans` applied exactly as paint applies them. The default ignores
    /// the spans, so measures without span-aware shaping keep working;
    /// shaping backends override it (the real text engine does).
    fn measure_text_spanned(
        &mut self,
        text: &str,
        font_size: f32,
        weight: FontWeight,
        family: FontFamily,
        spans: &[TextSpan],
        max_width: Option<f32>,
    ) -> Size {
        let _ = spans;
        self.measure_text_family(text, font_size, weight, family, max_width)
    }

    /// Like [`Self::measure_text_spanned`], with per-run [`TextStyle`]
    /// (line height, letter spacing, overflow) applied exactly as paint
    /// applies it. The default ignores the style.
    fn measure_text_full(
        &mut self,
        text: &str,
        font_size: f32,
        max_width: Option<f32>,
        spec: MeasureSpec<'_>,
    ) -> Size {
        let _ = spec.style;
        self.measure_text_spanned(
            text,
            font_size,
            spec.weight,
            spec.family,
            spec.spans,
            max_width,
        )
    }
}

/// One point-to-caret query against a shaped text run.
///
/// The engine shapes exactly the run the painter will draw, so clicking inside
/// a single-line input or a multi-line textarea lands on the character under
/// the pointer instead of on a rough column estimate.
#[derive(Debug, Clone, Copy)]
pub struct TextHitRequest<'a> {
    /// Text the run paints (the buffer, the live composition, or a placeholder).
    pub text: &'a str,
    pub font_size: f32,
    pub weight: FontWeight,
    pub family: FontFamily,
    /// Width the run wraps at, or [`None`] for a single unwrapped line.
    pub max_width: Option<f32>,
    /// Content-box origin of the run, in logical pixels.
    pub origin: Point,
    /// Logical point to hit-test, in the same space as `origin`.
    pub point: Point,
    /// Device-pixel ratio the run is shaped and painted at.
    pub dpr: f32,
}

impl<'a> TextHitRequest<'a> {
    #[must_use]
    pub const fn new(text: &'a str, font_size: f32, origin: Point, point: Point) -> Self {
        Self {
            text,
            font_size,
            weight: FontWeight::Regular,
            family: FontFamily::Sans,
            max_width: None,
            origin,
            point,
            dpr: 1.0,
        }
    }

    #[must_use]
    pub const fn weight(mut self, weight: FontWeight) -> Self {
        self.weight = weight;
        self
    }

    #[must_use]
    pub const fn family(mut self, family: FontFamily) -> Self {
        self.family = family;
        self
    }

    #[must_use]
    pub const fn max_width(mut self, max_width: Option<f32>) -> Self {
        self.max_width = max_width;
        self
    }

    #[must_use]
    pub const fn dpr(mut self, dpr: f32) -> Self {
        self.dpr = dpr;
        self
    }
}

/// Maps a point onto a caret position inside shaped text.
///
/// `zelo-core` never links a shaping engine; the CPU text engine (or any other
/// backend) injects itself when the runtime owns one.
pub trait TextHitTest {
    /// Byte index of the character cluster under [`TextHitRequest::point`].
    ///
    /// The index always sits on a character boundary, so a caret can be placed
    /// there without splitting a grapheme.
    fn hit_test_index(&mut self, request: &TextHitRequest<'_>) -> usize;

    /// Logical-pixel caret rect for byte `index` in `request.text`
    /// (the request's `point` is ignored). `None` keeps the caller's
    /// approximation. Shaping backends override with real geometry.
    fn caret_rect_for(&mut self, request: &TextHitRequest<'_>, index: usize) -> Option<Rect> {
        let _ = (request, index);
        None
    }
}

/// Approximate caret rect for `caret` inside `bounds`, using fallback metrics.
///
/// The native IME anchors its candidate window with this, and the headless
/// harness uses it to prove the caret tracks lines and columns.
#[must_use]
pub fn caret_rect(text: &str, caret: usize, bounds: Rect, font_size: f32, padding: Edges) -> Rect {
    let advance = font_size * ApproxTextMeasure::ADVANCE_RATIO;
    let line_height = font_size * ApproxTextMeasure::LINE_HEIGHT_RATIO;
    let mut caret = caret.min(text.len());
    while caret > 0 && !text.is_char_boundary(caret) {
        caret -= 1;
    }
    let line_start = text[..caret].rfind('\n').map_or(0, |index| index + 1);
    let column = text[line_start..caret].chars().count() as f32;
    let line = text[..line_start].matches('\n').count() as f32;
    Rect::new(
        bounds.x + padding.left + column * advance,
        bounds.y + padding.top + line * line_height,
        2.0,
        line_height,
    )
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

    fn measure_text_full(
        &mut self,
        text: &str,
        font_size: f32,
        max_width: Option<f32>,
        spec: MeasureSpec<'_>,
    ) -> Size {
        let mut size =
            self.measure_text_family(text, font_size, spec.weight, spec.family, max_width);
        if let Some(multiple) = spec.style.line_height
            && multiple.is_finite()
            && multiple > 0.0
        {
            size.height *= multiple / Self::LINE_HEIGHT_RATIO;
        }
        if let Some(spacing) = spec.style.letter_spacing
            && spacing.is_finite()
        {
            let gaps = text.chars().count().saturating_sub(1) as f32;
            size.width += gaps * spacing;
        }
        if spec.style.overflow == Some(TextOverflow::Ellipsis)
            && let Some(max) = max_width
            && size.width > max
            && max > 0.0
        {
            // Approximate ellipsis: shrink to the frame (paint truncates
            // at a grapheme boundary; the width is the contract here).
            size.width = max;
        }
        size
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

    #[test]
    fn caret_rect_tracks_lines_columns_and_snaps_breakable_text() {
        let bounds = Rect::new(10.0, 20.0, 200.0, 96.0);
        let padding = Edges::xy(10.0, 8.0);
        let first = caret_rect("one\ntwo 🎉", 0, bounds, 14.0, padding);
        let second = caret_rect("one\ntwo 🎉", 8, bounds, 14.0, padding);
        let third = caret_rect("one\ntwo 🎉", 4, bounds, 14.0, padding);

        assert!(
            first.x < second.x && first.y < second.y,
            "later lines sit below"
        );
        assert!(
            third.y > first.y && third.x < second.x,
            "newlines start a line"
        );
        assert!((second.height - 14.0 * ApproxTextMeasure::LINE_HEIGHT_RATIO).abs() < 1e-3);

        // A caret inside a multi-byte emoji never splits it.
        let snapped = caret_rect("one\ntwo 🎉", 10, bounds, 14.0, padding);
        assert!((snapped.x - second.x).abs() < 1e-3 || snapped.x > second.x);
        assert!((snapped.y - second.y).abs() < 1e-3);
        let past_end = caret_rect("ab", 99, bounds, 14.0, padding);
        assert!(past_end.x > bounds.x + padding.left);
    }
}

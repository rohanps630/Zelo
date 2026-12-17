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

/// Font style of a text run (T33d): `Italic` shapes with a real italic
/// face when the font database has one and falls back to a synthetic
/// oblique skew at rasterize time when it does not (the bundled faces
/// are Regular-only). Advances always come from the shaped face, so a
/// synthetic slant never changes line breaks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FontStyle {
    /// Upright (the default everywhere).
    #[default]
    Normal,
    /// Italic/oblique emphasis.
    Italic,
}

/// Inline rich-text styling over a byte range of a node's text.
///
/// `None` fields inherit the run's own colour/weight/style, so a span only
/// carries the properties it actually overrides.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TextSpan {
    pub start: usize,
    pub end: usize,
    pub color: Option<crate::geometry::Color>,
    pub weight: Option<FontWeight>,
    pub underline: bool,
    /// Italic override for this range; `None` inherits the run style (T33d).
    pub italic: Option<bool>,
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
            italic: None,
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

    /// Italic emphasis over this range (T33d); `false` forces upright
    /// inside an italic run.
    #[must_use]
    pub const fn italic(mut self, italic: bool) -> Self {
        self.italic = Some(italic);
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
    /// Run font style (T33d); shaping backends apply it as paint does.
    pub font_style: FontStyle,
    /// OpenType tabular figures (`tnum`) for numeric columns.
    pub tabular_nums: bool,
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
    /// Run font style (T33d), applied exactly as paint applies it.
    pub font_style: FontStyle,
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
            font_style: FontStyle::Normal,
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
    pub const fn font_style(mut self, style: FontStyle) -> Self {
        self.font_style = style;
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

    /// Unwrapped shaped width of `request.text` in logical pixels
    /// (the request's `point`, `origin`, and `max_width` are ignored;
    /// the style subset is the same as [`TextHitTest::hit_test_index`]).
    /// `None` keeps the caller's approximation. Shaping backends
    /// override with a real measure — the facade's measured text-edit
    /// path (T27d/T35b) consumes this to scroll a single-line field by
    /// shaped prefix widths instead of a per-character estimate.
    fn text_width(&mut self, request: &TextHitRequest<'_>) -> Option<f32> {
        let _ = request;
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
mod tests;

//! Declarative text-run description recorded into a [`PaintList`](crate::PaintList).

use zelo_core::{
    Color, FontFamily, FontStyle, FontWeight, Point, Size, TextAlign, TextOverflow, TextSpan,
};

/// Declarative description of one text run emitted into a [`PaintList`](crate::PaintList).
///
/// Alignment and vertical centering are recorded here and resolved by the
/// renderer, keeping layout in logical pixels and paint free of measurement.
#[derive(Debug, Clone, Copy)]
pub struct TextRunSpec<'a> {
    pub origin: Point,
    pub text: &'a str,
    pub font_size: f32,
    pub weight: FontWeight,
    pub family: FontFamily,
    /// Run font style (T33d); backends use a real italic face when one
    /// shaped the run and synthesize the slant otherwise.
    pub font_style: FontStyle,
    /// OpenType tabular figures (`tnum`) for aligned numeric columns.
    pub tabular_nums: bool,
    pub color: Color,
    /// Content box the text is laid out inside (logical pixels).
    pub frame: Size,
    /// Breaks lines at `frame.width` instead of overflowing it.
    pub wrap: bool,
    pub align: TextAlign,
    pub center_vertical: bool,
    pub selection: Option<(usize, usize)>,
    /// Inline rich-text ranges (byte offsets into `text`).
    pub spans: &'a [TextSpan],
    /// Line-height multiple; `None` = engine default (T33a).
    pub line_height: Option<f32>,
    /// Extra letter-spacing in logical px; `None` = engine default (T33b).
    pub letter_spacing: Option<f32>,
    /// Overflow behaviour for unwrapped runs wider than the frame (T33c).
    pub text_overflow: Option<TextOverflow>,
    /// Selection highlight override; `None` = backend default (T34b).
    pub selection_color: Option<Color>,
    /// Caret colour override; `None` = backend default (T34b).
    pub caret_color: Option<Color>,
}

impl<'a> TextRunSpec<'a> {
    #[must_use]
    pub const fn new(origin: Point, text: &'a str, font_size: f32, color: Color) -> Self {
        Self {
            origin,
            text,
            font_size,
            weight: FontWeight::Regular,
            family: FontFamily::Sans,
            font_style: FontStyle::Normal,
            tabular_nums: false,
            color,
            frame: Size::ZERO,
            wrap: false,
            align: TextAlign::Start,
            center_vertical: false,
            selection: None,
            spans: &[],
            line_height: None,
            letter_spacing: None,
            text_overflow: None,
            selection_color: None,
            caret_color: None,
        }
    }

    #[must_use]
    pub const fn frame(mut self, frame: Size) -> Self {
        self.frame = frame;
        self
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

    /// Run font style (T33d); `Normal` keeps today's upright shaping.
    #[must_use]
    pub const fn font_style(mut self, style: FontStyle) -> Self {
        self.font_style = style;
        self
    }

    #[must_use]
    pub const fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    #[must_use]
    pub const fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    #[must_use]
    pub const fn center_vertical(mut self, center_vertical: bool) -> Self {
        self.center_vertical = center_vertical;
        self
    }

    #[must_use]
    pub fn selection(mut self, selection: Option<(usize, usize)>) -> Self {
        self.selection = selection;
        self
    }

    /// Selection highlight colour (T34b); `None` keeps the backend default.
    #[must_use]
    pub const fn selection_color(mut self, color: Color) -> Self {
        self.selection_color = Some(color);
        self
    }

    /// Caret colour (T34b); `None` keeps the backend default.
    #[must_use]
    pub const fn caret_color(mut self, color: Color) -> Self {
        self.caret_color = Some(color);
        self
    }

    /// Enables OpenType tabular figures for this run.
    #[must_use]
    pub const fn tabular_nums(mut self, enabled: bool) -> Self {
        self.tabular_nums = enabled;
        self
    }

    /// Inline rich-text ranges overriding colour/weight/underline per range.
    #[must_use]
    pub const fn spans(mut self, spans: &'a [TextSpan]) -> Self {
        self.spans = spans;
        self
    }

    /// Line-height multiple (T33a); `None` keeps the engine default.
    #[must_use]
    pub const fn line_height(mut self, multiple: f32) -> Self {
        self.line_height = Some(multiple);
        self
    }

    /// Extra letter-spacing in logical pixels (T33b).
    #[must_use]
    pub const fn letter_spacing(mut self, spacing: f32) -> Self {
        self.letter_spacing = Some(spacing);
        self
    }

    /// Overflow behaviour for unwrapped runs (T33c).
    #[must_use]
    pub const fn text_overflow(mut self, overflow: TextOverflow) -> Self {
        self.text_overflow = Some(overflow);
        self
    }
}

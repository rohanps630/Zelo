//! Declarative text-run description recorded into a [`PaintList`](crate::PaintList).

use zelo_core::{Color, FontFamily, FontWeight, Point, Size, TextAlign, TextSpan};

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
            color,
            frame: Size::ZERO,
            wrap: false,
            align: TextAlign::Start,
            center_vertical: false,
            selection: None,
            spans: &[],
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

    /// Inline rich-text ranges overriding colour/weight/underline per range.
    #[must_use]
    pub const fn spans(mut self, spans: &'a [TextSpan]) -> Self {
        self.spans = spans;
        self
    }
}

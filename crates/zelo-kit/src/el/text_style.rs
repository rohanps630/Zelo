//! Text and foreground builders: colour, type scale, spacing,
//! alignment, and selection/caret paint (pure-move extraction from
//! `el.rs` for the per-file LOC ratchet).

use zelo_core::{BoxShadow, Color, FontFamily, FontStyle, FontWeight, TextAlign, TextOverflow};

use super::finite_some;
use crate::El;

impl El {
    #[must_use]
    pub fn fg(mut self, color: Color) -> Self {
        self.node.fg_color = Some(color);
        self
    }

    #[must_use]
    pub fn border(mut self, width: f32, color: Color) -> Self {
        self.node.border_width = width;
        self.node.border_color = color;
        self
    }

    #[must_use]
    pub fn font_size(mut self, size: f32) -> Self {
        self.node.font_size = size;
        self
    }

    /// Weight of the element's text (regular body copy through bold headings).
    #[must_use]
    pub fn font_weight(mut self, weight: FontWeight) -> Self {
        self.node.font_weight = weight;
        self
    }

    /// Family of the element's text: proportional sans (default) or
    /// monospace for code and tabular figures. Layout, paint, and
    /// text hit-testing all measure in the same family.
    #[must_use]
    pub fn font_family(mut self, family: FontFamily) -> Self {
        self.node.font_family = family;
        self
    }

    /// Style of the element's text (T33d): `Italic` shapes with a real
    /// italic face when the platform has one and synthesizes the slant
    /// otherwise (bundled-font builds). Layout, paint, and text
    /// hit-testing all measure in the same style.
    #[must_use]
    pub fn font_style(mut self, style: FontStyle) -> Self {
        self.node.font_style = style;
        self
    }

    /// OpenType tabular figures (`tnum`) for aligned numeric columns.
    /// Layout, paint, and hit-testing shape with the same feature flag.
    #[must_use]
    pub fn tabular_nums(mut self, enabled: bool) -> Self {
        self.node.tabular_nums = enabled;
        self
    }

    /// Line-height multiple for this element's text (T33a); non-positive
    /// or NaN values are ignored (engine default applies).
    #[must_use]
    pub fn line_height(mut self, multiple: f32) -> Self {
        self.node.line_height = finite_some(multiple).filter(|m| *m > 0.0);
        self
    }

    /// Extra letter-spacing in logical pixels for this element's text (T33b).
    #[must_use]
    pub fn letter_spacing(mut self, spacing: f32) -> Self {
        self.node.letter_spacing = finite_some(spacing);
        self
    }

    /// Applies a semantic [`TextRole`](crate::TextRole) style from
    /// `theme` (family, size, weight, line height, spacing — T33f).
    #[must_use]
    pub fn text_role(mut self, role: crate::TextRole, theme: &crate::Theme) -> Self {
        let style = theme.text_style(role);
        self.node.font_family = style.family;
        self.node.font_size = style.font_size;
        self.node.font_weight = style.weight;
        self.node.font_style = style.font_style;
        self.node.line_height = style.line_height;
        self.node.letter_spacing = style.letter_spacing;
        self
    }

    /// Overflow behaviour for unwrapped text wider than the box (T33c).
    #[must_use]
    pub fn text_overflow(mut self, overflow: TextOverflow) -> Self {
        self.node.text_overflow = Some(overflow);
        self
    }

    /// Monospace text (see [`El::font_family`]).
    #[must_use]
    pub fn monospace(self) -> Self {
        self.font_family(FontFamily::Monospace)
    }

    /// Soft analytic drop shadow painted behind this element's surface.
    #[must_use]
    pub fn shadow(mut self, shadow: BoxShadow) -> Self {
        self.node.shadow = Some(shadow);
        self
    }

    /// Second elevation layer. An `inset` shadow paints inside the rounded
    /// clip after the fill (a top highlight); any other shadow is a second
    /// outer layer under `shadow`.
    #[must_use]
    pub fn shadow_secondary(mut self, shadow: BoxShadow) -> Self {
        self.node.shadow_secondary = Some(shadow);
        self
    }

    /// Hairline on one side only. Widths accumulate; the colour of the most
    /// recent `border_*` call is shared by all sides (`Edges` holds widths).
    #[must_use]
    pub fn border_top(mut self, width: f32, color: Color) -> Self {
        let mut edges = self.node.border_sides.unwrap_or_default();
        edges.top = width;
        self.node.border_sides = Some(edges);
        self.node.border_color = color;
        self
    }

    /// Hairline on the bottom edge only.
    #[must_use]
    pub fn border_bottom(mut self, width: f32, color: Color) -> Self {
        let mut edges = self.node.border_sides.unwrap_or_default();
        edges.bottom = width;
        self.node.border_sides = Some(edges);
        self.node.border_color = color;
        self
    }

    /// Hairline on the left edge only.
    #[must_use]
    pub fn border_left(mut self, width: f32, color: Color) -> Self {
        let mut edges = self.node.border_sides.unwrap_or_default();
        edges.left = width;
        self.node.border_sides = Some(edges);
        self.node.border_color = color;
        self
    }

    /// Hairline on the right edge only.
    #[must_use]
    pub fn border_right(mut self, width: f32, color: Color) -> Self {
        let mut edges = self.node.border_sides.unwrap_or_default();
        edges.right = width;
        self.node.border_sides = Some(edges);
        self.node.border_color = color;
        self
    }

    #[must_use]
    pub fn text_align(mut self, align: TextAlign) -> Self {
        self.node.text_align = align;
        self
    }

    #[must_use]
    pub fn center_vertical(mut self, center: bool) -> Self {
        self.node.center_vertical = center;
        self
    }

    #[must_use]
    pub fn text_wrap(mut self, wrap: bool) -> Self {
        self.node.wrap = wrap;
        self
    }

    /// Sets the element's text content (used by text inputs and labels).
    #[must_use]
    pub fn text_display(mut self, text: &str) -> Self {
        self.node.text = Some(text.to_owned());
        self
    }

    /// Selected byte range of the element's text, highlighted behind the glyphs.
    #[must_use]
    pub fn selection(mut self, selection: Option<(usize, usize)>) -> Self {
        self.node.selection = selection;
        self
    }

    /// Sets which end of [`El::selection`] is the active caret (P2-10):
    /// `true` when the anchor follows the caret (a backward selection),
    /// so assistive technology and the IME anchor keep the direction the
    /// painter's normalized range drops.
    #[must_use]
    pub fn selection_backward(mut self, backward: bool) -> Self {
        self.node.selection_backward = backward;
        self
    }

    /// Selection highlight colour (T34b); paint-only.
    #[must_use]
    pub fn selection_color(mut self, color: Color) -> Self {
        self.node.selection_color = Some(color);
        self
    }

    /// Caret colour (T34b); paint-only.
    #[must_use]
    pub fn caret_color(mut self, color: Color) -> Self {
        self.node.caret_color = Some(color);
        self
    }
}

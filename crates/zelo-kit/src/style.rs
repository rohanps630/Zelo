//! Chained layout and surface style bundle applied with [`El::style`].
//!
//! [`El::style`]: crate::El::style

use zelo_core::{Color, Edges};

/// Chained layout and surface styling props (`.p(16).gap(8).radius(8)`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Style {
    pub padding: Edges,
    pub gap: f32,
    pub radius: f32,
    pub fill: Option<Color>,
    pub border_width: f32,
    pub border_color: Option<Color>,
}

impl Style {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            padding: Edges::ZERO,
            gap: 0.0,
            radius: 0.0,
            fill: None,
            border_width: 0.0,
            border_color: None,
        }
    }

    #[must_use]
    pub const fn p(mut self, padding: f32) -> Self {
        self.padding = Edges::all(padding);
        self
    }

    #[must_use]
    pub const fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    #[must_use]
    pub const fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    #[must_use]
    pub const fn bg(mut self, color: Color) -> Self {
        self.fill = Some(color);
        self
    }

    #[must_use]
    pub const fn border(mut self, width: f32, color: Color) -> Self {
        self.border_width = width;
        self.border_color = Some(color);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chained_styles_compose_without_touching_layout() {
        let style = Style::new().p(12.0).gap(6.0).radius(8.0).bg(Color::BLACK);
        assert_eq!(style.padding, Edges::all(12.0));
        assert_eq!(style.gap, 6.0);
        assert_eq!(style.radius, 8.0);
        assert_eq!(style.fill, Some(Color::BLACK));
        assert_eq!(style.border_width, 0.0);
        assert_eq!(Style::default(), Style::new());

        let bordered = Style::new().border(1.0, Color::WHITE);
        assert_eq!(bordered.border_width, 1.0);
        assert_eq!(bordered.border_color, Some(Color::WHITE));
        assert_eq!(bordered.fill, None);
    }
}

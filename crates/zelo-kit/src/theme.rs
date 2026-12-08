//! Semantic color and spacing tokens shared across Zelo widgets.

use zelo_core::Color;

/// Semantic color and spacing tokens shared across Zelo widgets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub bg: Color,
    pub surface: Color,
    pub border: Color,
    pub text: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub danger: Color,
    pub radius_md: f32,
    pub radius_sm: f32,
    pub gap: f32,
    pub pad: f32,
}

impl Theme {
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            bg: Color::rgb(18, 19, 22),
            surface: Color::rgb(30, 32, 38),
            border: Color::rgb(64, 68, 78),
            text: Color::rgb(241, 243, 244),
            text_muted: Color::rgb(160, 166, 176),
            accent: Color::rgb(110, 168, 254),
            accent_text: Color::rgb(10, 16, 28),
            danger: Color::rgb(248, 113, 113),
            radius_md: 8.0,
            radius_sm: 6.0,
            gap: 12.0,
            pad: 16.0,
        }
    }

    #[must_use]
    pub const fn light() -> Self {
        Self {
            bg: Color::rgb(250, 250, 252),
            surface: Color::rgb(255, 255, 255),
            border: Color::rgb(212, 216, 224),
            text: Color::rgb(20, 22, 26),
            text_muted: Color::rgb(96, 102, 112),
            accent: Color::rgb(26, 86, 210),
            accent_text: Color::rgb(255, 255, 255),
            danger: Color::rgb(205, 44, 44),
            radius_md: 8.0,
            radius_sm: 6.0,
            gap: 12.0,
            pad: 16.0,
        }
    }
}

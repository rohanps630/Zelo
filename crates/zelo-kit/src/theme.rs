//! Semantic color, elevation, and spacing tokens shared across Zelo widgets.
//!
//! Surfaces form a four-tier neutral ramp — canvas, card, elevated popover, and a
//! recessed input well — so layered UI reads as depth instead of as flat boxes.
//! Hover, active, and accent tints are separate tokens, and every foreground
//! token clears WCAG 4.5:1 against every surface it can sit on.

use zelo_core::{BoxShadow, Color};

/// Semantic color, elevation, and spacing tokens shared across Zelo widgets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    /// True on the dark ramp, so widgets pick knobs and elevation that suit it.
    pub dark: bool,
    /// Window canvas behind every surface.
    pub bg: Color,
    /// Cards and panels resting on the canvas.
    pub surface: Color,
    /// Popovers, select menus, dialogs, and toasts floating above cards.
    pub surface_elevated: Color,
    /// Subtle hover fill for ghost controls, tabs, and list rows.
    pub surface_hover: Color,
    /// Pressed fill for the same controls.
    pub surface_active: Color,
    /// Slightly recessed well behind text inputs, tracks, and segmented strips.
    pub input_bg: Color,
    /// Structural hairline separating surfaces.
    pub border: Color,
    /// Resting border of interactive controls, lifted on hover.
    pub border_strong: Color,
    /// Crisp ring drawn around the keyboard-focused control.
    pub focus_ring: Color,
    /// High-contrast primary text, titles, and headings.
    pub text: Color,
    /// Labels and subtitles supporting a primary line of text.
    pub text_secondary: Color,
    /// Placeholders, captions, and low-emphasis metadata.
    pub text_muted: Color,
    /// Primary action fill.
    pub accent: Color,
    /// Primary action fill under the pointer.
    pub accent_hover: Color,
    /// Primary action fill while pressed.
    pub accent_active: Color,
    /// Soft tinted fill behind badges and selected rows.
    pub accent_subtle: Color,
    /// Text and glyphs painted on top of [`Theme::accent`].
    pub accent_text: Color,
    pub danger: Color,
    pub success: Color,
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    /// Subtle depth for cards and resting buttons.
    pub shadow_sm: BoxShadow,
    /// Floating depth for select menus and toasts.
    pub shadow_md: BoxShadow,
    /// Modal depth for dialogs.
    pub shadow_lg: BoxShadow,
    pub gap: f32,
    pub pad: f32,
}

impl Theme {
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            dark: true,
            bg: Color::rgb(15, 17, 21),
            surface: Color::rgb(23, 26, 33),
            surface_elevated: Color::rgb(31, 36, 46),
            surface_hover: Color::rgb(35, 40, 48),
            surface_active: Color::rgb(44, 51, 61),
            input_bg: Color::rgb(17, 19, 25),
            border: Color::rgb(40, 45, 56),
            border_strong: Color::rgb(58, 65, 80),
            focus_ring: Color::rgb(110, 168, 254),
            text: Color::rgb(242, 244, 247),
            text_secondary: Color::rgb(185, 192, 204),
            text_muted: Color::rgb(148, 155, 168),
            accent: Color::rgb(110, 168, 254),
            accent_hover: Color::rgb(125, 179, 255),
            accent_active: Color::rgb(92, 151, 236),
            accent_subtle: Color::rgba(110, 168, 254, 40),
            accent_text: Color::rgb(10, 16, 28),
            danger: Color::rgb(248, 113, 113),
            success: Color::rgb(74, 222, 128),
            radius_sm: 6.0,
            radius_md: 10.0,
            radius_lg: 14.0,
            shadow_sm: BoxShadow::new(0.0, 1.0, 2.0, 0.0, Color::rgba(0, 0, 0, 120)),
            shadow_md: BoxShadow::new(0.0, 6.0, 18.0, 0.0, Color::rgba(0, 0, 0, 150)),
            shadow_lg: BoxShadow::new(0.0, 14.0, 36.0, 0.0, Color::rgba(0, 0, 0, 170)),
            gap: 12.0,
            pad: 16.0,
        }
    }

    #[must_use]
    pub const fn light() -> Self {
        Self {
            dark: false,
            bg: Color::rgb(246, 247, 249),
            surface: Color::rgb(255, 255, 255),
            surface_elevated: Color::rgb(255, 255, 255),
            surface_hover: Color::rgb(239, 242, 246),
            surface_active: Color::rgb(229, 233, 240),
            input_bg: Color::rgb(242, 244, 247),
            border: Color::rgb(226, 230, 238),
            border_strong: Color::rgb(203, 210, 222),
            focus_ring: Color::rgb(26, 86, 210),
            text: Color::rgb(20, 22, 26),
            text_secondary: Color::rgb(74, 81, 96),
            text_muted: Color::rgb(95, 102, 116),
            accent: Color::rgb(26, 86, 210),
            accent_hover: Color::rgb(38, 102, 230),
            accent_active: Color::rgb(20, 72, 180),
            accent_subtle: Color::rgba(26, 86, 210, 26),
            accent_text: Color::rgb(255, 255, 255),
            danger: Color::rgb(205, 44, 44),
            success: Color::rgb(20, 118, 66),
            radius_sm: 6.0,
            radius_md: 10.0,
            radius_lg: 14.0,
            shadow_sm: BoxShadow::new(0.0, 1.0, 2.0, 0.0, Color::rgba(16, 20, 30, 26)),
            shadow_md: BoxShadow::new(0.0, 6.0, 18.0, 0.0, Color::rgba(16, 20, 30, 34)),
            shadow_lg: BoxShadow::new(0.0, 14.0, 36.0, 0.0, Color::rgba(16, 20, 30, 44)),
            gap: 12.0,
            pad: 16.0,
        }
    }

    /// Surfaces a label can rest on, for contrast checks.
    #[must_use]
    pub fn surfaces(&self) -> [(&'static str, Color); 6] {
        [
            ("bg", self.bg),
            ("surface", self.surface),
            ("surface_elevated", self.surface_elevated),
            ("surface_hover", self.surface_hover),
            ("surface_active", self.surface_active),
            ("input_bg", self.input_bg),
        ]
    }

    /// Foreground tokens that carry text.
    #[must_use]
    pub fn foregrounds(&self) -> [(&'static str, Color); 3] {
        [
            ("text", self.text),
            ("text_secondary", self.text_secondary),
            ("text_muted", self.text_muted),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_foreground_token_clears_wcag_on_every_surface() {
        for theme in [Theme::dark(), Theme::light()] {
            for (fg_name, fg) in theme.foregrounds() {
                for (bg_name, bg) in theme.surfaces() {
                    let ratio = fg.contrast_ratio(bg);
                    assert!(ratio >= 4.5, "{fg_name} on {bg_name} is only {ratio:.2}:1");
                }
            }
        }
    }

    #[test]
    fn accent_fills_and_status_text_stay_readable() {
        for theme in [Theme::dark(), Theme::light()] {
            for fill in [theme.accent, theme.accent_hover, theme.accent_active] {
                let ratio = theme.accent_text.contrast_ratio(fill);
                assert!(ratio >= 4.5, "accent text is only {ratio:.2}:1");
            }
            for (name, fg) in [
                ("danger", theme.danger),
                ("success", theme.success),
                ("accent", theme.accent),
            ] {
                for surface in [theme.bg, theme.surface] {
                    let ratio = fg.contrast_ratio(surface);
                    assert!(ratio >= 4.5, "{name} text is only {ratio:.2}:1");
                }
            }
        }
    }

    #[test]
    fn the_surface_ramp_is_ordered_and_themes_stay_distinct() {
        let dark = Theme::dark();
        let light = Theme::light();
        for theme in [dark, light] {
            let canvas = theme.bg.relative_luminance();
            let card = theme.surface.relative_luminance();
            let elevated = theme.surface_elevated.relative_luminance();
            assert!(canvas < card, "cards sit above the canvas");
            assert!(card <= elevated, "elevated layers sit above cards");
            assert!(theme.radius_sm < theme.radius_md);
            assert!(theme.radius_md < theme.radius_lg);
            assert!(theme.shadow_sm.blur < theme.shadow_md.blur);
            assert!(theme.shadow_md.blur < theme.shadow_lg.blur);
            assert!(theme.shadow_sm.is_visible() && theme.shadow_md.is_visible());
        }
        assert!(dark.bg.relative_luminance() < light.bg.relative_luminance());
    }
}

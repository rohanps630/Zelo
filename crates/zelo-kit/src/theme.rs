//! Semantic color, elevation, and spacing tokens shared across Zelo widgets.
//!
//! Surfaces form a four-tier neutral ramp — canvas, card, elevated popover, and an
//! input well stepped from both neighbours — so layered UI reads as
//! depth instead of as flat boxes.
//! Hover, active, and accent tints are separate tokens, and every foreground
//! token clears WCAG 4.5:1 against every surface it can sit on.

use zelo_core::{BoxShadow, Color, FontFamily, FontStyle, FontWeight};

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
    /// Well behind text inputs, tracks, and segmented strips, stepped
    /// at least 1.08:1 from both card neighbours so fields never read
    /// as wireframes on the canvas.
    pub input_bg: Color,
    /// Structural hairline separating surfaces (cards, dividers, panel
    /// edges): at least 1.5:1 against every surface it can sit on
    /// (Phase 5, A6).
    pub border: Color,
    /// Resting border of interactive fields and ghost controls: at
    /// least 3:1 against every surface fields sit on (Phase 5, A6;
    /// the ghost hairline of Phase 3 B7 reads the same token).
    pub border_strong: Color,
    /// Crisp ring drawn around the keyboard-focused control.
    pub focus_ring: Color,
    /// Clear space between a control's edge and its outer focus ring
    /// (Phase 3: the ring sits outside the fill, gap showing the page).
    pub focus_gap: f32,
    /// Switch track while off: a mid-grey fill so "off" reads at a glance
    /// on the page surface in both themes (B4).
    pub switch_off: Color,
    /// Switch track while off and hovered/pressed (one darker step).
    pub switch_off_hover: Color,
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
    /// Dimming scrim behind drawers and sheets (translucent black).
    pub scrim: Color,
    /// Dimming scrim behind modal dialogs (stronger than [`Theme::scrim`]).
    pub scrim_strong: Color,
    /// Text and glyphs painted on top of [`Theme::accent`].
    pub accent_text: Color,
    pub danger: Color,
    pub danger_hover: Color,
    pub success: Color,
    /// Foreground of disabled controls (distinct from `text_muted`, T34a).
    pub disabled_fg: Color,
    /// Fill behind disabled controls.
    pub disabled_bg: Color,
    /// Warning accent (badges, inline cautions).
    pub warning: Color,
    /// Informational accent (hints, links).
    pub info: Color,
    /// Text selection highlight (translucent, T34b).
    pub selection: Color,
    /// Text caret colour (T34b).
    pub caret: Color,
    /// Tightest corner: inputs, small controls, and badges' inner shapes.
    pub radius_sm: f32,
    /// Cards, menus, and select panels.
    pub radius_md: f32,
    /// Dialogs and full-size sheets.
    pub radius_lg: f32,
    /// Fully rounded pills, switches, and slider thumbs.
    pub radius_full: f32,
    /// Hairline border of a resting control.
    pub border_hairline: f32,
    /// Focus ring and the selected outline of a control.
    pub border_thick: f32,
    /// 4px — inside a control, between its glyph and its edge.
    pub space_xs: f32,
    /// 8px — between controls in a row.
    pub space_sm: f32,
    /// 12px — between grouped cards and inside a card's body.
    pub space_md: f32,
    /// 16px — card padding and window gutters on a narrow window.
    pub space_lg: f32,
    /// 20px — the window gutter of the catalog.
    pub space_xl: f32,
    /// 24px — the generous gutter of a full-size window.
    pub space_2xl: f32,
    /// 12px — badges, metadata, and shortcut hints.
    pub font_xs: f32,
    /// 13px — control labels and list rows.
    pub font_sm: f32,
    /// 14px — body copy inside a card.
    pub font_md: f32,
    /// 15px — a card's subordinate heading.
    pub font_lg: f32,
    /// 17px — a dialog title.
    pub font_title: f32,
    /// 22px — the page heading.
    pub font_heading: f32,
    /// Standard interactive control height (buttons, text fields, selects,
    /// stepper rows, accordion headers share one height so rows line up).
    pub control_h: f32,
    /// Standard list/menu row height (menus, tabs, table body rows, tree
    /// rows share one height).
    pub row_h: f32,
    /// Compact control-row height (checkbox/radio/switch rows, the slider
    /// lane, and dense list rows).
    pub row_h_compact: f32,
    /// Table header row height (a documented variant taller than `row_h`).
    pub header_h: f32,
    /// Select/combobox option row height (a documented variant between
    /// `row_h` and `control_h`).
    pub option_h: f32,
    /// Toast pill height (a documented variant taller than `control_h`).
    pub toast_h: f32,
    /// Inner padding of a scroll container's content area on every side.
    /// 8px reserves the 3px outer focus-ring reach (`focus_gap` +
    /// `border_thick`) plus 5px of breathing room, so a focused control
    /// at the container edge keeps its full ring inside the clip.
    pub scroll_pad: f32,
    /// Widest shared form-field column (`field_with` wrappers and the
    /// catalog's full-width fields cap here; narrower containers shrink
    /// the column to fit — see `field_column_width` in `widgets::field`).
    pub field_max_w: f32,
    /// Subtle depth for cards and resting buttons.
    pub shadow_sm: BoxShadow,
    /// Floating depth for select menus and toasts.
    pub shadow_md: BoxShadow,
    /// Modal depth for dialogs.
    pub shadow_lg: BoxShadow,
    /// Per-role text style overrides; `None` = derived from the font
    /// scale above (see [`Theme::text_style`]).
    pub text_role_overrides: [Option<TextStyle>; 7],
}

/// Semantic text roles (T33f): one style per textual purpose, resolved
/// against the theme's font scale unless overridden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRole {
    Display,
    Heading,
    Body,
    Label,
    Caption,
    Mono,
    Numeric,
}

impl TextRole {
    const fn index(self) -> usize {
        match self {
            TextRole::Display => 0,
            TextRole::Heading => 1,
            TextRole::Body => 2,
            TextRole::Label => 3,
            TextRole::Caption => 4,
            TextRole::Mono => 5,
            TextRole::Numeric => 6,
        }
    }
}

/// Resolved style for one [`TextRole`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub family: FontFamily,
    pub font_size: f32,
    pub weight: FontWeight,
    /// Font style for the role (T33d); every default role is upright.
    pub font_style: FontStyle,
    pub line_height: Option<f32>,
    pub letter_spacing: Option<f32>,
}

impl Theme {
    /// Style for `role`: the per-role override when set, else the
    /// default derived from this theme's font scale (defaults reproduce
    /// today's widget sizes, so nothing changes unless overridden).
    #[must_use]
    pub fn text_style(&self, role: TextRole) -> TextStyle {
        if let Some(style) = self.text_role_overrides[role.index()] {
            return style;
        }
        match role {
            TextRole::Display => TextStyle {
                family: FontFamily::Sans,
                font_size: self.font_heading * 1.25,
                weight: FontWeight::SemiBold,
                font_style: FontStyle::Normal,
                line_height: Some(1.15),
                letter_spacing: None,
            },
            TextRole::Heading => TextStyle {
                family: FontFamily::Sans,
                font_size: self.font_title,
                weight: FontWeight::SemiBold,
                font_style: FontStyle::Normal,
                line_height: Some(1.25),
                letter_spacing: None,
            },
            TextRole::Body => TextStyle {
                family: FontFamily::Sans,
                font_size: self.font_md,
                weight: FontWeight::Regular,
                font_style: FontStyle::Normal,
                line_height: None,
                letter_spacing: None,
            },
            TextRole::Label => TextStyle {
                family: FontFamily::Sans,
                font_size: self.font_sm,
                weight: FontWeight::Medium,
                font_style: FontStyle::Normal,
                line_height: None,
                letter_spacing: None,
            },
            TextRole::Caption => TextStyle {
                family: FontFamily::Sans,
                font_size: self.font_xs,
                weight: FontWeight::Regular,
                font_style: FontStyle::Normal,
                line_height: Some(1.4),
                letter_spacing: None,
            },
            TextRole::Mono => TextStyle {
                family: FontFamily::Monospace,
                font_size: self.font_md,
                weight: FontWeight::Regular,
                font_style: FontStyle::Normal,
                line_height: None,
                letter_spacing: None,
            },
            TextRole::Numeric => TextStyle {
                family: FontFamily::Sans,
                font_size: self.font_md,
                weight: FontWeight::Regular,
                font_style: FontStyle::Normal,
                line_height: None,
                letter_spacing: None,
            },
        }
    }

    /// Overrides one role's style (builder style, returns the theme).
    #[must_use]
    pub fn with_text_role(mut self, role: TextRole, style: TextStyle) -> Self {
        self.text_role_overrides[role.index()] = Some(style);
        self
    }

    /// High-contrast variant (Phase 7/J7, applied when the OS reports
    /// Increase Contrast): boundaries and secondary text strengthen to
    /// the next token rung. Contrast targets only meet or beat the base
    /// ramp (P5), never below it.
    #[must_use]
    pub fn high_contrast(mut self) -> Self {
        self.border = self.border_strong;
        self.border_strong = if self.dark {
            Color::rgb(205, 211, 221)
        } else {
            Color::rgb(52, 60, 76)
        };
        self.text_muted = self.text_secondary;
        self.disabled_fg = self.text_secondary;
        self
    }

    /// Reduce-Transparency variant (Phase 7/J7): scrims go near-opaque
    /// and the translucent accent tint strengthens, so overlays never
    /// depend on seeing through them.
    #[must_use]
    pub fn opaque(mut self) -> Self {
        self.scrim = Color::rgba(0, 0, 0, 205);
        self.scrim_strong = Color::rgba(0, 0, 0, 235);
        let tint = self.accent_subtle;
        self.accent_subtle = Color::rgba(tint.r, tint.g, tint.b, tint.a.saturating_mul(3));
        self
    }

    /// Scales the type ramp (Phase 7/J7). macOS exposes no global UI
    /// text-scale API, so this app-level scale is the documented hook:
    /// `theme.with_text_scale(1.25)` for larger-text modes.
    #[must_use]
    pub fn with_text_scale(mut self, scale: f32) -> Self {
        let s = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        self.font_xs *= s;
        self.font_sm *= s;
        self.font_md *= s;
        self.font_lg *= s;
        self.font_title *= s;
        self.font_heading *= s;
        self
    }
}

impl Theme {
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            dark: true,
            bg: Color::rgb(14, 17, 22),
            surface: Color::rgb(27, 32, 41),
            surface_elevated: Color::rgb(45, 52, 66),
            surface_hover: Color::rgb(53, 60, 75),
            surface_active: Color::rgb(63, 71, 88),
            input_bg: Color::rgb(37, 43, 54),
            border: Color::rgb(74, 82, 96),
            border_strong: Color::rgb(140, 148, 164),
            focus_ring: Color::rgb(110, 168, 254),
            focus_gap: 1.0,
            switch_off: Color::rgb(132, 140, 154),
            switch_off_hover: Color::rgb(118, 126, 140),
            text: Color::rgb(243, 245, 248),
            text_secondary: Color::rgb(194, 201, 214),
            text_muted: Color::rgb(176, 184, 198),
            accent: Color::rgb(110, 168, 254),
            accent_hover: Color::rgb(125, 179, 255),
            accent_active: Color::rgb(92, 151, 236),
            accent_subtle: Color::rgba(110, 168, 254, 40),
            scrim: Color::rgba(0, 0, 0, 90),
            scrim_strong: Color::rgba(0, 0, 0, 145),
            accent_text: Color::rgb(10, 16, 28),
            danger: Color::rgb(248, 113, 113),
            danger_hover: Color::rgb(252, 165, 165),
            success: Color::rgb(74, 222, 128),
            disabled_fg: Color::rgb(140, 148, 162),
            disabled_bg: Color::rgb(45, 52, 66),
            warning: Color::rgb(251, 191, 36),
            info: Color::rgb(147, 197, 253),
            selection: Color::rgba(110, 168, 254, 140),
            caret: Color::rgb(110, 168, 254),
            radius_sm: 6.0,
            radius_md: 10.0,
            radius_lg: 14.0,
            radius_full: 999.0,
            border_hairline: 1.0,
            border_thick: 2.0,
            space_xs: 4.0,
            space_sm: 8.0,
            space_md: 12.0,
            space_lg: 16.0,
            space_xl: 20.0,
            space_2xl: 24.0,
            font_xs: 12.0,
            font_sm: 13.0,
            font_md: 14.0,
            font_lg: 15.0,
            font_title: 17.0,
            font_heading: 22.0,
            control_h: 34.0,
            row_h: 28.0,
            row_h_compact: 24.0,
            header_h: 32.0,
            option_h: 30.0,
            toast_h: 38.0,
            scroll_pad: 8.0,
            field_max_w: 480.0,
            shadow_sm: BoxShadow::new(0.0, 1.0, 2.0, 0.0, Color::rgba(0, 0, 0, 90)),
            shadow_md: BoxShadow::new(0.0, 4.0, 14.0, 0.0, Color::rgba(0, 0, 0, 115)),
            text_role_overrides: [None; 7],
            shadow_lg: BoxShadow::new(0.0, 10.0, 28.0, 0.0, Color::rgba(0, 0, 0, 135)),
        }
    }

    #[must_use]
    /// The dark or light theme for an OS appearance flag (B1).
    pub const fn for_dark(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }

    #[must_use]
    pub const fn light() -> Self {
        Self {
            dark: false,
            bg: Color::rgb(210, 214, 224),
            surface: Color::rgb(228, 230, 238),
            surface_elevated: Color::rgb(240, 242, 247),
            surface_hover: Color::rgb(212, 215, 226),
            surface_active: Color::rgb(192, 197, 210),
            input_bg: Color::rgb(255, 255, 255),
            border: Color::rgb(164, 172, 186),
            border_strong: Color::rgb(102, 112, 130),
            focus_ring: Color::rgb(22, 78, 196),
            focus_gap: 1.0,
            switch_off: Color::rgb(108, 118, 134),
            switch_off_hover: Color::rgb(96, 106, 122),
            text: Color::rgb(20, 22, 26),
            text_secondary: Color::rgb(58, 66, 82),
            text_muted: Color::rgb(70, 78, 92),
            accent: Color::rgb(22, 78, 196),
            accent_hover: Color::rgb(38, 102, 230),
            accent_active: Color::rgb(20, 72, 180),
            accent_subtle: Color::rgba(22, 78, 196, 26),
            scrim: Color::rgba(0, 0, 0, 90),
            scrim_strong: Color::rgba(0, 0, 0, 145),
            accent_text: Color::rgb(255, 255, 255),
            danger: Color::rgb(176, 30, 30),
            danger_hover: Color::rgb(198, 36, 36),
            success: Color::rgb(16, 105, 58),
            disabled_fg: Color::rgb(112, 120, 135),
            disabled_bg: Color::rgb(221, 225, 233),
            warning: Color::rgb(180, 83, 9),
            info: Color::rgb(37, 99, 235),
            selection: Color::rgba(22, 78, 196, 140),
            caret: Color::rgb(22, 78, 196),
            radius_sm: 6.0,
            radius_md: 10.0,
            radius_lg: 14.0,
            radius_full: 999.0,
            border_hairline: 1.0,
            border_thick: 2.0,
            space_xs: 4.0,
            space_sm: 8.0,
            space_md: 12.0,
            space_lg: 16.0,
            space_xl: 20.0,
            space_2xl: 24.0,
            font_xs: 12.0,
            font_sm: 13.0,
            font_md: 14.0,
            font_lg: 15.0,
            font_title: 17.0,
            font_heading: 22.0,
            control_h: 34.0,
            row_h: 28.0,
            row_h_compact: 24.0,
            header_h: 32.0,
            option_h: 30.0,
            toast_h: 38.0,
            scroll_pad: 8.0,
            field_max_w: 480.0,
            shadow_sm: BoxShadow::new(0.0, 1.0, 2.0, 0.0, Color::rgba(16, 20, 30, 18)),
            shadow_md: BoxShadow::new(0.0, 4.0, 14.0, 0.0, Color::rgba(16, 20, 30, 26)),
            text_role_overrides: [None; 7],
            shadow_lg: BoxShadow::new(0.0, 10.0, 28.0, 0.0, Color::rgba(16, 20, 30, 34)),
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

    /// Foreground for text/glyphs painted on `accent_subtle` fills
    /// (badges, selected-row checks): `accent` itself reaches only
    /// ~3.5:1 on the composited tint, so each theme steps outward —
    /// a pale blue in dark, a deep blue in light — clearing 4.5:1
    /// on the tint over every surface (unit-tested).
    #[must_use]
    pub fn accent_on_subtle(&self) -> Color {
        if self.dark {
            Color::rgb(178, 216, 255)
        } else {
            Color::rgb(12, 52, 158)
        }
    }
}

mod css;

#[cfg(test)]
mod tests;

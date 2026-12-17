//! HSV colour picker: a swatch over a hue slider, state owned by the app.

use zelo_core::{Color, SemanticRole};

use super::controls::slider;
use super::controls_auto::slider_auto;
use crate::{El, InteractionState, Theme};

/// HSV colour-picker state (hue in degrees, saturation/value in `0.0..=1.0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorPickerState {
    hue: f32,
    saturation: f32,
    value: f32,
}

impl ColorPickerState {
    #[must_use]
    pub fn new(color: Color) -> Self {
        let (hue, saturation, value) = rgb_to_hsv(color);
        Self {
            hue,
            saturation,
            value,
        }
    }

    #[must_use]
    pub const fn hue(&self) -> f32 {
        self.hue
    }

    #[must_use]
    pub const fn saturation(&self) -> f32 {
        self.saturation
    }

    #[must_use]
    pub const fn value(&self) -> f32 {
        self.value
    }

    pub fn set_hue(&mut self, hue: f32) -> bool {
        let hue = hue.rem_euclid(360.0);
        let changed = hue != self.hue;
        self.hue = hue;
        changed
    }

    pub fn set_saturation(&mut self, saturation: f32) -> bool {
        let saturation = saturation.clamp(0.0, 1.0);
        let changed = saturation != self.saturation;
        self.saturation = saturation;
        changed
    }

    pub fn set_value(&mut self, value: f32) -> bool {
        let value = value.clamp(0.0, 1.0);
        let changed = value != self.value;
        self.value = value;
        changed
    }

    #[must_use]
    pub fn color(&self) -> Color {
        hsv_to_rgb(self.hue, self.saturation, self.value)
    }
}

/// Colour picker face: a large swatch of the current colour over a hue slider.
#[must_use]
#[track_caller]
pub fn color_picker(
    theme: &Theme,
    label: &str,
    state: &ColorPickerState,
    width: f32,
    interaction: InteractionState,
) -> El {
    color_picker_core(
        theme,
        label,
        state,
        width,
        super::PaintMode::Baked(interaction),
    )
}

/// Shared colour-picker body (ADR 0011): sliders paint per mode.
#[track_caller]
pub(crate) fn color_picker_core(
    theme: &Theme,
    label: &str,
    state: &ColorPickerState,
    width: f32,
    mode: super::PaintMode,
) -> El {
    let hex = format!(
        "#{:02X}{:02X}{:02X}",
        state.color().r,
        state.color().g,
        state.color().b
    );
    // Caption is display-only text (`text_display`, no node label) so the
    // slider keeps its own accessibility name and label-based tests stay intact.
    let slider_for = |name: &str, caption: &str, value: f32| {
        let control = match mode {
            super::PaintMode::Baked(interaction) => slider(theme, name, value, width, interaction),
            super::PaintMode::Auto(enabled) => slider_auto(theme, name, value, width, enabled),
        };
        crate::col()
            .gap(theme.space_xs)
            .child(
                El::new()
                    .text_display(caption)
                    .font_size(theme.font_xs)
                    .fg(theme.text_muted)
                    .text_wrap(false),
            )
            .child(control)
    };
    crate::col()
        .role(SemanticRole::Container)
        .label(label)
        .gap(theme.space_sm)
        .w(width)
        .children([
            El::new()
                .w(width)
                .h(56.0)
                .bg(state.color())
                .border(theme.border_hairline, theme.border)
                .radius(theme.radius_md),
            slider_for("Hue", "Hue", state.hue() / 360.0),
            slider_for("Saturation", "Saturation", state.saturation()),
            slider_for("Value", "Brightness", state.value()),
            crate::text(hex)
                .font_size(theme.font_sm)
                .fg(theme.text_secondary)
                .text_wrap(false),
        ])
}

fn rgb_to_hsv(color: Color) -> (f32, f32, f32) {
    let r = f32::from(color.r) / 255.0;
    let g = f32::from(color.g) / 255.0;
    let b = f32::from(color.b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let saturation = if max == 0.0 { 0.0 } else { delta / max };
    (hue.rem_euclid(360.0), saturation, max)
}

fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> Color {
    let h = hue.rem_euclid(360.0) / 60.0;
    let c = value * saturation;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = value - c;
    let (r, g, b) = if h < 1.0 {
        (c, x, 0.0)
    } else if h < 2.0 {
        (x, c, 0.0)
    } else if h < 3.0 {
        (0.0, c, x)
    } else if h < 4.0 {
        (0.0, x, c)
    } else if h < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let channel = |v: f32| ((v + m) * 255.0).round() as u8;
    Color::rgb(channel(r), channel(g), channel(b))
}

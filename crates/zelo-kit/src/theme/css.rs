//! Single-source theme → CSS custom-properties exporter.
//!
//! [`Theme::to_css_vars`] renders every color, spacing, radius, font,
//! control-height, and shadow token as a deterministic `--zelo-*`
//! custom property, so a stylesheet (or the `zelo-web` document root)
//! can mirror the exact tokens the native widgets paint with. Output
//! order is fixed by the token list below — never by hash maps.

use zelo_core::{BoxShadow, Color};

use super::Theme;

impl Theme {
    /// CSS custom properties for this theme as a `:root { … }` block,
    /// including a matching `color-scheme` declaration. Deterministic:
    /// equal themes always render byte-identical strings.
    #[must_use]
    #[allow(clippy::wrong_self_convention)]
    pub fn to_css_vars(&self) -> String {
        self.css_block(":root")
    }

    /// Both built-in themes in one stylesheet: light on `:root`, dark
    /// under `:root[data-zelo-theme="dark"]`. Hosts that toggle the
    /// attribute swap token sets without re-rendering anything.
    #[must_use]
    pub fn css_vars_light_and_dark() -> String {
        let mut out = Self::light().css_block(":root");
        out.push_str(&Self::dark().css_block(":root[data-zelo-theme=\"dark\"]"));
        out
    }

    fn css_block(&self, selector: &str) -> String {
        let mut out = String::new();
        out.push_str(selector);
        out.push_str(" {\n");
        out.push_str(&format!(
            "  color-scheme: {};\n",
            if self.dark { "dark" } else { "light" }
        ));
        out.push_str(&format!("  --zelo-dark: {};\n", u8::from(self.dark)));
        push_color(&mut out, "bg", self.bg);
        push_color(&mut out, "surface", self.surface);
        push_color(&mut out, "surface-elevated", self.surface_elevated);
        push_color(&mut out, "surface-hover", self.surface_hover);
        push_color(&mut out, "surface-active", self.surface_active);
        push_color(&mut out, "input-bg", self.input_bg);
        push_color(&mut out, "border", self.border);
        push_color(&mut out, "border-strong", self.border_strong);
        push_color(&mut out, "focus-ring", self.focus_ring);
        push_px(&mut out, "focus-gap", self.focus_gap);
        push_color(&mut out, "switch-off", self.switch_off);
        push_color(&mut out, "switch-off-hover", self.switch_off_hover);
        push_color(&mut out, "text", self.text);
        push_color(&mut out, "text-secondary", self.text_secondary);
        push_color(&mut out, "text-muted", self.text_muted);
        push_color(&mut out, "accent", self.accent);
        push_color(&mut out, "accent-hover", self.accent_hover);
        push_color(&mut out, "accent-active", self.accent_active);
        push_color(&mut out, "accent-subtle", self.accent_subtle);
        push_color(&mut out, "scrim", self.scrim);
        push_color(&mut out, "scrim-strong", self.scrim_strong);
        push_color(&mut out, "accent-text", self.accent_text);
        push_color(&mut out, "danger", self.danger);
        push_color(&mut out, "danger-hover", self.danger_hover);
        push_color(&mut out, "success", self.success);
        push_color(&mut out, "disabled-fg", self.disabled_fg);
        push_color(&mut out, "disabled-bg", self.disabled_bg);
        push_color(&mut out, "warning", self.warning);
        push_color(&mut out, "info", self.info);
        push_color(&mut out, "selection", self.selection);
        push_color(&mut out, "caret", self.caret);
        push_px(&mut out, "radius-sm", self.radius_sm);
        push_px(&mut out, "radius-md", self.radius_md);
        push_px(&mut out, "radius-lg", self.radius_lg);
        push_px(&mut out, "radius-full", self.radius_full);
        push_px(&mut out, "border-hairline", self.border_hairline);
        push_px(&mut out, "border-thick", self.border_thick);
        push_px(&mut out, "space-xs", self.space_xs);
        push_px(&mut out, "space-sm", self.space_sm);
        push_px(&mut out, "space-md", self.space_md);
        push_px(&mut out, "space-lg", self.space_lg);
        push_px(&mut out, "space-xl", self.space_xl);
        push_px(&mut out, "space-2xl", self.space_2xl);
        push_px(&mut out, "font-xs", self.font_xs);
        push_px(&mut out, "font-sm", self.font_sm);
        push_px(&mut out, "font-md", self.font_md);
        push_px(&mut out, "font-lg", self.font_lg);
        push_px(&mut out, "font-title", self.font_title);
        push_px(&mut out, "font-heading", self.font_heading);
        push_px(&mut out, "control-h", self.control_h);
        push_px(&mut out, "row-h", self.row_h);
        push_px(&mut out, "row-h-compact", self.row_h_compact);
        push_px(&mut out, "header-h", self.header_h);
        push_px(&mut out, "option-h", self.option_h);
        push_px(&mut out, "toast-h", self.toast_h);
        push_px(&mut out, "scroll-pad", self.scroll_pad);
        push_px(&mut out, "field-max-w", self.field_max_w);
        push_shadow(&mut out, "shadow-sm", &self.shadow_sm);
        push_shadow(&mut out, "shadow-md", &self.shadow_md);
        push_shadow(&mut out, "shadow-lg", &self.shadow_lg);
        out.push_str("}\n");
        out
    }
}

/// `#rrggbb` for opaque colors, `rgba(r, g, b, a)` otherwise
/// (`a` rendered in thousandths so output is exact and stable).
#[must_use]
pub fn css_color(color: Color) -> String {
    if color.a == 255 {
        format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
    } else {
        let thousandths = (u32::from(color.a) * 1000 + 127) / 255;
        format!(
            "rgba({}, {}, {}, {}.{:03})",
            color.r,
            color.g,
            color.b,
            thousandths / 1000,
            thousandths % 1000
        )
    }
}

/// `"<value>px"`; non-finite values render as `0px`.
#[must_use]
pub fn css_px(value: f32) -> String {
    if value.is_finite() {
        format!("{value}px")
    } else {
        "0px".to_owned()
    }
}

fn push_color(out: &mut String, name: &str, color: Color) {
    out.push_str(&format!("  --zelo-{name}: {};\n", css_color(color)));
}

fn push_px(out: &mut String, name: &str, value: f32) {
    out.push_str(&format!("  --zelo-{name}: {};\n", css_px(value)));
}

fn push_shadow(out: &mut String, name: &str, shadow: &BoxShadow) {
    out.push_str(&format!(
        "  --zelo-{name}: {} {} {} {} {};\n",
        css_px(shadow.offset_x),
        css_px(shadow.offset_y),
        css_px(shadow.blur),
        css_px(shadow.spread),
        css_color(shadow.color)
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_block_uses_root_and_light_scheme() {
        let css = Theme::light().to_css_vars();
        assert!(css.starts_with(":root {\n"), "block shape: {css}");
        assert!(css.contains("color-scheme: light;"), "{css}");
        assert!(css.contains("--zelo-dark: 0;"), "{css}");
        // Light bg rgb(210, 214, 224).
        assert!(css.contains("--zelo-bg: #d2d6e0;"), "{css}");
        assert!(css.contains("--zelo-radius-full: 999px;"), "{css}");
        assert!(css.contains("--zelo-space-2xl: 24px;"), "{css}");
        assert!(css.ends_with("}\n"), "{css}");
    }

    #[test]
    fn dark_block_uses_dark_scheme_and_ramp() {
        let css = Theme::dark().to_css_vars();
        assert!(css.contains("color-scheme: dark;"), "{css}");
        assert!(css.contains("--zelo-dark: 1;"), "{css}");
        // Dark bg rgb(14, 17, 22).
        assert!(css.contains("--zelo-bg: #0e1116;"), "{css}");
        // Translucent tokens render rgba() with a stable alpha.
        assert!(css.contains("--zelo-scrim: rgba(0, 0, 0, 0.353);"), "{css}");
    }

    #[test]
    fn output_is_deterministic() {
        assert_eq!(Theme::light().to_css_vars(), Theme::light().to_css_vars());
        assert_eq!(Theme::dark().to_css_vars(), Theme::dark().to_css_vars());
        assert_eq!(
            Theme::css_vars_light_and_dark(),
            Theme::css_vars_light_and_dark()
        );
    }

    #[test]
    fn both_themes_block_has_dark_selector() {
        let css = Theme::css_vars_light_and_dark();
        assert!(css.contains(":root {\n"), "{css}");
        assert!(css.contains(":root[data-zelo-theme=\"dark\"] {\n"), "{css}");
        assert!(css.contains("--zelo-bg: #0e1116;"), "{css}");
    }

    #[test]
    fn shadows_render_as_box_shadow_values() {
        let css = Theme::light().to_css_vars();
        assert!(
            css.contains("--zelo-shadow-sm: 0px 1px 2px 0px rgba(16, 20, 30, 0.071);"),
            "{css}"
        );
    }

    #[test]
    fn customized_theme_flows_into_vars() {
        let theme = Theme::light().with_text_scale(2.0);
        let css = theme.to_css_vars();
        assert!(css.contains("--zelo-font-md: 28px;"), "{css}");
        // Non-font tokens are untouched by the scale.
        assert!(css.contains("--zelo-space-md: 12px;"), "{css}");
    }
}

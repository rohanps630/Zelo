//! Theme → CSS custom-property sync for the document root.
//!
//! [`theme_css_vars`] is the pure half (host-testable everywhere):
//! it renders [`Theme::to_css_vars`] verbatim. [`sync_theme_css_vars`]
//! is the DOM half: on `wasm32` it pushes every `--zelo-*` property
//! onto the document element's inline style, so page CSS written
//! against `var(--zelo-…)` tracks the exact tokens the widgets use.
//! Off `wasm32` the sync half is an error, never a silent no-op.

use zelo::kit::Theme;

/// Renders `theme` as CSS custom properties (see [`Theme::to_css_vars`]).
#[must_use]
pub fn theme_css_vars(theme: &Theme) -> String {
    theme.to_css_vars()
}

/// Parses rendered `--zelo-*` declarations into ordered `(name, value)`
/// pairs, skipping selectors, braces, and non-custom declarations
/// such as `color-scheme`. Pure string work — no DOM involved.
#[must_use]
pub fn parse_css_vars(css: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for line in css.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("--zelo-") else {
            continue;
        };
        let Some((name, value)) = rest.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_end_matches(';').trim();
        pairs.push((format!("--zelo-{name}"), value.to_owned()));
    }
    pairs
}

/// Pushes every `--zelo-*` property of `theme` onto the document
/// element's inline style. `wasm32` only; see the module docs.
pub fn sync_theme_css_vars(theme: &Theme) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;

        let document = web_sys::window()
            .and_then(|window| window.document())
            .ok_or_else(|| "no DOM document".to_owned())?;
        let root = document
            .document_element()
            .ok_or_else(|| "document has no root element".to_owned())?;
        let root = root
            .dyn_into::<web_sys::HtmlElement>()
            .map_err(|_| "document root is not an HtmlElement".to_owned())?;
        let style = root.style();
        for (name, value) in parse_css_vars(&theme.to_css_vars()) {
            style
                .set_property(&name, &value)
                .map_err(|_| format!("failed to set CSS property {name}"))?;
        }
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = theme;
        Err("theme CSS sync requires the wasm32 DOM".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every token `Theme::to_css_vars` must emit, in emission order.
    /// This is the drift guard: a token added to `Theme` without a CSS
    /// line (or renamed here) fails loudly on the next run.
    const EXPECTED_VARS: &[&str] = &[
        "dark",
        "bg",
        "surface",
        "surface-elevated",
        "surface-hover",
        "surface-active",
        "input-bg",
        "border",
        "border-strong",
        "focus-ring",
        "focus-gap",
        "switch-off",
        "switch-off-hover",
        "text",
        "text-secondary",
        "text-muted",
        "accent",
        "accent-hover",
        "accent-active",
        "accent-subtle",
        "scrim",
        "scrim-strong",
        "accent-text",
        "danger",
        "danger-hover",
        "success",
        "disabled-fg",
        "disabled-bg",
        "warning",
        "info",
        "selection",
        "caret",
        "radius-sm",
        "radius-md",
        "radius-lg",
        "radius-full",
        "border-hairline",
        "border-thick",
        "space-xs",
        "space-sm",
        "space-md",
        "space-lg",
        "space-xl",
        "space-2xl",
        "font-xs",
        "font-sm",
        "font-md",
        "font-lg",
        "font-title",
        "font-heading",
        "control-h",
        "row-h",
        "row-h-compact",
        "header-h",
        "option-h",
        "toast-h",
        "scroll-pad",
        "field-max-w",
        "shadow-sm",
        "shadow-md",
        "shadow-lg",
    ];

    #[test]
    fn every_theme_token_appears_in_css_vars() {
        for theme in [Theme::light(), Theme::dark()] {
            let css = theme_css_vars(&theme);
            for name in EXPECTED_VARS {
                let needle = format!("--zelo-{name}:");
                assert!(css.contains(&needle), "missing {needle} in:\n{css}");
            }
        }
    }

    #[test]
    fn parse_css_vars_round_trips_names_in_order() {
        let pairs = parse_css_vars(&Theme::dark().to_css_vars());
        assert_eq!(pairs.len(), EXPECTED_VARS.len());
        for (pair, expected) in pairs.iter().zip(EXPECTED_VARS.iter()) {
            assert_eq!(pair.0, format!("--zelo-{expected}"));
            assert!(!pair.1.is_empty(), "empty value for {}", pair.0);
            assert!(!pair.1.ends_with(';'), "stray semicolon in {:?}", pair.1);
        }
        // Dark bg rgb(17, 20, 25) is the second declaration.
        assert_eq!(pairs[1].1, "#111419");
    }

    #[test]
    fn parse_css_vars_skips_non_custom_lines() {
        let pairs = parse_css_vars(":root {\n  color-scheme: dark;\n  --zelo-bg: #111419;\n}\n");
        assert_eq!(pairs, [("--zelo-bg".to_owned(), "#111419".to_owned())]);
    }

    #[test]
    fn sync_is_explicit_about_non_wasm_hosts() {
        #[cfg(not(target_arch = "wasm32"))]
        assert!(sync_theme_css_vars(&Theme::light()).is_err());
    }
}

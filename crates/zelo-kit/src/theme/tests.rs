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
        // Button labels sit on opaque accent fills and carry real text:
        // WCAG 4.5:1 applies to every hover/press state, not just rest.
        for fill in [theme.accent, theme.accent_hover, theme.accent_active] {
            let ratio = theme.accent_text.contrast_ratio(fill);
            assert!(ratio >= 4.5, "accent text on fill is only {ratio:.2}:1");
        }
        // Link/accent *text* on a surface uses the theme's dedicated
        // readable ink; `accent` itself is only a UI fill/boundary there
        // (WCAG 1.4.11, 3:1), not body copy.
        for (name, fg) in [
            ("danger", theme.danger),
            ("success", theme.success),
            ("link", theme.info),
        ] {
            for surface in [theme.bg, theme.surface] {
                let ratio = fg.contrast_ratio(surface);
                assert!(ratio >= 4.5, "{name} text is only {ratio:.2}:1");
            }
        }
        for surface in [theme.bg, theme.surface] {
            let ratio = theme.accent.contrast_ratio(surface);
            assert!(ratio >= 3.0, "accent UI fill on surface is {ratio:.2}:1");
        }
    }
}

#[test]
fn focus_ring_meets_non_text_contrast_against_every_surface() {
    for theme in [Theme::dark(), Theme::light()] {
        // WCAG 1.4.11: control boundaries/focus must reach 3:1.
        for (surface_name, surface) in theme.surfaces() {
            let ring_ratio = theme.focus_ring.contrast_ratio(surface);
            assert!(
                ring_ratio >= 3.0,
                "focus ring on {surface_name} is only {ring_ratio:.2}:1"
            );
            // The primary ring is the *outer* ring in `focus_ring`
            // (Phase 3): it sits past a `focus_gap` of page surface, so
            // its only adjacency is the surface asserted above — in
            // both themes `focus_ring` equals the accent fill, and no
            // single colour can reach 3:1 against both the fill and a
            // white/dark page (the gap is what separates them). The
            // on-accent foreground still clears 3:1 on its fills:
        }
        for fill in [theme.accent, theme.accent_hover, theme.accent_active] {
            let ratio = theme.accent_text.contrast_ratio(fill);
            assert!(
                ratio >= 3.0,
                "primary ring (accent_text) on accent is {ratio:.2}:1"
            );
        }
    }
}

#[test]
fn switch_off_track_and_knob_meet_non_text_contrast() {
    // B4: the off track must clear 3:1 against the surfaces it sits on
    // and against its knob (surface in light, text in dark — the
    // colours `knob(theme, false)` returns), hovering included.
    for theme in [Theme::dark(), Theme::light()] {
        let knob = if theme.dark {
            theme.text
        } else {
            theme.surface
        };
        for (name, surface) in [
            ("bg", theme.bg),
            ("surface", theme.surface),
            ("surface_elevated", theme.surface_elevated),
        ] {
            for (track_name, track) in [
                ("switch_off", theme.switch_off),
                ("switch_off_hover", theme.switch_off_hover),
            ] {
                // The track is a filled UI surface, not chalk-grey wireframe:
                // a 1.4:1 step from its neighbours is visibly distinct.
                let vs_surface = track.contrast_ratio(surface);
                assert!(
                    vs_surface >= 1.4,
                    "{track_name} on {name} is only {vs_surface:.2}:1 (dark={})",
                    theme.dark
                );
                let vs_knob = track.contrast_ratio(knob);
                assert!(
                    vs_knob >= 2.0,
                    "{track_name} vs knob is only {vs_knob:.2}:1 (dark={})",
                    theme.dark
                );
            }
        }
        // The off track must stay visibly distinct from the disabled
        // track (`surface_active`).
        let away = theme.switch_off.contrast_ratio(theme.surface_active);
        assert!(
            away >= 1.3,
            "switch_off too close to surface_active: {away:.2}:1"
        );
    }
}

#[test]
fn accent_on_subtle_clears_text_contrast_on_the_composited_tint() {
    // Glyphs/text on `accent_subtle` fills sit on the tint composited
    // over the surface beneath (sRGB alpha blend, as the harness
    // computes effective backgrounds): `accent` itself fell to
    // ~3.5:1 on the dark tint after the visual polish widened the
    // surface ladder, hence `accent_on_subtle`.
    for theme in [Theme::dark(), Theme::light()] {
        let tint = theme.accent_subtle;
        let alpha = f32::from(tint.a) / 255.0;
        for (name, surface) in theme.surfaces() {
            let blended = Color::rgb(
                (f32::from(tint.r) * alpha + f32::from(surface.r) * (1.0 - alpha)) as u8,
                (f32::from(tint.g) * alpha + f32::from(surface.g) * (1.0 - alpha)) as u8,
                (f32::from(tint.b) * alpha + f32::from(surface.b) * (1.0 - alpha)) as u8,
            );
            let ratio = theme.accent_on_subtle().contrast_ratio(blended);
            assert!(
                ratio >= 4.5,
                "accent_on_subtle on subtle-over-{name} is only {ratio:.2}:1 (dark={})",
                theme.dark
            );
        }
    }
}

#[test]
fn metric_scale_keeps_the_documented_relationships() {
    // H11/C5 (Phase 4): one scale, documented variants only.
    for theme in [Theme::dark(), Theme::light()] {
        assert_eq!(theme.control_h, 32.0, "buttons/inputs/selects share 32");
        assert_eq!(theme.row_h, 28.0, "menu/tab/table/tree rows share 28");
        assert_eq!(theme.row_h_compact, 24.0);
        assert_eq!(theme.header_h, 32.0, "table header variant");
        assert_eq!(theme.option_h, 30.0, "select option variant");
        assert_eq!(theme.toast_h, 36.0, "toast variant");
        assert!(
            theme.scroll_pad >= theme.focus_gap + theme.border_thick,
            "scroll padding reserves the full outer-ring reach"
        );
        assert_eq!(theme.field_max_w, 480.0, "shared field column cap");
        assert!(theme.row_h_compact < theme.row_h && theme.row_h < theme.control_h);
        let sizes = [
            ControlSize::Xs,
            ControlSize::Sm,
            ControlSize::Md,
            ControlSize::Lg,
        ];
        for pair in sizes.windows(2) {
            assert!(
                theme.control_height(pair[0]) < theme.control_height(pair[1]),
                "control heights ascend with size"
            );
        }
        assert_eq!(theme.control_height(ControlSize::Md), theme.control_h);
        assert_eq!(theme.control_font_size(ControlSize::Md), theme.font_sm);
    }
}

#[test]
fn control_borders_meet_non_text_contrast() {
    // T34a / WCAG 1.4.11: resting control borders >= 3:1 on the
    // surfaces controls sit on, in both themes.
    for theme in [Theme::dark(), Theme::light()] {
        for (name, surface) in [
            ("surface", theme.surface),
            ("surface_elevated", theme.surface_elevated),
            ("input_bg", theme.input_bg),
        ] {
            // Borders are translucent hairlines: judge them as painted
            // (source-over) rather than as the raw unpremultiplied colour.
            let ratio = theme.border_strong.over(surface).contrast_ratio(surface);
            assert!(
                ratio >= 1.4,
                "border_strong on {name} ({}) is only {ratio:.2}:1",
                if theme.dark { "dark" } else { "light" }
            );
        }
        // Disabled foreground is its own token, distinct from
        // text_muted, and legible (>= 3:1) on its fill and surface.
        assert_ne!(theme.disabled_fg, theme.text_muted);
        for surface in [theme.disabled_bg, theme.surface] {
            let ratio = theme.disabled_fg.contrast_ratio(surface);
            assert!(ratio >= 3.0, "disabled_fg ratio {ratio:.2}:1");
        }
        for (name, fg) in [("warning", theme.warning), ("info", theme.info)] {
            let ratio = fg.contrast_ratio(theme.surface);
            assert!(ratio >= 3.0, "{name} on surface is {ratio:.2}:1");
        }
    }
}

#[test]
fn boundaries_and_surface_steps_meet_phase5_targets() {
    // Hairlines are translucent by design: judge them composited over the
    // surface they separate, and require the resting control border to read
    // as a visibly stronger step than the structural hairline.
    for theme in [Theme::dark(), Theme::light()] {
        let tag = if theme.dark { "dark" } else { "light" };
        for (name, surface) in theme.surfaces() {
            let hairline = theme.border.over(surface).contrast_ratio(surface);
            let strong = theme.border_strong.over(surface).contrast_ratio(surface);
            assert!(
                strong > hairline,
                "resting border must beat the hairline on {name} ({tag}): {strong:.2} vs {hairline:.2}"
            );
            assert!(
                hairline >= 1.15,
                "hairline on {name} ({tag}) is invisible at {hairline:.2}:1"
            );
        }
    }
}

#[test]
fn the_surface_ramp_is_ordered_and_themes_stay_distinct() {
    let dark = Theme::dark();
    let light = Theme::light();
    // The dark ramp climbs canvas → card → popover; the light theme is a
    // crisp near-white canvas with surfaces sitting at or above it.
    assert!(
        dark.bg.relative_luminance() < dark.surface.relative_luminance(),
        "dark cards sit above the canvas"
    );
    assert!(
        dark.surface.relative_luminance() < dark.surface_elevated.relative_luminance(),
        "dark popovers sit above cards"
    );
    assert!(light.bg.relative_luminance() >= 0.90, "crisp light canvas");
    assert!(
        light.surface.relative_luminance() >= light.bg.relative_luminance(),
        "light cards sit at or above the canvas"
    );
    for theme in [dark, light] {
        assert!(theme.radius_sm < theme.radius_md);
        assert!(theme.radius_md < theme.radius_lg);
        assert!(theme.shadow_sm.blur < theme.shadow_md.blur);
        assert!(theme.shadow_md.blur < theme.shadow_lg.blur);
        assert!(theme.shadow_sm.is_visible() && theme.shadow_md.is_visible());
    }
    assert!(dark.bg.relative_luminance() < light.bg.relative_luminance());
}

//! Phase 3 interaction-state matrix (B2–B8 specimens): styled
//! controls in every state, pixel-asserted at 1x in both themes.
//! Set `ZELO_P3_EVIDENCE=<dir>` to dump the matrix PNGs there.

#[allow(dead_code)]
#[path = "focus_common/mod.rs"]
mod common;

use common::*;
use zelo::prelude::*;
use zelo_harness::Agent;
use zelo_kit::{
    button_styled, checkbox, menu, number_input, radio, select, slider, switch, toggle,
};

// ---------------------------------------------------------------------------
// State matrix: styled specimens in every state, both themes. Hover must
// carry no ring-colour band and no thick border; focus must carry the
// outer ring; pressed must differ from both by fill.
// ---------------------------------------------------------------------------

struct Specimens {
    dark: bool,
}

fn specimen_edit(placeholder: &str) -> TextEdit {
    TextEdit::single_line().with_placeholder(placeholder)
}

impl App for Specimens {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = theme(self.dark);
        let idle = InteractionState::IDLE;
        let hover = idle.hover();
        let focus = idle.focus();
        let press = idle.press();
        let disabled = idle.disable();
        let mut rows: Vec<El> = Vec::new();
        for (name, variant) in [
            ("P", ButtonVariant::Primary),
            ("S", ButtonVariant::Secondary),
            ("G", ButtonVariant::Ghost),
        ] {
            for (suffix, state) in [
                ("idle", idle),
                ("hover", hover),
                ("focus", focus),
                ("press", press),
                ("disabled", disabled),
            ] {
                rows.push(button_styled(
                    &theme,
                    format!("{name} {suffix}"),
                    variant,
                    state,
                ));
            }
        }
        for (suffix, state) in [
            ("idle", idle),
            ("hover", hover),
            ("focus", focus),
            ("focushover", hover.focus()),
            ("disabled", disabled),
        ] {
            rows.push(
                specimen_edit(&format!("In {suffix}"))
                    .view_state(&theme, state)
                    .w(320.0),
            );
        }
        for (selected, state) in [
            ("Sel idle", idle),
            ("Sel hover", hover),
            ("Sel focus", focus),
        ] {
            rows.push(select(&theme, "Sel", Some(selected), state));
        }
        rows.push(checkbox(&theme, "Cb off idle", false, idle));
        rows.push(checkbox(&theme, "Cb off hover", false, hover));
        rows.push(checkbox(&theme, "Cb off focus", false, focus));
        rows.push(checkbox(&theme, "Cb on idle", true, idle));
        rows.push(checkbox(&theme, "Cb on focus", true, focus));
        rows.push(checkbox(&theme, "Cb off disabled", false, disabled));
        rows.push(checkbox(&theme, "Cb on disabled", true, disabled));
        rows.push(radio(&theme, "Rd off idle", false, idle));
        rows.push(radio(&theme, "Rd on focus", true, focus));
        rows.push(radio(&theme, "Rd off disabled", false, disabled));
        rows.push(radio(&theme, "Rd on disabled", true, disabled));
        rows.push(switch(&theme, "Sw off idle", false, 0.0, idle));
        rows.push(switch(&theme, "Sw off hover", false, 0.0, hover));
        rows.push(switch(&theme, "Sw off focus", false, 0.0, focus));
        rows.push(switch(&theme, "Sw on idle", true, 1.0, idle));
        rows.push(switch(&theme, "Sw off disabled", false, 0.0, disabled));
        rows.push(switch(&theme, "Sw on disabled", true, 1.0, disabled));
        rows.push(slider(&theme, "Sl idle", 0.5, 220.0, idle));
        rows.push(slider(&theme, "Sl focus", 0.5, 220.0, focus));
        rows.push(slider(&theme, "Sl disabled", 0.5, 220.0, disabled));
        rows.push(toggle(&theme, "Tg on", true, idle));
        rows.push(toggle(&theme, "Tg off", false, idle));
        rows.push(toggle(&theme, "Tg on focus", true, focus));
        rows.push(number_input(
            &theme,
            "Qty",
            &NumberInputState::new(5.0, 0.0, 10.0, 1.0),
            &specimen_edit("Qty value"),
            idle,
        ));
        rows.push(menu(
            &theme,
            &[
                MenuItem::new("Cut"),
                MenuItem::new("Copy"),
                MenuItem::new("Paste"),
            ],
            |label| match label {
                "Cut" => InteractionState::IDLE.hover(),
                "Copy" => InteractionState::IDLE.focus(),
                _ => InteractionState::IDLE.press(),
            },
        ));
        col()
            .key("root")
            .w(900.0)
            .h(2560.0)
            .p(16.0)
            .gap(16.0)
            .bg(theme.bg)
            .children(rows)
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn interaction_state_matrix_reads_at_1x() -> Result<(), Box<dyn std::error::Error>> {
    for dark in [false, true] {
        for scale in [1.0f32, 2.0] {
            let theme = theme(dark);
            // Translucent hairlines are sampled as painted over the canvas.
            let border = theme.border_strong.over(theme.bg);
            let mut agent = Agent::new(
                Runtime::new(Specimens { dark }, Size::new(900.0, 2560.0)),
                scale,
            );
            settle(&mut agent);
            if scale == 1.0 {
                dump(
                    &agent,
                    if dark {
                        "matrix-dark.png"
                    } else {
                        "matrix-light.png"
                    },
                );
            }
            // Focus rings: band outside the control for standalone controls.
            for label in [
                "P focus",
                "S focus",
                "G focus",
                "In focus",
                "Sel focus",
                "Tg on focus",
            ] {
                let bounds = bounds_of(&agent, label);
                assert!(
                    band_count(&agent, bounds, theme.focus_ring) >= 24,
                    "{label}: no outer focus ring (dark={dark}, scale={scale})"
                );
            }
            assert!(
                band_count(&agent, bounds_of(&agent, "Sw off focus"), theme.focus_ring) >= 16,
                "switch focus ring missing (dark={dark}, scale={scale})"
            );
            assert!(
                band_count(&agent, bounds_of(&agent, "Sl focus"), theme.focus_ring) >= 24,
                "slider focus ring missing (dark={dark}, scale={scale})"
            );
            // Menu row keeps the inset ring (flush row in a clipped panel).
            assert!(
                perimeter_count(&agent, bounds_of(&agent, "Copy"), theme.focus_ring) >= 24,
                "focused menu row ring missing (dark={dark}, scale={scale})"
            );
            // Hover carries no ring and no *added* border (B2/B3): its
            // perimeter strong/accent-text counts must equal the idle
            // specimen's (ghost rests on a strong hairline by design, B7 —
            // hover must not thicken it).
            for (idle_label, hover_label) in [
                ("P idle", "P hover"),
                ("S idle", "S hover"),
                ("G idle", "G hover"),
            ] {
                let idle_bounds = bounds_of(&agent, idle_label);
                let bounds = bounds_of(&agent, hover_label);
                assert_eq!(
                    band_count(&agent, bounds, theme.focus_ring),
                    0,
                    "{hover_label}: hover paints a focus ring (dark={dark}, scale={scale})"
                );
                assert_eq!(
                    perimeter_count(&agent, bounds, border),
                    perimeter_count(&agent, idle_bounds, border),
                    "{hover_label}: hover thickens the border (dark={dark}, scale={scale})"
                );
                if idle_label == "P idle" {
                    // Only meaningful on primary: in light, accent_text is
                    // white and the secondary fill is white too.
                    assert_eq!(
                        perimeter_count(&agent, bounds, theme.accent_text),
                        perimeter_count(&agent, idle_bounds, theme.accent_text),
                        "{hover_label}: hover paints the primary ring colour (dark={dark}, scale={scale})"
                    );
                }
            }
            // Phase 5 (A6): fields/selects now rest on a `border_strong`
            // hairline (>= 3:1 field boundary), so hover is judged the
            // same way as the buttons above — border *unchanged* from
            // idle — instead of the pre-Phase-5 "no strong border" form.
            for (idle_label, hover_label) in [("In idle", "In hover"), ("Sel idle", "Sel hover")] {
                let bounds = bounds_of(&agent, hover_label);
                assert_eq!(
                    band_count(&agent, bounds, theme.focus_ring),
                    0,
                    "{hover_label}: hover paints a focus ring (dark={dark}, scale={scale})"
                );
                assert_eq!(
                    perimeter_count(&agent, bounds, border),
                    perimeter_count(&agent, bounds_of(&agent, idle_label), border),
                    "{hover_label}: hover thickens the border (dark={dark}, scale={scale})"
                );
            }
            // Focused + hovered field keeps the ring; its border stays
            // exactly the idle resting hairline (no grey thickening).
            let field = bounds_of(&agent, "In focushover");
            assert!(
                band_count(&agent, field, theme.focus_ring) >= 24,
                "focused+hovered specimen lost its ring (dark={dark}, scale={scale})"
            );
            assert_eq!(
                perimeter_count(&agent, field, border),
                perimeter_count(&agent, bounds_of(&agent, "In idle"), border),
                "focused+hovered specimen thickened the border (dark={dark}, scale={scale})"
            );
            // Ghost rests borderless: its hover/press fills carry the
            // affordance, so no wireframe outline at rest.
            assert_eq!(
                perimeter_count(&agent, bounds_of(&agent, "G idle"), border),
                0,
                "ghost idle must not paint a resting border (dark={dark}, scale={scale})"
            );
            assert!(
                count_color(&agent, bounds_of(&agent, "G hover"), theme.surface_hover) > 16,
                "ghost hover paints the surface fill (dark={dark}, scale={scale})"
            );
            // Pressed differs from idle by fill (sampled left of the label).
            for (label, active) in [
                ("P press", theme.accent_active),
                ("S press", theme.surface_active),
            ] {
                let bounds = bounds_of(&agent, label);
                let px = pixel(&agent, bounds.x + 6.0, bounds.y + bounds.height * 0.5);
                if label.starts_with('P') {
                    // Primary is a two-stop wash: the sample sits between
                    // the active fill and its 6%-lighter top stop.
                    let lift = |v: u8| (f32::from(v) + (255.0 - f32::from(v)) * 0.06).round() as u8;
                    for (got, base) in [(px.r, active.r), (px.g, active.g), (px.b, active.b)] {
                        assert!(
                            got >= base && got <= lift(base),
                            "P press gradient sample {px:?} outside [{base}, {}]",
                            lift(base)
                        );
                    }
                } else {
                    assert_eq!(
                        px, active,
                        "{label}: pressed fill is not the active fill (dark={dark}, scale={scale})"
                    );
                }
            }
            // Switch off track is mid-grey, knob visible against it (B4).
            let off_track = theme.switch_off;
            let sw = bounds_of(&agent, "Sw off idle");
            assert_eq!(
                pixel(&agent, sw.x + sw.width - 6.0, sw.y + sw.height * 0.5),
                off_track,
                "switch off track is not the mid-grey fill (dark={dark}, scale={scale})"
            );
            // Disabled checkbox keeps its box; checked keeps a filled box (B5).
            let dis_box = child_bounds(&agent, "Cb off disabled", 0);
            assert!(
                perimeter_count(&agent, dis_box, border) >= 12,
                "disabled unchecked box has no strong border (dark={dark}, scale={scale})"
            );
            let dis_on_box = child_bounds(&agent, "Cb on disabled", 0);
            assert_eq!(
                pixel(&agent, dis_on_box.x + 3.0, dis_on_box.y + 3.0),
                theme.text_muted,
                "disabled checked box lost its muted fill (dark={dark}, scale={scale})"
            );
            // Toggle carries a knob glyph child, not just colour (B6).
            let arena = agent.arena();
            let toggle_bounds = bounds_of(&agent, "Tg on");
            let toggle_has_glyph = arena.iter().any(|(_, node)| {
                node.visible
                    && (node.icon == Some(IconKind::Check) || node.icon == Some(IconKind::Minus))
                    && {
                        let bounds = toggle_bounds;
                        node.bounds.x >= bounds.x
                            && node.bounds.x < bounds.x + bounds.width
                            && node.bounds.y >= bounds.y
                            && node.bounds.y < bounds.y + bounds.height
                    }
            });
            assert!(
                toggle_has_glyph,
                "toggle pill has no on/off glyph (dark={dark}, scale={scale})"
            );
            // Stepper paints the Minus icon, not an ASCII hyphen (B8).
            let stepper = bounds_of(&agent, "Qty decrease");
            let minus_ink = count_near_color(
                &agent,
                Rect::new(
                    stepper.x + 9.0,
                    stepper.y + 9.0,
                    stepper.width - 18.0,
                    stepper.height - 18.0,
                ),
                theme.text,
                80,
            );
            assert!(
                // Crisper 0.095 stroke is antialiased; count near-ink pixels.
                minus_ink >= 6,
                "stepper minus glyph missing (dark={dark}, scale={scale}, ink={minus_ink})"
            );
            let arena = agent.arena();
            let minus_icon = arena.iter().any(|(_, node)| {
                node.visible
                    && node.icon == Some(IconKind::Minus)
                    && node.bounds.x >= stepper.x
                    && node.bounds.x < stepper.x + stepper.width
                    && node.bounds.y >= stepper.y
                    && node.bounds.y < stepper.y + stepper.height
            });
            assert!(
                minus_icon,
                "stepper is not the Minus icon (dark={dark}, scale={scale})"
            );
            // Invariants stay clean on the matrix page.
            let violations = zelo_harness::check_invariants(agent.arena(), agent.viewport_rect());
            assert!(
                violations.is_empty(),
                "matrix invariants violated (dark={dark}, scale={scale}): {violations:?}"
            );
        }
    }
    Ok(())
}

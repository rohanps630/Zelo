//! Phase 3 interaction states (B1–B8): keyboard focus must paint after
//! **one** frame on every declarative control (B1), hover must not look
//! like focus (B2/B3), and the off/disabled/toggle/stepper affordances
//! must read at 1x (B4–B8). Pixel assertions sample the real presented
//! surface at DPR 1.0 in both themes.
//!
//! Set `ZELO_P3_EVIDENCE=<dir>` to also dump the matrix/interactive PNGs
//! there (used for the phase evidence; assertions run regardless).

#[allow(dead_code)]
#[path = "focus_common/mod.rs"]
mod common;

use common::*;
use zelo::prelude::*;
use zelo_harness::{Agent, HarnessTarget};

// ---------------------------------------------------------------------------
// B1: Tab -> one frame -> full ring, on every declarative control. The view
// reads interaction state for every control (`state_of`), so every focus
// move takes the rebuild path in `after_focus_move` — the path that used
// to skip the PAINT mark and leave the ring unpainted.
// ---------------------------------------------------------------------------

struct FocusPage {
    dark: bool,
    edit: TextEdit,
}

const READ_LABELS: [&str; 12] = [
    "Save primary",
    "Save secondary",
    "Ghost action",
    "Name field",
    "Team plan",
    "Agree terms",
    "Choice A",
    "Wi-Fi",
    "Volume",
    "Alerts",
    "Cut",
    "One",
];

impl App for FocusPage {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = theme(self.dark);
        for label in READ_LABELS {
            let _ = cx.state_of(label);
        }
        let items = [MenuItem::new("Cut"), MenuItem::new("Copy")];
        col()
            .key("root")
            .w(480.0)
            .h(820.0)
            .p(16.0)
            .gap(12.0)
            .bg(theme.bg)
            .children([
                button_auto(&theme, "Save primary", ButtonVariant::Primary, true),
                button_auto(&theme, "Save secondary", ButtonVariant::Secondary, true),
                button_auto(&theme, "Ghost action", ButtonVariant::Ghost, true),
                self.edit.view_auto(&theme, true).w(320.0),
                select_auto(&theme, "Plan", Some("Team plan"), true).w(320.0),
                checkbox_auto(&theme, "Agree terms", false, true),
                radio_auto(&theme, "Choice A", false, true),
                row()
                    .align(AlignItems::Center)
                    .gap(theme.space_sm)
                    .children([
                        switch_auto(&theme, "Wi-Fi", false, 0.0, true),
                        text("Wi-Fi").fg(theme.text_secondary),
                    ]),
                slider_auto(&theme, "Volume", 0.5, 220.0, true),
                toggle_auto(&theme, "Alerts", true, true),
                menu_auto(&theme, &items).w(200.0),
                tabs_auto(&theme, &["One", "Two"], 0, true),
            ])
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

/// Ring-colour pixels for the focused control: outer band for root-ringed
/// controls, part-perimeter band for the checkbox/radio boxes.
fn one_frame_ring_count<A: App>(agent: &Agent<Runtime<A>>, label: &str, theme: &Theme) -> usize {
    let bounds = bounds_of(agent, label);
    match label {
        "Agree terms" | "Choice A" => {
            // The ring rides the box part, outside the box's own bounds.
            band_count(agent, child_bounds(agent, label, 0), theme.focus_ring)
        }
        "Cut" | "One" => {
            // Flush rows keep the inset ring: count its inside perimeter.
            perimeter_count(agent, bounds, theme.focus_ring)
        }
        _ => band_count(agent, bounds, theme.focus_ring),
    }
}

#[test]
fn tab_to_every_control_paints_the_ring_after_one_frame() -> Result<(), Box<dyn std::error::Error>>
{
    for dark in [false, true] {
        for scale in [1.0f32, 2.0] {
            let theme = theme(dark);
            let page = FocusPage {
                dark,
                edit: TextEdit::single_line().with_placeholder("Name field"),
            };
            let mut agent = Agent::new(Runtime::new(page, Size::new(480.0, 820.0)), scale);
            settle(&mut agent);
            assert_eq!(focused_label(&agent), None, "nothing focused at rest");
            for label in READ_LABELS {
                let mut pressed = 0;
                while focused_label(&agent).as_deref() != Some(label) {
                    agent.target_mut().key(Key::Tab, Modifiers::NONE);
                    pressed += 1;
                    assert!(
                        pressed <= 24,
                        "{label}: Tab never reached it (dark={dark}, scale={scale})"
                    );
                }
                let dirty = agent.frame();
                let one_frame = one_frame_ring_count(&agent, label, &theme);
                if !dark && scale == 1.0 && label == "Save primary" {
                    dump(&agent, "focus-primary-one-frame.png");
                }
                assert!(
                    dirty,
                    "{label}: the Tab frame repainted nothing (B1 regression, dark={dark})"
                );
                assert!(
                    one_frame >= 24,
                    "{label}: only {one_frame} ring pixels after one frame (dark={dark}, scale={scale})"
                );
                settle(&mut agent);
                let settled = one_frame_ring_count(&agent, label, &theme);
                assert_eq!(
                    one_frame, settled,
                    "{label}: one-frame ring differs from the settled repaint (dark={dark}, scale={scale})"
                );
            }
            // Focused + hovered: the pointer over the focused field must not
            // wash the ring out to the hover colour (B3).
            let mut pressed = 0;
            while focused_label(&agent).as_deref() != Some("Name field") {
                agent.target_mut().key(Key::Tab, Modifiers::NONE);
                pressed += 1;
                assert!(pressed <= 24, "Tab never wrapped back to the field");
            }
            settle(&mut agent);
            // Phase 5 (A6): the resting field border is `border_strong`
            // now, so B3 is judged as "border unchanged from the idle
            // focused field" rather than "no strong border at all".
            let idle_strong =
                perimeter_count(&agent, bounds_of(&agent, "Name field"), theme.border_strong);
            let centre = agent.label_center("Name field").unwrap_or_default();
            agent.target_mut().pointer_move(centre);
            settle(&mut agent);
            let bounds = bounds_of(&agent, "Name field");
            assert!(
                band_count(&agent, bounds, theme.focus_ring) >= 24,
                "focused+hovered field lost its ring (dark={dark}, scale={scale})"
            );
            assert_eq!(
                perimeter_count(&agent, bounds, theme.border_strong),
                idle_strong,
                "focused+hovered field thickened the border (dark={dark}, scale={scale})"
            );
        }
    }
    Ok(())
}

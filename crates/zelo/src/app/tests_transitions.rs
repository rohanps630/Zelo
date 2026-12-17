//! Interaction-state tracking with paint-only 90ms transitions (pure move
//! from `tests.rs` for the per-file LOC ratchet).

use super::*;
use zelo_kit::{ButtonVariant, Theme, button_auto, col};
use zelo_platform::PointerButton;

struct HoverApp;

impl App for HoverApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        col()
            .p(12.0)
            .child(button_auto(
                &theme,
                "Click me",
                ButtonVariant::Primary,
                true,
            ))
            .key("root")
            .w(320.0)
            .h(200.0)
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn center(runtime: &Runtime<HoverApp>, label: &str) -> Option<Point> {
    let id = runtime
        .arena()
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some(label))?
        .0;
    let node = runtime.arena().get(id)?;
    Some(Point::new(
        node.bounds.x + node.bounds.width * 0.5,
        node.bounds.y + node.bounds.height * 0.5,
    ))
}

fn settle(runtime: &mut Runtime<HoverApp>) {
    runtime.clear_dirty();
    for _ in 0..16 {
        runtime.frame_with_dt(840, 520, 1.0 / 120.0);
    }
}

#[test]
fn hover_press_and_focus_are_tracked_by_the_runtime() -> Result<(), zelo_core::PhaseError> {
    let mut runtime = Runtime::new(HoverApp, Size::new(320.0, 200.0));
    runtime.frame(840, 520);
    settle(&mut runtime);
    let button = center(&runtime, "Click me").ok_or(zelo_core::PhaseError::MutationDuringPaint)?;
    eprintln!("button={button:?}");

    // Hovering the control rebuilds once, and only because the target changed.
    let _ = runtime.send(AppEvent::PointerMoved(button));
    runtime.frame(840, 520);
    assert!(!runtime.last_dirty().is_empty(), "the hover paint lands");
    // Hover colours ease over 90ms; afterwards nothing repaints again.
    settle(&mut runtime);
    assert!(
        runtime.last_dirty().is_empty(),
        "a settled hover repaints nothing"
    );
    assert!(
        runtime
            .arena()
            .iter()
            .all(|(_, node)| node.dirty.is_empty())
    );

    // Moving inside the very same control rebuilds nothing at all.
    let nudged = Point::new(button.x + 1.0, button.y);
    let _ = runtime.send(AppEvent::PointerMoved(nudged));
    runtime.frame(840, 520);
    assert!(
        runtime.last_dirty().is_empty(),
        "the same hovered control repaints nothing"
    );

    // Pressing captures the pressed label; releasing clears it again.
    let _ = runtime.send(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position: button,
    });
    assert_eq!(runtime.pressed_label(), Some("Click me"));
    runtime.frame(840, 520);
    assert!(!runtime.last_dirty().is_empty(), "the pressed fill paints");
    let _ = runtime.send(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position: button,
    });
    assert_eq!(runtime.pressed_label(), None);
    runtime.frame(840, 520);

    // Losing window focus clears both hover and press, and rebuilds once.
    let _ = runtime.send(AppEvent::PointerMoved(Point::new(4.0, 4.0)));
    assert_eq!(runtime.hovered_label(), None);
    let _ = runtime.send(AppEvent::PointerMoved(button));
    let _ = runtime.send(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position: button,
    });
    let _ = runtime.send(AppEvent::FocusChanged(false));
    assert_eq!(runtime.hovered_label(), None);
    assert_eq!(runtime.pressed_label(), None);
    let _ = runtime.send(AppEvent::FocusChanged(false));
    settle(&mut runtime);
    assert!(
        runtime.last_dirty().is_empty(),
        "the frame returns to zero dirty rects at idle"
    );
    Ok(())
}

//! P0-02 pointer-cancel tests: a cancelled gesture releases its press
//! without activating anything, clears press/capture state, and never
//! delivers the control's `on_press` message. A later normal release
//! still activates exactly once.

use zelo::prelude::*;
use zelo_harness::{Agent, HarnessTarget};

#[derive(Clone, Copy)]
struct Pressed;

#[derive(Default)]
struct CancelApp {
    messages: usize,
    pressed_at_cancel: Option<bool>,
    clicks_at_cancel: Option<u32>,
}

impl App for CancelApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = zelo::kit::Theme::dark();
        col().key("root").p(8.0).child(
            button_auto(&theme, "Save", ButtonVariant::Primary, true)
                .key("save")
                .on_press(Pressed),
        )
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Pressed>().is_some() {
            self.messages += 1;
        }
        Update::None
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        if let AppEvent::PointerCancel { .. } = event {
            // The runtime folds the cancellation in before delivery, so
            // the handler already sees no press and no click sequence.
            self.pressed_at_cancel = Some(cx.pressed_key().is_some());
            self.clicks_at_cancel = Some(cx.clicks());
        }
        Update::None
    }
}

fn cancel_agent() -> Agent<Runtime<CancelApp>> {
    let mut agent = Agent::new(
        Runtime::new(CancelApp::default(), Size::new(300.0, 200.0)),
        1.0,
    );
    agent.frame();
    agent
}

#[test]
fn cancel_over_pressed_button_does_not_activate() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = cancel_agent();
    let point = agent.label_center("Save").unwrap_or(Point::ZERO);
    agent.target_mut().pointer_move(point);
    agent.target_mut().pointer_down(point);
    agent.cancel_pointer(point)?;
    assert_eq!(
        agent.target().app().messages,
        0,
        "a cancelled gesture must not deliver the on_press message"
    );
    Ok(())
}

#[test]
fn cancel_clears_pressed_and_capture_state() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = cancel_agent();
    let point = agent.label_center("Save").unwrap_or(Point::ZERO);
    agent.target_mut().pointer_move(point);
    agent.target_mut().pointer_down(point);
    assert_eq!(
        agent.target().pressed_label(),
        Some("Save"),
        "the press is live before the cancel"
    );
    agent.cancel_pointer(point)?;
    assert_eq!(
        agent.target().pressed_label(),
        None,
        "cancel clears the pressed control"
    );
    assert_eq!(
        agent.target().app().pressed_at_cancel,
        Some(false),
        "the handler sees the press already cleared"
    );
    assert_eq!(
        agent.target().app().clicks_at_cancel,
        Some(0),
        "cancel ends the click sequence"
    );
    Ok(())
}

#[test]
fn cancel_does_not_deliver_on_press_message() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = cancel_agent();
    let point = agent.label_center("Save").unwrap_or(Point::ZERO);
    agent.target_mut().pointer_move(point);
    agent.target_mut().pointer_down(point);
    agent.cancel_pointer(point)?;
    // A release after the cancellation must not resurrect the gesture.
    agent.target_mut().pointer_up(point);
    agent.frame();
    assert_eq!(
        agent.target().app().messages,
        0,
        "neither cancel nor a later release delivers the press message"
    );
    Ok(())
}

#[test]
fn cancelled_drag_does_not_commit() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = cancel_agent();
    let point = agent.label_center("Save").unwrap_or(Point::ZERO);
    let away = Point::new(point.x + 200.0, point.y + 120.0);
    agent.target_mut().pointer_move(point);
    agent.target_mut().pointer_down(point);
    agent.target_mut().pointer_move(away);
    agent.cancel_pointer(away)?;
    agent.target_mut().pointer_up(away);
    agent.frame();
    assert_eq!(
        agent.target().app().messages,
        0,
        "a cancelled drag never commits"
    );
    Ok(())
}

#[test]
fn normal_release_after_cancelled_gesture_activates_once() -> Result<(), zelo_harness::HarnessError>
{
    let mut agent = cancel_agent();
    let point = agent.label_center("Save").unwrap_or(Point::ZERO);
    agent.target_mut().pointer_move(point);
    agent.target_mut().pointer_down(point);
    agent.cancel_pointer(point)?;
    assert_eq!(agent.target().app().messages, 0);
    agent.click_at(point)?;
    assert_eq!(
        agent.target().app().messages,
        1,
        "a normal click after a cancelled gesture activates once"
    );
    Ok(())
}

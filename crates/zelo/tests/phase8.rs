//! Phase 8 (web platform) runtime-side regressions: the direct-event
//! path (`handle_app_event`, used by the web frontend) tracks the
//! cursor like the native platform path (G2), so `Runtime::cursor()`
//! reports Pointer over controls and Text over text inputs.

use zelo::catalog::Catalog;
use zelo::prelude::*;
use zelo_core::{Point, SemanticRole, Size};
use zelo_harness::Agent;

fn catalog() -> Agent<Runtime<Catalog>> {
    Agent::new(Runtime::new(Catalog::new(), Size::new(1280.0, 900.0)), 1.0)
}

fn center_of(
    agent: &Agent<Runtime<Catalog>>,
    role: SemanticRole,
) -> Result<Point, Box<dyn std::error::Error>> {
    let arena = agent.target().arena();
    let node = arena
        .iter()
        .find(|(_, node)| node.visible && node.role == role && !node.bounds.is_empty())
        .map(|(_, node)| node.bounds)
        .ok_or("a visible node with the role and laid-out bounds")?;
    Ok(Point::new(
        node.x + node.width * 0.5,
        node.y + node.height * 0.5,
    ))
}

#[test]
fn direct_pointer_events_track_the_runtime_cursor() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = catalog();
    // Settle one frame so the Overview page is laid out.
    agent.frame();

    let button = center_of(&agent, SemanticRole::Button)?;
    agent
        .target_mut()
        .handle_app_event(AppEvent::PointerMoved(button));
    assert_eq!(
        agent.target().cursor(),
        CursorIcon::Pointer,
        "G2: hovering a button reports Pointer through the direct path"
    );

    let field = center_of(&agent, SemanticRole::TextInput)?;
    agent
        .target_mut()
        .handle_app_event(AppEvent::PointerMoved(field));
    assert_eq!(
        agent.target().cursor(),
        CursorIcon::Text,
        "G2: hovering a text input reports Text through the direct path"
    );

    agent.target_mut().handle_app_event(AppEvent::PointerLeft);
    assert_eq!(
        agent.target().cursor(),
        CursorIcon::Default,
        "G2: leaving the surface resets the cursor"
    );
    Ok(())
}

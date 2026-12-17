//! R05 catalog drag-cancellation tests: a cancelled pointer gesture ends
//! application-owned drags exactly like a release — without committing —
//! so later pointer movement no longer changes the control's value.

#[allow(dead_code)]
#[path = "catalog_headless/harness.rs"]
mod harness;

use harness::{VIEWPORT, at_page, label_bounds, missing};
use zelo::catalog::PageId;
use zelo_core::Point;
use zelo_harness::HarnessTarget;

#[test]
fn cancelled_slider_drag_stops_value_changes() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Slider, false, VIEWPORT, 1.0);
    agent.wait_until_quiescent(8)?;
    let bounds = label_bounds(&agent, "Volume").ok_or_else(|| missing("Volume"))?;
    let y = bounds.y + bounds.height * 0.5;
    let start = Point::new(bounds.x + bounds.width * 0.25, y);
    let mid = Point::new(bounds.x + bounds.width * 0.55, y);
    let far = Point::new(bounds.x + bounds.width * 0.9, y);
    // 1. The drag really starts: the value changes before the cancel.
    let before = agent.target().app().slider_value_for_test();
    agent.target_mut().pointer_move(start);
    agent.target_mut().pointer_down(start);
    agent.target_mut().pointer_move(mid);
    agent.wait_until_quiescent(8)?;
    let dragged = agent.target().app().slider_value_for_test();
    assert_ne!(
        dragged, before,
        "the drag must change the slider before it is cancelled"
    );
    // 2. Cancel and keep moving: the value stays frozen.
    agent.cancel_pointer(mid)?;
    let frozen = agent.target().app().slider_value_for_test();
    agent.target_mut().pointer_move(far);
    agent.frame();
    assert_eq!(
        agent.target().app().slider_value_for_test(),
        frozen,
        "a cancelled slider drag must stop changing its value (R05)"
    );
    // 3. A fresh gesture works after the cancel.
    agent.target_mut().pointer_move(start);
    agent.target_mut().pointer_down(start);
    agent.target_mut().pointer_move(far);
    agent.wait_until_quiescent(8)?;
    let fresh = agent.target().app().slider_value_for_test();
    assert!(
        fresh > frozen,
        "a fresh drag after the cancel changes the value again: {fresh} vs {frozen}"
    );
    agent.target_mut().pointer_up(far);
    agent.wait_until_quiescent(8)?;
    Ok(())
}

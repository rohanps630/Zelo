//! Catalog R05 drag cancellation contracts for split, scrollbar, and text selection.
#[allow(dead_code)]
#[path = "catalog_headless/harness.rs"]
mod harness;
use harness::{VIEWPORT, at_page, label_bounds, missing};
use zelo::catalog::PageId;
use zelo_core::{Point, Size};
use zelo_harness::HarnessTarget;

fn drag(
    agent: &mut zelo_harness::Agent<zelo::app::Runtime<zelo::catalog::Catalog>>,
    start: Point,
    end: Point,
) {
    agent.target_mut().pointer_move(start);
    agent.target_mut().pointer_down(start);
    agent.target_mut().pointer_move(end);
}

#[test]
fn cancelled_split_drag_freezes_until_a_new_drag() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::SplitPane, false, VIEWPORT, 1.0);
    agent.wait_until_quiescent(8)?;
    let hb = label_bounds(&agent, "Outer split").ok_or_else(|| missing("Outer split"))?;
    let handle = Point::new(hb.x + hb.width * 0.5, hb.y + hb.height * 0.5);

    let mid = Point::new(handle.x + 70.0, handle.y);
    drag(&mut agent, handle, mid);
    agent.wait_until_quiescent(8)?;
    let moved = label_bounds(&agent, "Outer split").ok_or_else(|| missing("Outer split"))?;
    assert!((moved.x - hb.x).abs() > 20.0, "split drag moved the handle");
    agent.cancel_pointer(mid)?;
    let frozen = label_bounds(&agent, "Outer split").ok_or_else(|| missing("Outer split"))?;
    let far = Point::new(mid.x + 70.0, mid.y);
    agent.target_mut().pointer_move(far);
    agent.frame();
    assert_eq!(
        label_bounds(&agent, "Outer split").ok_or_else(|| missing("Outer split"))?,
        frozen,
        "cancel freezes split ratio"
    );
    let current = label_bounds(&agent, "Outer split").ok_or_else(|| missing("Outer split"))?;
    let fresh_start = Point::new(
        current.x + current.width * 0.5,
        current.y + current.height * 0.5,
    );
    drag(&mut agent, fresh_start, far);
    agent.wait_until_quiescent(8)?;
    assert_ne!(
        label_bounds(&agent, "Outer split").ok_or_else(|| missing("Outer split"))?,
        frozen,
        "new split drag works after cancel"
    );
    Ok(())
}

#[test]
fn cancelled_scrollbar_drag_freezes_scroll_offset() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::ScrollView, false, VIEWPORT, 1.0);
    agent.wait_until_quiescent(8)?;
    let label = "Scroll view scrollbar";
    let bar = label_bounds(&agent, label).ok_or_else(|| missing(label))?;
    let start = Point::new(bar.x + bar.width * 0.5, bar.y + 4.0);
    let end = Point::new(start.x, start.y + 50.0);
    drag(&mut agent, start, end);
    agent.wait_until_quiescent(8)?;
    let content_y = label_bounds(&agent, "Scrolled row 0").map(|b| b.y);
    agent.cancel_pointer(end)?;
    let frozen = label_bounds(&agent, "Scrolled row 0").map(|b| b.y);
    let far = Point::new(end.x, end.y + 60.0);
    agent.target_mut().pointer_move(far);
    agent.frame();
    assert_eq!(
        label_bounds(&agent, "Scrolled row 0").map(|b| b.y),
        frozen,
        "cancelled scrollbar drag leaves the content at its current offset"
    );
    assert!(content_y.is_some(), "scroll content label is mounted");
    let current_bar = label_bounds(&agent, label).ok_or_else(|| missing(label))?;
    let fresh_start = Point::new(
        current_bar.x + current_bar.width * 0.5,
        current_bar.y + current_bar.height * 0.5,
    );
    let fresh_end = Point::new(fresh_start.x, fresh_start.y + 25.0);
    drag(&mut agent, fresh_start, fresh_end);
    agent.wait_until_quiescent(8)?;
    assert_ne!(
        label_bounds(&agent, "Scrolled row 0").map(|b| b.y),
        frozen,
        "fresh scrollbar drag works"
    );
    Ok(())
}

#[test]
fn cancelled_text_selection_stops_extending() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::TextFields, false, Size::new(1280.0, 900.0), 1.0);
    agent.wait_until_quiescent(8)?;
    let label = "Type your name…";
    agent.click_label(label)?;
    agent.type_text("A text selection needs several words")?;
    let bounds = label_bounds(&agent, label).ok_or_else(|| missing(label))?;
    let start = Point::new(bounds.x + 12.0, bounds.y + bounds.height * 0.5);
    let mid = Point::new(bounds.x + bounds.width * 0.65, start.y);
    drag(&mut agent, start, mid);
    agent.wait_until_quiescent(8)?;
    let selected = agent
        .arena()
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some(label))
        .and_then(|(_, n)| n.selection);
    assert!(
        selected.is_some_and(|(a, b)| a != b),
        "drag creates a text selection"
    );
    agent.cancel_pointer(mid)?;
    let frozen = agent
        .arena()
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some(label))
        .and_then(|(_, n)| n.selection);
    assert_eq!(frozen, selected);
    // Move back inside the text. Both the midpoint and far right can
    // resolve to the same end-of-string caret on a wide field.
    let far = Point::new(start.x + 22.0, start.y);
    agent.target_mut().pointer_move(far);
    agent.frame();
    let after = agent
        .arena()
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some(label))
        .and_then(|(_, n)| n.selection);
    assert_eq!(
        after, frozen,
        "cancelled text drag stops extending selection"
    );
    let fresh_start = Point::new(bounds.x + bounds.width - 12.0, start.y);
    let fresh_end = Point::new(bounds.x + 12.0, start.y);
    drag(&mut agent, fresh_start, fresh_end);
    agent.wait_until_quiescent(8)?;
    let fresh = agent
        .arena()
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some(label))
        .and_then(|(_, n)| n.selection);
    assert!(
        fresh.is_some()
            && agent
                .arena()
                .iter()
                .find(|(_, n)| n.label.as_deref() == Some(label))
                .is_some_and(|(_, n)| n.selection_backward),
        "fresh reverse text drag updates selection after cancel: {fresh:?} vs {frozen:?}"
    );
    Ok(())
}

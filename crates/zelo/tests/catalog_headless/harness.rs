//! Shared helpers for the exhaustive headless catalog verification.
//!
//! Every helper drives the real `zelo::Runtime` through `zelo_harness::Agent`, so
//! the tests exercise the shipped runtime — including the sidebar, the split
//! pane, the scrollbars, and the worker thread — instead of a test-only imitation.

use zelo::app::Runtime;
use zelo::catalog::{Catalog, PageId};
use zelo::platform::PlatformApp;
use zelo_core::{Key, Point, Rect, SemanticRole, Size};
use zelo_harness::{Agent, HarnessError, HarnessTarget, InvariantViolation, check_invariants};

/// Default window used by the catalog's own tests.
pub const VIEWPORT: Size = Size::new(1100.0, 760.0);

pub fn catalog(scale_factor: f32) -> Agent<Runtime<Catalog>> {
    Agent::new(Runtime::new(Catalog::new(), VIEWPORT), scale_factor)
}

/// Catalog opened straight onto `page` in `dark` mode at `size` and `scale`.
pub fn at_page(page: PageId, dark: bool, size: Size, scale: f32) -> Agent<Runtime<Catalog>> {
    Agent::new(Runtime::new(Catalog::with_page(page, dark), size), scale)
}

pub fn missing(label: &str) -> HarnessError {
    HarnessError::MissingLabel {
        label: label.to_owned(),
    }
}

/// Asserts the current frame is layout- and contrast-clean.
pub fn assert_clean(agent: &Agent<Runtime<Catalog>>, context: &str) {
    let violations: Vec<InvariantViolation> =
        check_invariants(agent.arena(), agent.viewport_rect());
    assert!(violations.is_empty(), "{context}: {violations:?}");
    assert!(agent.arena().root().is_some(), "{context}: no root node");
}

/// Bounds of the first visible node carrying `label`.
pub fn label_bounds(agent: &Agent<Runtime<Catalog>>, label: &str) -> Option<Rect> {
    agent
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .map(|(_, node)| node.bounds)
}

/// True when a visible control carrying `label` is mounted.
pub fn has_control(agent: &Agent<Runtime<Catalog>>, label: &str) -> bool {
    agent.arena().iter().any(|(_, node)| {
        node.visible && node.role.is_control() && node.label.as_deref() == Some(label)
    })
}

/// Page the catalog currently shows.
pub fn opened_page(agent: &Agent<Runtime<Catalog>>) -> PageId {
    agent.target().app().page()
}

/// Opens a page by clicking its sidebar row, scrolling the list when it is below the fold.
pub fn click_nav(agent: &mut Agent<Runtime<Catalog>>, page: PageId) -> Result<(), HarnessError> {
    let title = page.title();
    let viewport = agent.viewport_rect();
    let sidebar = Point::new(40.0, viewport.y + 140.0);
    for _ in 0..48 {
        // A row whose centre is inside the window but below the sidebar's
        // own clip rect still misses the hit test, so require margin.
        if let Some(point) = agent.label_center(title)
            && viewport.contains(point)
            && point.y < viewport.y + viewport.height - 16.0
        {
            agent.click_label_nth(title, 0)?;
            assert_eq!(opened_page(agent), page, "{title} opens its page");
            return Ok(());
        }
        agent.target_mut().pointer_move(sidebar);
        agent.scroll(0.0, 48.0)?;
    }
    Err(missing(title))
}

/// Clicks the theme toggle, whose label is the mode it switches to.
///
/// The toggle is resolved by role, because a page may also *paint* the current
/// mode as plain text ("Light") in its metadata.
pub fn toggle_theme(agent: &mut Agent<Runtime<Catalog>>) -> Result<(), HarnessError> {
    let point = agent
        .arena()
        .iter()
        .find(|(_, node)| {
            node.visible
                && node.role == SemanticRole::Button
                && matches!(node.label.as_deref(), Some("Light") | Some("Dark"))
        })
        .map(|(_, node)| {
            Point::new(
                node.bounds.x + node.bounds.width * 0.5,
                node.bounds.y + node.bounds.height * 0.5,
            )
        })
        .ok_or_else(|| missing("Light|Dark"))?;
    agent.click_at(point)?;
    Ok(())
}

/// Presses `label`, then runs its spring to rest, proving the frame goes idle.
pub fn click_and_settle(
    agent: &mut Agent<Runtime<Catalog>>,
    label: &str,
) -> Result<u32, HarnessError> {
    let point = agent.label_center(label).ok_or_else(|| missing(label))?;
    agent.target_mut().pointer_move(point);
    agent.target_mut().pointer_down(point);
    agent.target_mut().pointer_up(point);
    let mut frames = 0;
    while agent.frame() {
        frames += 1;
        assert!(frames < 900, "{label} kept animating for {frames} frames");
    }
    Ok(frames)
}

/// (Tab stops, enabled visible controls) mounted on the current page.
/// Scrollbar sliders are deliberately not Tab stops (T28c), so they are
/// excluded from both counts.
pub fn tab_stops(agent: &Agent<Runtime<Catalog>>) -> (usize, usize) {
    agent
        .arena()
        .iter()
        .filter(|(_, node)| node.visible && node.role.is_control() && !node.disabled)
        .filter(|(_, node)| !(node.role == SemanticRole::Slider && !node.focusable))
        .fold((0, 0), |(stops, total), (_, node)| {
            let reachable = node.focusable && !node.bounds.is_empty();
            (stops + usize::from(reachable), total + 1)
        })
}

/// Label of the control holding keyboard focus, if any.
pub fn focused_label(agent: &Agent<Runtime<Catalog>>) -> Option<String> {
    let focused = agent.arena().focused()?;
    agent
        .arena()
        .get(focused)
        .and_then(|node| node.label.clone())
}

/// Tabs forward until the control labelled `label` holds focus.
pub fn tab_to(agent: &mut Agent<Runtime<Catalog>>, label: &str) -> Result<(), HarnessError> {
    // 200: the tab cycle now spans the shell (32 sidebar rows) plus the
    // page's own controls, so a forward walk to an early preview control
    // can legitimately take more than 40 presses.
    for _ in 0..200 {
        agent.press_key(Key::Tab)?;
        if focused_label(agent).as_deref() == Some(label) {
            return Ok(());
        }
    }
    Err(missing(label))
}

/// Checked state announced by the control carrying `label`.
pub fn checked_of(agent: &Agent<Runtime<Catalog>>, label: &str) -> Option<bool> {
    agent
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .and_then(|(_, node)| node.checked)
}

/// Text a text input carries, by the label it paints.
pub fn field_text(agent: &Agent<Runtime<Catalog>>, label: &str) -> Option<String> {
    agent.arena().iter().find_map(|(_, node)| {
        (node.role == SemanticRole::TextInput && node.label.as_deref() == Some(label))
            .then(|| node.text.clone())
            .flatten()
    })
}

/// Numeric value announced by the control carrying `label`.
pub fn numeric_of(agent: &Agent<Runtime<Catalog>>, label: &str) -> Option<f64> {
    agent
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .and_then(|(_, node)| node.numeric.map(|value| value.value))
}

/// What the catalog's accessibility tree announces, as counted by `zelo-paint`.
pub fn access_summary(agent: &Agent<Runtime<Catalog>>) -> zelo::paint::access::AccessSummary {
    agent
        .target()
        .access_tree(2.0)
        .map(|update| zelo::paint::access::summarize(&update))
        .unwrap_or_default()
}

/// Nodes the tree announces as expanded (an open menu, select, or page list).
pub fn expanded_nodes(agent: &Agent<Runtime<Catalog>>) -> usize {
    agent
        .target()
        .access_tree(2.0)
        .map(|update| {
            update
                .nodes
                .iter()
                .filter(|(_, node)| node.is_expanded() == Some(true))
                .count()
        })
        .unwrap_or(0)
}

/// True when the tooltip's hint is mounted.
pub fn has_hint(agent: &Agent<Runtime<Catalog>>) -> bool {
    label_bounds(agent, "Wakes the loop; never polls").is_some()
}

/// Indices of the virtualized rows mounted this frame.
pub fn list_rows(agent: &Agent<Runtime<Catalog>>) -> Vec<String> {
    agent
        .arena()
        .iter()
        .filter_map(|(_, node)| node.label.clone())
        .filter(|label| label.starts_with("List row "))
        .collect()
}

/// Opens Dialog, Menu, and Select in turn to prove a 320px window stays clean.
pub fn assert_narrow_overlays_clean(
    agent: &mut Agent<Runtime<Catalog>>,
) -> Result<(), HarnessError> {
    agent.target_mut().app_mut().open_page(PageId::Dialog);
    agent.target_mut().rebuild();
    agent.wait_until_quiescent(8)?;
    agent.click_label_nth("Open dialog", 0)?;
    assert_clean(agent, "320px dialog open");
    agent.press_key(Key::Escape)?;
    assert_clean(agent, "320px dialog dismissed");

    agent.target_mut().app_mut().open_page(PageId::Menu);
    agent.target_mut().rebuild();
    agent.wait_until_quiescent(8)?;
    agent.click_label_nth("Open menu", 0)?;
    assert_clean(agent, "320px menu open");
    agent.press_key(Key::Escape)?;
    assert_clean(agent, "320px menu dismissed");

    agent.target_mut().app_mut().open_page(PageId::Select);
    agent.target_mut().rebuild();
    agent.wait_until_quiescent(8)?;
    agent.click_label_nth("Choose an option", 0)?;
    assert_clean(agent, "320px select open");
    agent.press_key(Key::Escape)?;
    assert_clean(agent, "320px select dismissed");
    Ok(())
}

//! Shared helpers for the exhaustive headless gallery verification.
//!
//! Every helper drives the real `zelo::Runtime` through `zelo_harness::Agent`,
//! so the tests exercise the shipped runtime instead of a test-only imitation.

use zelo::app::Runtime;
use zelo::gallery::Gallery;
use zelo::platform::PlatformApp;
use zelo_core::{Key, Modifiers, Rect, SemanticRole, Size};
use zelo_harness::{Agent, HarnessError, HarnessTarget, InvariantViolation, check_invariants};

pub const VIEWPORT: Size = Size::new(900.0, 680.0);

pub fn gallery(scale_factor: f32) -> Agent<Runtime<Gallery>> {
    let runtime = Runtime::new(Gallery::new(), VIEWPORT);
    Agent::new(runtime, scale_factor)
}

pub fn missing(label: &str) -> HarnessError {
    HarnessError::MissingLabel {
        label: label.to_owned(),
    }
}

/// Clicks the theme toggle, whose label is the mode it switches to.
pub fn toggle_theme(agent: &mut Agent<Runtime<Gallery>>) -> Result<(), HarnessError> {
    for label in ["Light", "Dark"] {
        if agent.label_center(label).is_some() {
            agent.click_label(label)?;
            return Ok(());
        }
    }
    Err(missing("Light|Dark"))
}

/// Presses `label`, then runs its spring to rest, proving the frame goes idle.
pub fn click_and_settle(
    agent: &mut Agent<Runtime<Gallery>>,
    label: &str,
) -> Result<u32, HarnessError> {
    let point = agent.label_center(label).ok_or_else(|| missing(label))?;
    agent.target_mut().pointer_move(point);
    agent.target_mut().pointer_down(point);
    agent.target_mut().pointer_up(point);
    let mut frames = 0;
    while agent.frame() {
        frames += 1;
        assert!(frames < 600, "{label} kept animating for {frames} frames");
    }
    Ok(frames)
}

/// Number of mounted virtual-list rows.
pub fn mounted_rows(agent: &Agent<Runtime<Gallery>>) -> usize {
    agent
        .arena()
        .iter()
        .filter(|(_, node)| {
            node.role == zelo_core::SemanticRole::Button
                && node
                    .label
                    .as_deref()
                    .is_some_and(|label| label.starts_with("Row "))
        })
        .count()
}

pub fn assert_clean(agent: &Agent<Runtime<Gallery>>, context: &str) {
    let violations: Vec<InvariantViolation> =
        check_invariants(agent.arena(), agent.viewport_rect());
    assert!(violations.is_empty(), "{context}: {violations:?}");
    assert!(agent.arena().root().is_some(), "{context}: no root node");
}

/// Bounds of the first visible node carrying `label`, in logical pixels.
pub fn label_bounds(agent: &Agent<Runtime<Gallery>>, label: &str) -> Option<Rect> {
    agent
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .map(|(_, node)| node.bounds)
}

/// Painted value of the single-line text input.
pub fn input_text(agent: &Agent<Runtime<Gallery>>) -> Option<String> {
    agent.arena().iter().find_map(|(_, node)| {
        (node.role == SemanticRole::TextInput && node.label.as_deref() == Some("Type your name…"))
            .then(|| node.text.clone())
            .flatten()
    })
}

/// Painted value of the multi-line textarea on the Containers tab.
pub fn textarea_text(agent: &Agent<Runtime<Gallery>>) -> Option<String> {
    agent.arena().iter().find_map(|(_, node)| {
        (node.role == SemanticRole::TextInput
            && node.label.as_deref() == Some("Write something longer…"))
        .then(|| node.text.clone())
        .flatten()
    })
}

/// True when a visible control carrying `label` is mounted.
pub fn has_button(agent: &Agent<Runtime<Gallery>>, label: &str) -> bool {
    agent.arena().iter().any(|(_, node)| {
        node.visible && node.role.is_control() && node.label.as_deref() == Some(label)
    })
}

/// (Tab stops, enabled visible controls) mounted on the current page.
pub fn tab_stops(agent: &Agent<Runtime<Gallery>>) -> (usize, usize) {
    agent
        .arena()
        .iter()
        .filter(|(_, node)| node.visible && node.role.is_control() && !node.disabled)
        .fold((0, 0), |(stops, total), (_, node)| {
            let reachable = node.focusable && !node.bounds.is_empty();
            (stops + usize::from(reachable), total + 1)
        })
}

/// Label of the control holding keyboard focus, if any.
pub fn focused_label(agent: &Agent<Runtime<Gallery>>) -> Option<String> {
    let focused = agent.arena().focused()?;
    agent
        .arena()
        .get(focused)
        .and_then(|node| node.label.clone())
}

/// Checked state announced by the control carrying `label`.
pub fn checked_of(agent: &Agent<Runtime<Gallery>>, label: &str) -> Option<bool> {
    agent
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .and_then(|(_, node)| node.checked)
}

/// Presses `key` and runs the resulting spring to rest.
///
/// A spring takes far more than the eight frames a plain key press waits for,
/// so the switch is settled explicitly instead of timing the agent out.
pub fn press_and_settle(
    agent: &mut Agent<Runtime<Gallery>>,
    key: Key,
) -> Result<u32, HarnessError> {
    agent.target_mut().key(key, Modifiers::NONE);
    let mut frames = 0;
    while agent.frame() {
        frames += 1;
        assert!(frames < 600, "{key:?} kept animating for {frames} frames");
    }
    Ok(frames)
}

/// Tabs forward until the control labelled `label` holds focus.
pub fn tab_to(agent: &mut Agent<Runtime<Gallery>>, label: &str) -> Result<(), HarnessError> {
    for _ in 0..24 {
        agent.press_key(Key::Tab)?;
        if focused_label(agent).as_deref() == Some(label) {
            return Ok(());
        }
    }
    Err(missing(label))
}

/// What the gallery's accessibility tree announces, as counted by `zelo-paint`.
pub fn access_summary(agent: &Agent<Runtime<Gallery>>) -> zelo::paint::access::AccessSummary {
    agent
        .target()
        .access_tree(2.0)
        .map(|update| zelo::paint::access::summarize(&update))
        .unwrap_or_default()
}

/// Nodes the tree announces as expanded (open disclosure or menu).
pub fn expanded_nodes(agent: &Agent<Runtime<Gallery>>) -> usize {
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

/// Numeric value announced by the gallery's Slider control.
pub fn slider_value(agent: &Agent<Runtime<Gallery>>) -> Option<f64> {
    agent
        .arena()
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some("Slider"))
        .and_then(|(_, node)| node.numeric.map(|n| n.value))
}

/// Verifies Dialog, Menu, and Select overlays fit inside a 320px viewport.
pub fn assert_narrow_overlays_clean(
    agent: &mut Agent<Runtime<Gallery>>,
) -> Result<(), HarnessError> {
    agent.click_label("Dialog")?;
    assert_clean(agent, "320px dialog open");
    agent.press_key(Key::Escape)?;
    agent.click_label("Containers")?;
    agent.click_label("Menu")?;
    assert_clean(agent, "320px menu open");
    agent.press_key(Key::Escape)?;
    agent.click_label("Select")?;
    assert_clean(agent, "320px select open");
    agent.press_key(Key::Escape)?;
    Ok(())
}

//! Headless verification of the catalog's overlays, keyboard traversal, and the
//! accessibility tree it builds.

use super::harness::*;

use zelo::catalog::PageId;
use zelo_core::{Key, Modifiers, Point, Size};
use zelo_harness::HarnessTarget;
#[test]
fn overlays_open_and_dismiss_on_escape_and_click_outside() -> Result<(), Box<dyn std::error::Error>>
{
    let mut agent = at_page(PageId::Dialog, true, Size::new(900.0, 700.0), 1.0);
    agent.wait_until_quiescent(8)?;
    agent.click_label_nth("Open dialog", 0)?;
    assert_clean(&agent, "dialog open");
    assert!(has_control(&agent, "Confirm"));
    // Tab stays trapped inside the modal.
    agent.press_key(Key::Tab)?;
    let focused = focused_label(&agent);
    assert!(
        matches!(focused.as_deref(), Some("Cancel") | Some("Confirm")),
        "focus stays in the dialog: {focused:?}"
    );
    agent.press_key(Key::Escape)?;
    assert_clean(&agent, "dialog dismissed");
    assert!(!has_control(&agent, "Confirm"));
    assert_eq!(
        focused_label(&agent).as_deref(),
        Some("Open dialog"),
        "escape returns focus to the dialog trigger"
    );

    agent.click_label_nth("Open dialog", 0)?;
    agent.click_at(Point::new(6.0, 6.0))?;
    assert_clean(&agent, "dialog dismissed by the scrim");
    assert!(!has_control(&agent, "Confirm"));
    assert_eq!(
        focused_label(&agent).as_deref(),
        Some("Open dialog"),
        "scrim dismissal returns focus to the dialog trigger"
    );

    agent.target_mut().app_mut().open_page(PageId::Menu);
    agent.target_mut().rebuild();
    agent.wait_until_quiescent(8)?;
    agent.click_label_nth("Open menu", 0)?;
    assert_clean(&agent, "menu open");
    assert!(has_control(&agent, "Duplicate") && has_control(&agent, "Archive"));
    assert!(
        access_summary(&agent).disabled >= 1,
        "Archive announces disabled"
    );
    assert_eq!(expanded_nodes(&agent), 1);
    agent.press_key(Key::Escape)?;
    assert_clean(&agent, "menu dismissed by escape");
    assert!(!has_control(&agent, "Duplicate"), "the menu closed");
    assert_eq!(
        focused_label(&agent).as_deref(),
        Some("Open menu"),
        "menu escape returns focus to its trigger"
    );
    agent.click_label_nth("Open menu", 0)?;
    agent.click_label_nth("Delete", 0)?;
    assert_clean(&agent, "menu command ran");
    assert!(!has_control(&agent, "Duplicate"), "the menu closed");
    assert!(
        has_control(&agent, "Dismiss toast"),
        "the command raised a toast"
    );
    agent.click_label_nth("Dismiss toast", 0)?;
    assert_clean(&agent, "toast dismissed");
    assert!(!has_control(&agent, "Dismiss toast"));
    Ok(())
}

#[test]
fn the_tooltip_follows_the_pointer_and_leaves_with_it() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Tooltip, true, Size::new(900.0, 700.0), 1.0);
    agent.wait_until_quiescent(8)?;
    assert!(!has_hint(&agent));
    let target = label_bounds(&agent, "Tooltip target").ok_or_else(|| missing("Tooltip target"))?;
    agent
        .target_mut()
        .pointer_move(Point::new(target.x + 20.0, target.y + target.height * 0.5));
    agent.wait_until_quiescent(8)?;
    assert_clean(&agent, "tooltip shown");
    assert!(has_hint(&agent), "the hint floats under its target");
    agent.target_mut().pointer_move(Point::new(6.0, 6.0));
    agent.wait_until_quiescent(8)?;
    assert_clean(&agent, "tooltip hidden");
    assert!(!has_hint(&agent), "the hint leaves with the pointer");
    Ok(())
}

#[test]
fn every_enabled_control_is_a_tab_stop_on_every_page() -> Result<(), Box<dyn std::error::Error>> {
    for page in PageId::ALL {
        let mut agent = at_page(page, true, Size::new(1280.0, 800.0), 1.0);
        agent.wait_until_quiescent(8)?;
        let (stops, total) = tab_stops(&agent);
        assert!(total > 0, "{} mounts controls", page.title());
        assert_eq!(
            stops,
            total,
            "{}: only {stops}/{total} controls are Tab stops",
            page.title()
        );
    }
    Ok(())
}

#[test]
fn tab_space_and_shift_tab_operate_controls() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Button, true, Size::new(1280.0, 800.0), 1.0);
    agent.wait_until_quiescent(8)?;
    tab_to(&mut agent, "Primary")?;
    agent.press_key(Key::Space)?;
    assert_clean(&agent, "space activated the button");
    assert_eq!(agent.target().app().clicks(), 1);

    let after = focused_label(&agent);
    agent.press_key_with(Key::Tab, Modifiers::SHIFT)?;
    assert_clean(&agent, "shift tab");
    assert_ne!(focused_label(&agent), after, "Shift+Tab walks back");

    // The disabled variant never becomes a Tab stop.
    let disabled = agent
        .arena()
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some("Disabled"))
        .map(|(_, node)| node);
    assert!(disabled.is_some_and(|node| node.disabled && !node.focusable));
    Ok(())
}

#[test]
fn the_accessibility_tree_carries_the_catalog_state() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Selection, true, Size::new(1100.0, 760.0), 2.0);
    agent.wait_until_quiescent(8)?;
    let selection = access_summary(&agent);
    assert!(selection.nodes > 40, "the tree mirrors the mounted page");
    assert!(
        selection.toggled >= 4,
        "checkbox and radio options announce checked: {selection:?}"
    );
    assert!(selection.disabled >= 1, "the disabled sample announces it");

    agent.target_mut().app_mut().open_page(PageId::Slider);
    agent.target_mut().rebuild();
    agent.wait_until_quiescent(8)?;
    assert!(
        access_summary(&agent).numeric >= 1,
        "the slider announces a numeric value"
    );

    agent.target_mut().app_mut().open_page(PageId::Button);
    agent.target_mut().rebuild();
    agent.wait_until_quiescent(8)?;
    assert_eq!(
        access_summary(&agent).disabled,
        2,
        "the disabled variant and the empty forward history announce disabled"
    );
    Ok(())
}

#[test]
fn the_catalog_survives_resizes_between_dprs() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = catalog(1.0);
    agent.wait_until_quiescent(8)?;
    for (size, scale) in [
        (Size::new(320.0, 640.0), 1.5_f32),
        (Size::new(1100.0, 800.0), 2.0),
        (Size::new(700.0, 500.0), 1.0),
        (VIEWPORT, 1.0),
    ] {
        agent.resize(size, scale)?;
        assert_clean(&agent, "after resize");
        let png = agent.encode_png()?;
        assert!(png.starts_with(&[137, 80, 78, 71]), "PNG signature");
    }
    Ok(())
}

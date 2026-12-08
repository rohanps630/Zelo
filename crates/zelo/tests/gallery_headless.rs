//! Exhaustive headless verification of the full gallery across themes and DPRs.

use zelo::app::Runtime;
use zelo::gallery::Gallery;
use zelo_core::{Key, Modifiers, Point, Size};
use zelo_harness::{Agent, HarnessError, HarnessTarget, InvariantViolation, check_invariants};

const VIEWPORT: Size = Size::new(900.0, 680.0);

fn gallery(scale_factor: f32) -> Agent<Runtime<Gallery>> {
    let runtime = Runtime::new(Gallery::new(), VIEWPORT);
    Agent::new(runtime, scale_factor)
}

fn missing(label: &str) -> HarnessError {
    HarnessError::MissingLabel {
        label: label.to_owned(),
    }
}

/// Clicks the theme toggle, whose label is the mode it switches to.
fn toggle_theme(agent: &mut Agent<Runtime<Gallery>>) -> Result<(), HarnessError> {
    for label in ["Light", "Dark"] {
        if agent.label_center(label).is_some() {
            agent.click_label(label)?;
            return Ok(());
        }
    }
    Err(missing("Light|Dark"))
}

/// Presses `label`, then runs its spring to rest, proving the frame goes idle.
fn click_and_settle(agent: &mut Agent<Runtime<Gallery>>, label: &str) -> Result<u32, HarnessError> {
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
fn mounted_rows(agent: &Agent<Runtime<Gallery>>) -> usize {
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

fn assert_clean(agent: &Agent<Runtime<Gallery>>, context: &str) {
    let violations: Vec<InvariantViolation> =
        check_invariants(agent.arena(), agent.viewport_rect());
    assert!(violations.is_empty(), "{context}: {violations:?}");
    assert!(agent.arena().root().is_some(), "{context}: no root node");
}

#[test]
fn gallery_renders_cleanly_in_every_theme_and_dpr() -> Result<(), Box<dyn std::error::Error>> {
    for scale_factor in [1.0_f32, 1.5, 2.0] {
        for theme in 0..2 {
            let mut agent = gallery(scale_factor);
            agent.wait_until_quiescent(8)?;
            assert_clean(&agent, "first frame");

            if theme == 1 {
                toggle_theme(&mut agent)?;
                assert_clean(&agent, "light theme");
            }

            let png = agent.encode_png()?;
            assert!(png.starts_with(&[137, 80, 78, 71]), "PNG signature");
            assert!(png.len() > 1000, "PNG has content");

            // Every tab keeps the frame legal in both themes.
            for label in ["Containers", "Rows", "Controls"] {
                agent.click_label(label)?;
                assert_clean(&agent, label);
            }

            // Every swap of theme and tab keeps the frame legal.
            toggle_theme(&mut agent)?;
            assert_clean(&agent, "theme toggled back");
            assert!(agent.frames() > 0);
        }
    }
    Ok(())
}

#[test]
fn gallery_tabs_switch_and_the_list_tab_scrolls() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(2.0);
    agent.wait_until_quiescent(8)?;

    agent.click_label("Containers")?;
    assert_clean(&agent, "containers tab");
    assert!(agent.label_center("Textarea").is_some() || agent.label_center("Select").is_some());

    agent.click_label("Rows")?;
    assert_clean(&agent, "list tab");
    let first_row = agent
        .arena()
        .iter()
        .filter_map(|(_, node)| node.text.as_deref())
        .map(str::to_owned)
        .find(|text| text.starts_with("Row "));
    assert!(first_row.is_some(), "virtual list rows are mounted");

    // Wheel scrolling changes the mounted range without exploding the arena.
    let rows_before = mounted_rows(&agent);
    agent.scroll(0.0, 240.0)?;
    assert_clean(&agent, "scrolled list");
    let rows_after = mounted_rows(&agent);
    assert!(
        rows_after <= rows_before + 3 && rows_after <= 20,
        "the mounted rows stay viewport-sized: {rows_before} -> {rows_after}"
    );

    let scrolled_row = agent
        .arena()
        .iter()
        .filter_map(|(_, node)| node.text.as_deref())
        .map(str::to_owned)
        .find(|text| text.starts_with("Row "));
    assert!(scrolled_row.is_some());
    assert_ne!(scrolled_row, first_row, "scrolling moves the mounted rows");
    Ok(())
}

#[test]
fn gallery_widgets_toggle_and_the_dialog_traps_focus() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(1.0);
    agent.wait_until_quiescent(8)?;

    agent.click_label("Toggle")?;
    assert_clean(&agent, "toggle");
    let spring_frames = click_and_settle(&mut agent, "Switch")?;
    assert!(spring_frames > 2, "the switch thumb springs, not jumps");
    assert!(agent.is_quiescent(), "the switch settles back to idle");
    assert_clean(&agent, "switch");
    agent.click_label("Checkbox")?;
    assert_clean(&agent, "checkbox");
    agent.click_label("Radio B")?;
    assert_clean(&agent, "radio");

    agent.click_label("Containers")?;
    agent.click_label("Select")?;
    assert_clean(&agent, "select menu open");
    agent.click_label("Option C")?;
    assert_clean(&agent, "select option chosen");

    agent.click_label("Dialog")?;
    assert_clean(&agent, "dialog open");
    assert!(
        agent.label_center("Confirm").is_some(),
        "dialog is interactive"
    );

    // Tab focus traversal must stay legal inside the modal.
    agent.press_key(Key::Tab)?;
    assert_clean(&agent, "focus inside dialog");

    // Escape dismisses the dialog; the page behind it is usable again.
    agent.press_key(Key::Escape)?;
    assert_clean(&agent, "dialog dismissed");
    assert!(agent.label_center("Confirm").is_none());
    assert!(
        agent.label_center("Light").is_some() || agent.label_center("Dark").is_some(),
        "the theme toggle is usable again"
    );
    Ok(())
}

#[test]
fn typing_into_the_input_updates_the_frame() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(1.5);
    agent.wait_until_quiescent(8)?;

    agent.click_label("Type your name…")?;
    agent.type_text("Zelo")?;
    assert_clean(&agent, "typed input");
    let typed = agent
        .arena()
        .iter()
        .filter_map(|(_, node)| node.text.as_deref())
        .any(|text| text == "Zelo");
    assert!(typed, "typed text is painted");

    agent.press_key_with(Key::Backspace, Modifiers::NONE)?;
    assert_clean(&agent, "backspace");
    let after_backspace = agent
        .arena()
        .iter()
        .filter_map(|(_, node)| node.text.as_deref())
        .any(|text| text == "Zel");
    assert!(after_backspace, "backspace edits the buffer");
    Ok(())
}

#[test]
fn dialog_scrim_dims_the_page_behind_it() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(1.0);
    agent.wait_until_quiescent(8)?;
    let surface = agent.target().surface();
    let corner_before = surface
        .pixel_at(4, surface.height() - 4)
        .unwrap_or(zelo_core::Color::WHITE);

    agent.click_label("Dialog")?;
    assert_clean(&agent, "dialog open");
    let surface = agent.target().surface();
    let corner_after = surface
        .pixel_at(4, surface.height() - 4)
        .unwrap_or(zelo_core::Color::WHITE);
    assert!(
        corner_after.r < corner_before.r && corner_after.g < corner_before.g,
        "the scrim dims the page: {corner_before:?} -> {corner_after:?}"
    );
    Ok(())
}

#[test]
fn hover_and_press_repaint_only_when_the_target_changes() -> Result<(), Box<dyn std::error::Error>>
{
    let mut agent = gallery(2.0);
    agent.wait_until_quiescent(8)?;

    let primary = agent
        .label_center("Primary")
        .ok_or_else(|| missing("Primary"))?;
    agent.target_mut().pointer_move(primary);
    assert!(agent.frame(), "hovering a control repaints it");
    agent.wait_until_quiescent(8)?;
    assert!(agent.is_quiescent());

    // Moving inside the same control must not repaint anything at all.
    let nudged = Point::new(primary.x + 2.0, primary.y + 1.0);
    agent.target_mut().pointer_move(nudged);
    assert!(!agent.frame(), "the same hovered control repaints nothing");

    // Pressing shows the pressed fill, releasing returns to hover.
    agent.target_mut().pointer_down(primary);
    assert!(agent.frame(), "pressing a control repaints it");
    agent.target_mut().pointer_up(primary);
    assert!(agent.frame(), "releasing a control repaints it");
    agent.wait_until_quiescent(8)?;
    assert!(!agent.frame(), "a settled frame repaints nothing");
    Ok(())
}

#[test]
fn idle_gallery_frames_repaint_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(2.0);
    agent.wait_until_quiescent(8)?;
    assert!(!agent.frame(), "a settled frame repaints nothing");
    assert!(agent.is_quiescent());
    Ok(())
}

#[test]
fn gallery_survives_resizing_between_dprs() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(1.0);
    agent.wait_until_quiescent(8)?;

    for (size, scale) in [
        (Size::new(600.0, 480.0), 1.5_f32),
        (Size::new(1200.0, 900.0), 2.0),
        (VIEWPORT, 1.0),
    ] {
        agent.resize(size, scale)?;
        assert_clean(&agent, "after resize");
        let png = agent.encode_png()?;
        assert!(png.starts_with(&[137, 80, 78, 71]));
    }
    Ok(())
}

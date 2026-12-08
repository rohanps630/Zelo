//! Exhaustive headless verification of the full gallery across themes and DPRs.

#[path = "gallery_headless/harness.rs"]
mod harness;

use harness::*;

use zelo::app::Runtime;
use zelo::gallery::Gallery;
use zelo_core::{Key, Modifiers, Point, Size};
use zelo_harness::{Agent, HarnessTarget};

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
fn the_agent_dpr_sizes_the_presented_surface() -> Result<(), Box<dyn std::error::Error>> {
    for scale_factor in [1.0_f32, 1.5, 2.0] {
        let mut agent = gallery(scale_factor);
        agent.wait_until_quiescent(8)?;
        let surface = agent.target().surface();
        let expected_width = (VIEWPORT.width * scale_factor).round() as u32;
        let expected_height = (VIEWPORT.height * scale_factor).round() as u32;
        assert_eq!(agent.scale_factor(), scale_factor);
        assert_eq!(
            surface.width(),
            expected_width,
            "surface width at {scale_factor}x"
        );
        assert_eq!(
            surface.height(),
            expected_height,
            "surface height at {scale_factor}x"
        );
        assert_eq!(agent.target().scale_factor(), scale_factor);
    }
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

#[test]
fn containers_tab_scrolls_and_runs_menu_commands() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(2.0);
    agent.wait_until_quiescent(8)?;
    agent.click_label("Containers")?;
    assert_clean(&agent, "containers tab");

    // Hovering a row and wheeling scrolls the card instead of clipping it away.
    let row = agent
        .label_center("Scrolled row 2")
        .ok_or_else(|| missing("Scrolled row 2"))?;
    let before = label_bounds(&agent, "Scrolled row 0").ok_or_else(|| missing("Scrolled row 0"))?;
    agent.target_mut().pointer_move(row);
    assert_clean(&agent, "hovering a scrolled row");
    agent.scroll(0.0, 72.0)?;
    assert_clean(&agent, "scrolled card");
    let after = label_bounds(&agent, "Scrolled row 0").ok_or_else(|| missing("Scrolled row 0"))?;
    assert!(
        (after.y - (before.y - 72.0)).abs() < 1.0,
        "the rows ride the offset: {} -> {}",
        before.y,
        after.y
    );

    // The scroll offset clamps at the end of the content instead of escaping it.
    agent.scroll(0.0, 10_000.0)?;
    assert_clean(&agent, "clamped scroll");
    let clamped =
        label_bounds(&agent, "Scrolled row 0").ok_or_else(|| missing("Scrolled row 0"))?;
    assert!(clamped.y < after.y, "the last scroll stops at the end");

    // Hovering the CPU badge floats a hint; moving away removes it again.
    let badge = agent.label_center("CPU").ok_or_else(|| missing("CPU"))?;
    agent.target_mut().pointer_move(badge);
    agent.wait_until_quiescent(8)?;
    assert_clean(&agent, "tooltip");
    assert!(
        agent.label_center("CPU-first: one core, 0% idle").is_some(),
        "the hint floats under the badge"
    );
    agent.click_label("Containers")?;
    assert_clean(&agent, "tooltip dismissed");
    assert!(
        agent.label_center("CPU-first: one core, 0% idle").is_none(),
        "the hint leaves with the pointer"
    );

    // The Menu trigger opens a command menu that Escape dismisses.
    agent.click_label("Menu")?;
    assert_clean(&agent, "menu open");
    assert!(has_button(&agent, "Rename") && has_button(&agent, "Duplicate"));
    agent.press_key(Key::Escape)?;
    assert_clean(&agent, "menu dismissed");
    assert!(!has_button(&agent, "Rename"), "Escape closes the menu");

    // Picking a command runs it, closes the menu, and raises a toast.
    agent.click_label("Menu")?;
    assert!(has_button(&agent, "Delete"));
    agent.click_label("Delete")?;
    assert_clean(&agent, "menu command");
    assert!(!has_button(&agent, "Delete"), "the menu closed");
    assert!(
        has_button(&agent, "Dismiss toast"),
        "the destructive command ran"
    );

    // A press on the scrim (here, empty canvas) dismisses the menu as well.
    agent.click_label("Menu")?;
    assert!(has_button(&agent, "Rename"));
    agent.click_at(Point::new(6.0, 6.0))?;
    assert_clean(&agent, "menu dismissed by a press outside");
    assert!(!has_button(&agent, "Rename"));
    Ok(())
}

#[test]
fn clicking_places_the_caret_and_double_click_selects_a_word()
-> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(2.0);
    agent.wait_until_quiescent(8)?;
    agent.click_label("Type your name…")?;
    agent.type_text("alpha beta")?;
    assert_clean(&agent, "typed input");
    assert_eq!(input_text(&agent).as_deref(), Some("alpha beta"));

    let bounds =
        label_bounds(&agent, "Type your name…").ok_or_else(|| missing("Type your name…"))?;
    let middle = bounds.y + bounds.height * 0.5;
    let left = Point::new(bounds.x + 11.0, middle);
    let right = Point::new(bounds.right() - 4.0, middle);

    // A click past the run puts the caret at the very end.
    agent.click_at(right)?;
    agent.type_text("2")?;
    assert_clean(&agent, "click at the end");
    assert_eq!(input_text(&agent).as_deref(), Some("alpha beta2"));

    // A click at the first character puts the caret back at the start.
    agent.click_at(left)?;
    agent.type_text("1")?;
    assert_clean(&agent, "click at the start");
    assert_eq!(input_text(&agent).as_deref(), Some("1alpha beta2"));

    // Select all through the keyboard, then double click to replace one word.
    agent.press_key_with(Key::Character('a'), Modifiers::META)?;
    agent.type_text("Zelo gallery")?;
    assert_eq!(input_text(&agent).as_deref(), Some("Zelo gallery"));
    agent.target_mut().pointer_move(left);
    agent.target_mut().pointer_down(left);
    agent.target_mut().pointer_up(left);
    agent.wait_until_quiescent(8)?;
    agent.target_mut().pointer_down(left);
    agent.target_mut().pointer_up(left);
    agent.wait_until_quiescent(8)?;
    agent.type_text("Q")?;
    assert_clean(&agent, "double click selects the word");
    assert_eq!(
        input_text(&agent).as_deref(),
        Some("Q gallery"),
        "a double click replaces exactly one word"
    );

    // Dragging from the end back to the start selects everything, so typing replaces it all.
    agent.target_mut().pointer_move(right);
    agent.target_mut().pointer_down(right);
    agent.target_mut().pointer_move(left);
    agent.target_mut().pointer_up(left);
    agent.wait_until_quiescent(8)?;
    assert_clean(&agent, "drag selection");
    agent.type_text("Zelo")?;
    assert_clean(&agent, "drag replaced");
    assert_eq!(input_text(&agent).as_deref(), Some("Zelo"));

    // The textarea keeps newlines and walks them with ArrowUp and ArrowDown.
    agent.click_label("Containers")?;
    agent.click_label("Write something longer…")?;
    agent.type_text("one\ntwo")?;
    assert_clean(&agent, "typed textarea");
    assert_eq!(textarea_text(&agent).as_deref(), Some("one\ntwo"));
    agent.press_key(Key::ArrowUp)?;
    agent.type_text("X")?;
    assert_clean(&agent, "textarea line jump");
    assert_eq!(
        textarea_text(&agent).as_deref(),
        Some("oneX\ntwo"),
        "ArrowUp keeps the column across lines"
    );
    agent.press_key_with(Key::Backspace, Modifiers::ALT)?;
    assert_eq!(
        textarea_text(&agent).as_deref(),
        Some("\ntwo"),
        "Option+Backspace deletes the whole word, not one character"
    );
    Ok(())
}

#[test]
fn every_enabled_gallery_control_is_a_tab_stop() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(1.0);
    agent.wait_until_quiescent(8)?;
    for tab in ["Controls", "Containers", "Rows"] {
        agent.click_label(tab)?;
        assert_clean(&agent, tab);
        let (stops, total) = tab_stops(&agent);
        assert!(total > 0, "{tab} mounts controls");
        assert_eq!(
            stops, total,
            "{tab}: only {stops}/{total} controls are Tab stops"
        );
    }

    // The one control that is disabled never becomes a stop.
    agent.click_label("Controls")?;
    let disabled = agent
        .arena()
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some("Disabled"))
        .map(|(_, node)| node);
    assert!(disabled.is_some_and(|node| node.disabled && !node.focusable));
    Ok(())
}

/// Every window width, theme, and DPR the gallery ships in stays layout-clean.
///
/// A 320px window used to clip the theme toggle, the slider, and every
/// scrolled row; the same matrix now reports zero violations.
#[test]
fn every_window_width_theme_and_dpr_stays_layout_clean() -> Result<(), Box<dyn std::error::Error>> {
    for width in [320.0_f32, 800.0, 1280.0] {
        for scale in [1.0_f32, 2.0] {
            for dark in [true, false] {
                let size = Size::new(width, 800.0);
                let mut agent = Agent::new(Runtime::new(Gallery::with_theme(dark), size), scale);
                agent.wait_until_quiescent(8)?;
                for tab in ["Controls", "Containers", "Rows"] {
                    agent.click_label(tab)?;
                    assert_clean(&agent, &format!("{width}px {scale}x {dark:?} {tab}"));
                }
                // Overlays (Dialog, Menu, Select) must also fit cleanly at 320px.
                if width <= 320.0 && dark && (scale - 1.0).abs() < 0.01 {
                    assert_narrow_overlays_clean(&mut agent)?;
                }
            }
        }
    }
    Ok(())
}

#[test]
fn tab_and_space_operate_controls_from_the_keyboard() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(1.0);
    agent.wait_until_quiescent(8)?;

    tab_to(&mut agent, "Checkbox")?;
    let checked = checked_of(&agent, "Checkbox").ok_or_else(|| missing("Checkbox"))?;
    agent.press_key(Key::Space)?;
    assert_clean(&agent, "space toggles the checkbox");
    assert_eq!(
        checked_of(&agent, "Checkbox"),
        Some(!checked),
        "Space toggles the checkbox exactly as a click does"
    );

    tab_to(&mut agent, "Switch")?;
    let on = checked_of(&agent, "Switch").ok_or_else(|| missing("Switch"))?;
    let frames = press_and_settle(&mut agent, Key::Space)?;
    assert!(frames > 2, "the switch thumb springs, not jumps");
    assert_clean(&agent, "space toggles the switch");
    assert_eq!(checked_of(&agent, "Switch"), Some(!on));

    // Arrow keys move the focused Slider from the keyboard.
    tab_to(&mut agent, "Slider")?;
    let slider_before = slider_value(&agent);
    agent.press_key(Key::ArrowRight)?;
    assert!(
        slider_value(&agent) > slider_before,
        "ArrowRight steps the slider"
    );

    // Shift+Tab walks back to the control the forward pass just left.
    let after_slider = focused_label(&agent);
    agent.press_key_with(Key::Tab, Modifiers::SHIFT)?;
    assert_clean(&agent, "shift tab");
    assert_ne!(focused_label(&agent), after_slider, "Shift+Tab walks back");
    Ok(())
}

/// The accessibility tree announces the state the gallery actually paints.
///
/// A screen reader gets the checkbox, switch, slider, and disabled button as
/// real roles with real state, not as generic containers.
#[test]
fn the_accesskit_tree_carries_the_gallery_state() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(2.0);
    agent.wait_until_quiescent(8)?;

    let controls = access_summary(&agent);
    assert!(controls.nodes > 30, "the tree mirrors the mounted page");
    assert!(
        controls.toggled >= 3,
        "checkbox, switch, and toggle announce a checked state: {controls:?}"
    );
    assert_eq!(controls.numeric, 1, "the slider announces its value");
    assert_eq!(controls.disabled, 1, "the disabled button announces it");
    assert_eq!(
        controls.expanded, 0,
        "nothing is expanded on the Controls tab"
    );

    agent.click_label("Containers")?;
    let containers = access_summary(&agent);
    assert_eq!(
        containers.expanded, 2,
        "both closed select and menu announce collapsed"
    );
    assert_eq!(expanded_nodes(&agent), 0);

    agent.click_label("Select")?;
    assert_eq!(expanded_nodes(&agent), 1, "opening Select expands it");
    agent.press_key(Key::Escape)?;
    assert_eq!(expanded_nodes(&agent), 0, "Escape collapses Select");

    agent.click_label("Menu")?;
    assert_eq!(expanded_nodes(&agent), 1, "opening Menu expands it");
    agent.press_key(Key::Escape)?;
    assert_eq!(expanded_nodes(&agent), 0, "Escape collapses Menu");
    Ok(())
}

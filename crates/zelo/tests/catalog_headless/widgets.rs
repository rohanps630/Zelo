//! Headless verification of the catalog's component pages: the textures, the
//! table, the virtual list, the draggable handles, the worker thread, and the
//! fields.

use super::harness::*;

use zelo::catalog::PageId;
use zelo_core::{Key, Modifiers, Point, Size};
use zelo_harness::HarnessTarget;
#[test]
fn the_image_page_paints_the_decoded_png_and_the_raw_texture()
-> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Image, true, Size::new(900.0, 700.0), 1.0);
    agent.wait_until_quiescent(8)?;
    assert_clean(&agent, "image page");

    // The PNG's near-white ring and the raw gradient's warm corner are colours
    // neither texture can produce by accident.
    let surface = agent.target().surface();
    let mut ring = 0usize;
    let mut warm = 0usize;
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            if let Some(pixel) = surface.pixel_at(x, y) {
                if pixel.r > 235 && pixel.g > 235 && pixel.b > 240 {
                    ring += 1;
                }
                if pixel.r > 200 && pixel.g > 200 && pixel.b < 120 {
                    warm += 1;
                }
            }
        }
    }
    assert!(ring > 100, "the decoded PNG painted its ring: {ring}");
    // Phase 5 (E1): previews display at the mark's native 48px (was
    // 120px), so the warm-corner area scales by (48/120)^2 — the
    // threshold follows the display size, the painted-check does not.
    assert!(warm > 10, "the RGBA8 texture painted its gradient: {warm}");

    for fit in ["Contain", "Cover", "Fill"] {
        agent.click_label_nth(fit, 0)?;
        assert_clean(&agent, fit);
    }
    Ok(())
}

#[test]
fn the_table_sorts_and_selects_rows() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Table, true, Size::new(900.0, 760.0), 1.0);
    agent.wait_until_quiescent(8)?;
    agent.click_label_nth("Size", 0)?;
    assert_clean(&agent, "sorted ascending");
    let small_up = label_bounds(&agent, "12 KB").ok_or_else(|| missing("12 KB"))?;
    let large_up = label_bounds(&agent, "96 KB").ok_or_else(|| missing("96 KB"))?;
    assert!(
        small_up.y < large_up.y,
        "ascending puts the small file first"
    );

    agent.click_label_nth("Size", 0)?;
    assert_clean(&agent, "sorted descending");
    let small_down = label_bounds(&agent, "12 KB").ok_or_else(|| missing("12 KB"))?;
    let large_down = label_bounds(&agent, "96 KB").ok_or_else(|| missing("96 KB"))?;
    assert!(
        large_down.y < small_down.y,
        "descending puts the large file first"
    );

    // A row selects itself, and the keyboard walks the selection.
    let row = label_bounds(&agent, "layout.rs").ok_or_else(|| missing("layout.rs"))?;
    agent.click_at(Point::new(row.x + 8.0, row.y + row.height * 0.5))?;
    assert_eq!(checked_of(&agent, "layout.rs"), Some(true));
    assert_clean(&agent, "selected row");
    agent.press_key(Key::ArrowDown)?;
    // Sizes sort lexicographically in the catalog demo: after layout.rs
    // (41 KB) descending comes beta.rs (4 KB).
    assert_eq!(checked_of(&agent, "beta.rs"), Some(true));
    assert_clean(&agent, "arrow walk");
    Ok(())
}

#[test]
fn the_virtual_list_scrolls_a_hundred_thousand_rows_viewport_bounded()
-> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::VirtualList, true, Size::new(900.0, 760.0), 1.0);
    agent.wait_until_quiescent(8)?;
    let before = list_rows(&agent);
    assert!(!before.is_empty(), "the viewport rows are mounted");
    assert!(
        before.len() <= 20,
        "only the viewport mounts: {}",
        before.len()
    );
    let nodes_before = agent.arena().len();

    let list = label_bounds(&agent, "Virtual list").ok_or_else(|| missing("Virtual list"))?;
    agent
        .target_mut()
        .pointer_move(Point::new(list.x + 40.0, list.y + 40.0));
    for _ in 0..40 {
        agent.scroll(0.0, 240.0)?;
    }
    assert_clean(&agent, "scrolled 100k rows");
    let after = list_rows(&agent);
    assert_ne!(before.first(), after.first(), "the mounted range moved");
    assert!(after.len() <= 20, "the arena never grows with the list");
    // The mounted range shifts by a row at most, three nodes per row.
    let grown = agent.arena().len().saturating_sub(nodes_before);
    assert!(grown <= 12, "scrolling mounted {grown} extra nodes");
    Ok(())
}

#[test]
fn dragging_the_split_handle_resizes_the_panes() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::SplitPane, true, Size::new(900.0, 760.0), 1.0);
    agent.wait_until_quiescent(8)?;
    let handle = label_bounds(&agent, "Outer split").ok_or_else(|| missing("Outer split"))?;
    let grab = Point::new(
        handle.x + handle.width * 0.5,
        handle.y + handle.height * 0.5,
    );
    agent.target_mut().pointer_move(grab);
    agent.target_mut().pointer_down(grab);
    agent
        .target_mut()
        .pointer_move(Point::new(grab.x + 120.0, grab.y));
    agent
        .target_mut()
        .pointer_up(Point::new(grab.x + 120.0, grab.y));
    agent.wait_until_quiescent(8)?;
    assert_clean(&agent, "dragged split");
    let moved = label_bounds(&agent, "Outer split").ok_or_else(|| missing("Outer split"))?;
    assert!(
        moved.x > handle.x + 60.0,
        "the handle follows the pointer: {} -> {}",
        handle.x,
        moved.x
    );

    // The keyboard steps the focused handle and Space resets it.
    agent.press_key(Key::ArrowLeft)?;
    assert_clean(&agent, "stepped split");
    let stepped = label_bounds(&agent, "Outer split").ok_or_else(|| missing("Outer split"))?;
    assert!(stepped.x < moved.x, "ArrowLeft narrows the first pane");
    agent.press_key(Key::Space)?;
    assert_clean(&agent, "reset split");
    Ok(())
}

#[test]
fn dragging_the_sidebar_thumb_scrolls_the_page_list() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Overview, true, Size::new(1280.0, 760.0), 1.0);
    agent.wait_until_quiescent(8)?;
    let before = label_bounds(&agent, "Overview").ok_or_else(|| missing("Overview"))?;
    let bar =
        label_bounds(&agent, "Sidebar scrollbar").ok_or_else(|| missing("Sidebar scrollbar"))?;
    let grab = Point::new(bar.x + bar.width * 0.5, bar.y + 30.0);
    agent.target_mut().pointer_move(grab);
    agent.target_mut().pointer_down(grab);
    agent
        .target_mut()
        .pointer_move(Point::new(grab.x, grab.y + 220.0));
    agent
        .target_mut()
        .pointer_up(Point::new(grab.x, grab.y + 220.0));
    agent.wait_until_quiescent(8)?;
    assert_clean(&agent, "dragged sidebar");
    let after = label_bounds(&agent, "Overview").ok_or_else(|| missing("Overview"))?;
    assert!(
        after.y < before.y - 40.0,
        "the list scrolled under the pointer: {} -> {}",
        before.y,
        after.y
    );
    Ok(())
}

#[test]
fn the_worker_thread_reports_through_the_wakeup_channel() -> Result<(), Box<dyn std::error::Error>>
{
    let mut agent = at_page(PageId::Worker, true, Size::new(900.0, 700.0), 1.0);
    agent.wait_until_quiescent(8)?;
    agent.click_label_nth("Start worker", 0)?;
    // Pump frames until the worker (5 steps x 12 ms of real time) finishes.
    // Bound by wall time, not frame count: an idle frame costs microseconds.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !agent.target().app().worker_finished() {
        assert!(
            std::time::Instant::now() < deadline,
            "the worker never finished"
        );
        agent.frame();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    agent.wait_until_quiescent(8)?;
    assert_eq!(agent.target().app().worker_done(), 5);
    assert!(
        label_bounds(&agent, "5 of 5").is_some(),
        "progress is painted"
    );
    assert_clean(&agent, "worker finished");
    // Once the worker is done, the catalog idles again.
    assert!(!agent.frame(), "a finished worker leaves no wakeups behind");
    Ok(())
}

#[test]
fn text_fields_edit_select_and_undo() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::TextFields, true, Size::new(900.0, 760.0), 1.5);
    agent.wait_until_quiescent(8)?;
    agent.click_label_nth("Type your name…", 0)?;
    agent.type_text("Zelo catalog")?;
    assert_eq!(
        field_text(&agent, "Type your name…").as_deref(),
        Some("Zelo catalog")
    );
    assert_clean(&agent, "typed input");

    // Option+Backspace deletes the word before the caret.
    agent.press_key_with(Key::Backspace, Modifiers::ALT)?;
    assert_eq!(
        field_text(&agent, "Type your name…").as_deref(),
        Some("Zelo ")
    );
    assert_clean(&agent, "word delete");

    // Undo restores the deleted word, redo removes it again.
    agent.press_key_with(Key::Character('z'), Modifiers::primary())?;
    assert_eq!(
        field_text(&agent, "Type your name…").as_deref(),
        Some("Zelo catalog")
    );
    agent.press_key_with(Key::Character('z'), Modifiers::primary().with_shift())?;
    assert_eq!(
        field_text(&agent, "Type your name…").as_deref(),
        Some("Zelo ")
    );

    // The textarea keeps newlines.
    agent.click_label_nth("Write something longer…", 0)?;
    agent.type_text("one")?;
    agent.press_key(Key::Enter)?;
    agent.type_text("two")?;
    assert_eq!(
        field_text(&agent, "Write something longer…").as_deref(),
        Some("one\ntwo")
    );
    assert_clean(&agent, "typed textarea");
    Ok(())
}

#[test]
fn the_switch_springs_and_the_slider_steps_from_the_keyboard()
-> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Toggles, true, Size::new(900.0, 760.0), 1.0);
    agent.wait_until_quiescent(8)?;
    let frames = click_and_settle(&mut agent, "Switch")?;
    assert!(frames > 2, "the thumb springs instead of jumping: {frames}");
    assert!(agent.is_quiescent(), "the spring settles back to idle");
    assert_eq!(checked_of(&agent, "Switch"), Some(true));
    assert_clean(&agent, "switch on");

    // Space flips the pill through the shared activation path.
    tab_to(&mut agent, "Toggle")?;
    agent.press_key(Key::Space)?;
    assert_eq!(checked_of(&agent, "Toggle"), Some(true));
    assert_clean(&agent, "toggle on");

    agent.target_mut().app_mut().open_page(PageId::Slider);
    agent.target_mut().rebuild();
    agent.wait_until_quiescent(8)?;
    tab_to(&mut agent, "Volume")?;
    assert!(
        numeric_of(&agent, "Volume").is_some(),
        "the slider is numeric"
    );
    agent.press_key(Key::End)?;
    assert_eq!(numeric_of(&agent, "Volume"), Some(1.0));
    agent.press_key(Key::Home)?;
    assert_eq!(numeric_of(&agent, "Volume"), Some(0.0));
    agent.press_key(Key::ArrowRight)?;
    let stepped = numeric_of(&agent, "Volume").unwrap_or_default();
    assert!(stepped > 0.0 && stepped < 0.2, "one arrow step: {stepped}");
    assert_clean(&agent, "slider stepped");
    Ok(())
}

#[test]
fn the_select_menu_opens_chooses_and_announces_its_state() -> Result<(), Box<dyn std::error::Error>>
{
    let mut agent = at_page(PageId::Select, true, Size::new(900.0, 700.0), 1.0);
    agent.wait_until_quiescent(8)?;
    assert_eq!(expanded_nodes(&agent), 0);
    assert!(
        access_summary(&agent).expanded >= 1,
        "the trigger announces a collapsed state"
    );

    agent.click_label_nth("Choose an option", 0)?;
    assert_clean(&agent, "select open");
    assert_eq!(expanded_nodes(&agent), 1, "the trigger announces expanded");
    assert!(has_control(&agent, "Alpha") && has_control(&agent, "Gamma"));

    agent.click_label_nth("Beta", 0)?;
    assert_clean(&agent, "select chosen");
    assert_eq!(expanded_nodes(&agent), 0, "choosing collapses the panel");
    assert!(
        label_bounds(&agent, "Choose an option").is_none(),
        "the value replaced the placeholder"
    );
    assert!(label_bounds(&agent, "Beta").is_some());

    agent.click_label_nth("Beta", 0)?;
    assert_clean(&agent, "select reopened");
    agent.press_key(Key::Escape)?;
    assert_clean(&agent, "select dismissed");
    assert_eq!(expanded_nodes(&agent), 0);
    Ok(())
}

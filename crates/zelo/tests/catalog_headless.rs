//! Headless verification of the catalog's shell: the layout matrix, the sidebar,
//! filtering, theme switching, and resizing.
//!
//! Every test drives the shipped `zelo::Runtime` through the scripted
//! `zelo_harness::Agent`, so it exercises the same runtime a window runs.

#[path = "catalog_headless/harness.rs"]
mod harness;
#[path = "catalog_headless/journeys.rs"]
mod journeys;
#[path = "catalog_headless/overlays.rs"]
mod overlays;
#[path = "catalog_headless/widgets.rs"]
mod widgets;
#[path = "catalog_headless/worker.rs"]
mod worker;

use harness::*;

use zelo::app::Runtime;
use zelo::catalog::{Category, PageId};
use zelo_core::{Key, Modifiers, Size};
use zelo_harness::{Agent, HarnessTarget};

fn sweep_at_scale(scale: f32) -> Result<(), Box<dyn std::error::Error>> {
    for width in [320.0_f32, 800.0, 1280.0] {
        for dark in [true, false] {
            let size = Size::new(width, 800.0);
            let mut agent = at_page(PageId::Overview, dark, size, scale);
            agent.wait_until_quiescent(8)?;
            assert_clean(&agent, &format!("{width}px {scale}x dark={dark} overview"));
            for page in PageId::ALL {
                agent.target_mut().app_mut().open_page(page);
                agent.target_mut().rebuild();
                agent.wait_until_quiescent(8)?;
                assert_clean(
                    &agent,
                    &format!("{width}px {scale}x dark={dark} {}", page.title()),
                );
            }
            if width <= 320.0 {
                assert_narrow_overlays_clean(&mut agent)?;
            }
        }
    }
    Ok(())
}

#[test]
fn every_page_is_clean_at_1x() -> Result<(), Box<dyn std::error::Error>> {
    sweep_at_scale(1.0)
}

#[test]
fn every_page_is_clean_at_1_5x() -> Result<(), Box<dyn std::error::Error>> {
    sweep_at_scale(1.5)
}

#[test]
fn every_page_is_clean_at_2x() -> Result<(), Box<dyn std::error::Error>> {
    sweep_at_scale(2.0)
}

#[test]
fn resizing_to_compact_rebuilds_the_shell() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = catalog(2.0);
    agent.wait_until_quiescent(8)?;
    agent.resize(Size::new(360.0, 640.0), 2.0)?;
    let widest = agent
        .arena()
        .iter()
        .filter(|(_, node)| node.visible)
        .map(|(_, node)| node.bounds.right())
        .fold(0.0_f32, f32::max);
    assert!(
        widest <= 361.0,
        "no visible node may overflow a 360px window after resize (widest right edge {widest})"
    );
    assert!(
        has_control(&agent, "Components"),
        "compact toggle is mounted"
    );
    assert_clean(&agent, "resized to compact");
    Ok(())
}

#[test]
fn a_settled_catalog_repaints_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent: Agent<Runtime<zelo::catalog::Catalog>> = catalog(2.0);
    agent.wait_until_quiescent(8)?;
    assert!(!agent.frame(), "a settled frame repaints nothing");
    assert!(agent.is_quiescent());
    Ok(())
}

#[test]
fn the_primary_k_shortcut_opens_the_command_palette() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = catalog(1.0);
    agent.wait_until_quiescent(8)?;
    agent.press_key_with(Key::Character('k'), Modifiers::primary())?;
    assert!(
        agent.target().app().palette_is_open(),
        "Primary+K opens the palette"
    );
    assert_eq!(
        focused_label(&agent).as_deref(),
        Some("Search components…"),
        "the shortcut moves focus into the palette field"
    );
    agent.type_text("slid")?;
    assert_eq!(
        agent.target().app().palette_active(),
        Some(PageId::Slider),
        "the fuzzy match becomes the active row"
    );
    assert!(has_control(&agent, "Palette: Slider"), "the row is mounted");
    assert_clean(&agent, "palette filtered");

    // Typing a query that matches nothing shows the empty state, and
    // Escape closes without navigating.
    agent.press_key_with(Key::Character('a'), Modifiers::primary())?;
    agent.type_text("zzzz")?;
    assert_eq!(agent.target().app().palette_active(), None);
    agent.press_key(Key::Escape)?;
    assert!(!agent.target().app().palette_is_open(), "Escape closes");
    assert_eq!(opened_page(&agent), PageId::Overview);

    // Reopen, filter, arrows + Enter navigates.
    agent.press_key_with(Key::Character('k'), Modifiers::primary())?;
    agent.press_key_with(Key::Character('a'), Modifiers::primary())?;
    agent.press_key(Key::Backspace)?;
    agent.type_text("tab")?;
    assert_eq!(agent.target().app().palette_active(), Some(PageId::Table));
    agent.press_key(Key::ArrowDown)?;
    assert_eq!(
        agent.target().app().palette_active(),
        Some(PageId::Cards),
        "ArrowDown moves to the next ranked page"
    );
    agent.press_key(Key::ArrowUp)?;
    agent.press_key(Key::Enter)?;
    assert_eq!(
        opened_page(&agent),
        PageId::Table,
        "Enter opens the active row"
    );
    assert!(
        !agent.target().app().palette_is_open(),
        "palette closes on open"
    );
    assert_clean(&agent, "palette navigation");
    Ok(())
}

#[test]
fn the_code_panel_resizes_by_drag_and_keyboard() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Button, true, Size::new(1280.0, 900.0), 1.0);
    agent.wait_until_quiescent(8)?;
    // The code panel is below the fold; expand it via the keyboard path.
    tab_to(&mut agent, "Code resize handle")?;
    let before = label_bounds(&agent, "Code snippet").ok_or_else(|| missing("Code snippet"))?;
    agent.press_key(Key::ArrowDown)?;
    agent.press_key(Key::ArrowDown)?;
    let after_keys = label_bounds(&agent, "Code snippet").ok_or_else(|| missing("Code snippet"))?;
    assert!(
        after_keys.height > before.height + 20.0,
        "arrow keys grow the code block ({} -> {})",
        before.height,
        after_keys.height
    );
    // Dragging the handle grows it further.
    let handle = agent
        .label_center("Code resize handle")
        .ok_or_else(|| missing("Code resize handle"))?;
    agent.target_mut().pointer_move(handle);
    agent.target_mut().pointer_down(handle);
    agent
        .target_mut()
        .pointer_move(zelo_core::Point::new(handle.x, handle.y + 60.0));
    agent
        .target_mut()
        .pointer_up(zelo_core::Point::new(handle.x, handle.y + 60.0));
    agent.wait_until_quiescent(8)?;
    let after_drag = label_bounds(&agent, "Code snippet").ok_or_else(|| missing("Code snippet"))?;
    assert!(
        after_drag.height > after_keys.height + 40.0,
        "dragging grows the code block ({} -> {})",
        after_keys.height,
        after_drag.height
    );
    assert_clean(&agent, "code panel resized");
    Ok(())
}

#[test]
fn the_web_event_entry_routes_keymap_chords() -> Result<(), Box<dyn std::error::Error>> {
    // Regression: `Runtime::handle_app_event` (the entry non-platform
    // frontends like zelo-web use) dispatched raw KeyDown events to the
    // app, bypassing `handle_key` — so keymap chords (Primary+K), Tab
    // traversal, and range stepping never fired on web. Native
    // frontends call `handle_key` directly and were unaffected.
    use zelo::app::AppEvent;
    use zelo_core::KeyChord;
    let mut runtime = Runtime::new(zelo::catalog::Catalog::new(), Size::new(900.0, 700.0));
    let opened = runtime.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::primary(Key::Character('k')),
    });
    assert!(opened, "the chord schedules a redraw (palette opens)");
    assert!(
        runtime.app().palette_is_open(),
        "Primary+K reaches the keymap through the web entry"
    );
    Ok(())
}

#[test]
fn the_sidebar_filter_still_filters_the_page_list() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = catalog(1.0);
    agent.wait_until_quiescent(8)?;
    agent.click_label_nth("Filter components…", 0)?;
    agent.type_text("slid")?;
    assert_eq!(agent.target().app().filter_query(), "slid");
    assert!(has_control(&agent, "Slider"), "the match stays listed");
    assert_clean(&agent, "filtered sidebar");
    Ok(())
}

#[test]
fn every_category_is_reachable_from_the_sidebar() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Overview, true, Size::new(1280.0, 800.0), 1.0);
    agent.wait_until_quiescent(8)?;
    for category in Category::ALL {
        let Some(page) = PageId::first_in(category) else {
            return Err(missing(category.title()).into());
        };
        click_nav(&mut agent, page)?;
        assert_eq!(opened_page(&agent), page);
        assert_clean(&agent, category.title());
    }
    Ok(())
}

#[test]
fn the_overview_grid_jumps_straight_to_a_page() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Overview, true, Size::new(1100.0, 760.0), 1.0);
    agent.wait_until_quiescent(8)?;
    for (chip, page) in [
        ("Go to Table", PageId::Table),
        ("Go to TextInput & Textarea", PageId::TextFields),
        ("Go to Tree", PageId::Tree),
        ("Go to Progress", PageId::Progress),
    ] {
        // Chips near the bottom of the (now longer) overview may sit
        // below the fold; scroll the stage until the chip is on screen.
        for _ in 0..12 {
            let in_view = label_bounds(&agent, chip).is_some_and(|bounds| {
                agent.viewport_rect().contains(zelo_core::Point::new(
                    bounds.x + bounds.width * 0.5,
                    bounds.y + bounds.height * 0.5,
                ))
            });
            if in_view {
                break;
            }
            let rect = agent.viewport_rect();
            agent.target_mut().pointer_move(zelo_core::Point::new(
                rect.x + rect.width * 0.7,
                rect.y + rect.height * 0.5,
            ));
            agent.scroll(0.0, 320.0)?;
        }
        agent.click_label_nth(chip, 0)?;
        assert_eq!(opened_page(&agent), page, "{chip} opens its page");
        assert_clean(&agent, chip);
        agent.target_mut().app_mut().open_page(PageId::Overview);
        agent.target_mut().rebuild();
        agent.wait_until_quiescent(8)?;
    }
    Ok(())
}

#[test]
fn the_overview_settings_sample_validates_and_focuses_errors()
-> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Overview, true, Size::new(1280.0, 900.0), 1.0);
    agent.wait_until_quiescent(8)?;
    // Empty submit: both fields invalid, focus lands on the first.
    agent.click_label_nth("Save settings", 0)?;
    assert_eq!(focused_label(&agent).as_deref(), Some("Full name"));
    let name_invalid = agent.arena().iter().any(|(_, node)| {
        node.visible && node.label.as_deref() == Some("Full name") && node.invalid
    });
    assert!(name_invalid, "empty name is invalid after submit");
    // Fix the name, leave a bad email: focus moves to Email.
    agent.type_text("Ada Lovelace")?;
    agent.click_label_nth("Email", 0)?;
    agent.type_text("not-an-email")?;
    agent.click_label_nth("Save settings", 0)?;
    assert_eq!(focused_label(&agent).as_deref(), Some("Email"));
    let email_invalid = agent
        .arena()
        .iter()
        .any(|(_, node)| node.visible && node.label.as_deref() == Some("Email") && node.invalid);
    assert!(email_invalid, "bad email is invalid after submit");
    // Fix the email: saved toast.
    agent.press_key_with(Key::Character('a'), Modifiers::primary())?;
    agent.type_text("ada@example.com")?;
    agent.click_label_nth("Save settings", 0)?;
    assert!(
        agent.arena().iter().any(|(_, node)| node.visible
            && node
                .label
                .as_deref()
                .is_some_and(|label| label.contains("Settings saved"))),
        "valid submit confirms"
    );
    assert_clean(&agent, "overview settings journey");
    Ok(())
}

#[test]
fn the_button_playground_drives_preview_code_and_a11y() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Button, true, Size::new(1280.0, 800.0), 1.0);
    agent.wait_until_quiescent(8)?;
    // Variant chip: snippet follows, clicks counted.
    agent.click_label_nth("Secondary", 0)?;
    assert_eq!(agent.target().app().clicks(), 1);
    let snippet_secondary = agent.arena().iter().any(|(_, node)| {
        node.label
            .as_deref()
            .is_some_and(|label| label.contains("ButtonVariant::Secondary"))
    });
    assert!(snippet_secondary, "code panel follows the variant prop");
    // Preview activation counts too.
    agent.click_label_nth("Save changes", 0)?;
    assert_eq!(agent.target().app().clicks(), 2);
    // Disabled prop reaches the preview's semantic state, and the panel
    // reports it.
    agent.click_label_nth("Disabled preview", 0)?;
    let preview_disabled = agent
        .arena()
        .iter()
        .filter(|(_, node)| node.role.is_control() && node.label.as_deref() == Some("Save changes"))
        .all(|(_, node)| node.disabled);
    assert!(preview_disabled, "disabled prop disables the preview");
    // Phase 5 (F2): the Accessibility panel lives inside the collapsed
    // Developer-info disclosure; open it to read the panel words.
    agent.click_label_nth("Section Developer info", 0)?;
    agent.wait_until_quiescent(8)?;
    let a11y_disabled = agent
        .arena()
        .iter()
        .any(|(_, node)| node.label.as_deref() == Some("disabled") && node.visible);
    assert!(a11y_disabled, "a11y panel reports the disabled state");
    agent.click_label_nth("Disabled preview", 0)?;
    // Label prop: typing rewrites the preview label and the snippet.
    agent.click_label_nth("Button text…", 0)?;
    agent.press_key_with(Key::Character('a'), Modifiers::primary())?;
    agent.type_text("Fetch")?;
    assert!(
        agent
            .arena()
            .iter()
            .any(|(_, node)| node.label.as_deref() == Some("Fetch"))
            && agent.arena().iter().any(|(_, node)| node
                .label
                .as_deref()
                .is_some_and(|label| label.contains("\"Fetch\""))),
        "label prop rewrites preview and snippet"
    );
    // Copy: the confirmation toast names the native clipboard — or, on
    // a headless host with no clipboard backend, reports that instead
    // of discarding the error (T37f). Either toast proves reporting.
    agent.click_label_nth("Copy code", 0)?;
    assert!(
        agent.arena().iter().any(|(_, node)| node.visible
            && node
                .label
                .as_deref()
                .is_some_and(|label| label.contains("system clipboard")
                    || label.contains("Clipboard unavailable"))),
        "copy outcome is reported"
    );
    assert_clean(&agent, "button playground journey");
    Ok(())
}

#[test]
fn back_and_forward_walk_page_history() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Button, true, Size::new(1280.0, 800.0), 1.0);
    agent.wait_until_quiescent(8)?;
    click_nav(&mut agent, PageId::Table)?;
    assert_eq!(opened_page(&agent), PageId::Table);
    agent.press_key_with(Key::Character('['), Modifiers::primary())?;
    assert_eq!(opened_page(&agent), PageId::Button, "Primary+[ goes back");
    agent.press_key_with(Key::Character(']'), Modifiers::primary())?;
    assert_eq!(opened_page(&agent), PageId::Table, "Primary+] goes forward");
    agent.click_label_nth("Back", 0)?;
    assert_eq!(opened_page(&agent), PageId::Button, "Back button goes back");
    assert_clean(&agent, "history journey");
    Ok(())
}

#[test]
fn the_theme_toggle_swaps_the_ramp_both_ways() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = catalog(1.0);
    agent.wait_until_quiescent(8)?;
    assert!(agent.target().app().is_dark());
    toggle_theme(&mut agent)?;
    assert!(!agent.target().app().is_dark(), "the light ramp is live");
    assert_clean(&agent, "light theme");
    toggle_theme(&mut agent)?;
    assert!(agent.target().app().is_dark(), "and back to dark");
    assert_clean(&agent, "dark theme");
    Ok(())
}

/// The Toggle & Switch page used to be the catalog's one labelled
/// state-reading demo. With `toggle_auto`/`switch_auto` (and per-control
/// read tracking in the runtime), hovering its controls is paint-only:
/// no view rebuild, exactly like the declarative `perf_budgets` path.
#[test]
fn hovering_the_toggle_demo_is_paint_only() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at_page(PageId::Toggles, true, Size::new(1280.0, 900.0), 1.0);
    agent.wait_until_quiescent(8)?;
    let before = agent.target().app().view_calls();
    let switch = agent
        .label_center("Switch")
        .ok_or_else(|| missing("Switch"))?;
    agent.target_mut().pointer_move(switch);
    let _ = agent.frame();
    assert_eq!(
        agent.target().app().view_calls(),
        before,
        "hovering the declarative switch demo must not rebuild the view"
    );
    Ok(())
}

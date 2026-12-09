//! Per-page journeys: every page loads via palette and sidebar, and
//! every playground control moves its preview's semantic state.

use super::harness::*;

use zelo::app::Runtime;
use zelo::catalog::{Catalog, PageId};
use zelo_core::{Key, Modifiers, Size};
use zelo_harness::{Agent, HarnessTarget};

/// Expanded state announced by the visible node carrying `label`.
fn expanded_of(agent: &Agent<Runtime<Catalog>>, label: &str) -> Option<bool> {
    agent
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .and_then(|(_, node)| node.expanded)
}

#[test]
fn every_page_loads_via_palette_and_sidebar() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = catalog(1.0);
    agent.wait_until_quiescent(8)?;
    for (index, page) in PageId::ALL.iter().enumerate() {
        if index % 2 == 0 {
            // Palette: type the title, Enter opens the top-ranked match.
            agent.press_key_with(Key::Character('k'), Modifiers::primary())?;
            agent.press_key_with(Key::Character('a'), Modifiers::primary())?;
            agent.type_text(page.title())?;
            assert_eq!(
                agent.target().app().palette_active(),
                Some(*page),
                "palette ranks {} first for its own title",
                page.title()
            );
            agent.press_key(Key::Enter)?;
        } else {
            click_nav(&mut agent, *page)?;
        }
        assert_eq!(opened_page(&agent), *page, "{} opens", page.title());
        assert_clean(&agent, page.title());
    }
    Ok(())
}

#[test]
fn every_pages_playground_moves_its_preview() -> Result<(), Box<dyn std::error::Error>> {
    use std::time::{Duration, Instant};

    for page in PageId::ALL {
        if page == PageId::Overview || page == PageId::Button {
            continue; // covered by their dedicated journeys above
        }
        let mut agent = at_page(page, true, Size::new(1280.0, 900.0), 1.0);
        agent.wait_until_quiescent(8)?;
        match page {
            PageId::Text => {
                agent.click_label("Sample text…")?;
                agent.press_key_with(Key::Character('a'), Modifiers::primary())?;
                agent.type_text("Hello staff")?;
                assert!(
                    agent
                        .arena()
                        .iter()
                        .any(|(_, node)| node.visible
                            && node.label.as_deref() == Some("Hello staff")),
                    "Text: sample rewrites"
                );
            }
            PageId::Badge => {
                agent.click_label("Accent badge")?;
                assert_eq!(checked_of(&agent, "Accent badge"), Some(false));
                agent.click_label("Badge label…")?;
                agent.press_key_with(Key::Character('a'), Modifiers::primary())?;
                agent.type_text("shiny")?;
                assert!(
                    agent
                        .arena()
                        .iter()
                        .any(|(_, node)| node.visible && node.label.as_deref() == Some("shiny")),
                    "Badge: label rewrites"
                );
            }
            PageId::Progress => {
                agent.click_label("More")?;
                assert!(
                    agent
                        .arena()
                        .iter()
                        .any(|(_, node)| node.visible && node.label.as_deref() == Some("72%")),
                    "Progress: More steps the bar to 72%"
                );
            }
            PageId::Image => {
                let fit_texts = |agent: &Agent<Runtime<Catalog>>, name: &str| {
                    agent
                        .arena()
                        .iter()
                        .filter(|(_, node)| {
                            node.visible
                                && node.role == zelo_core::SemanticRole::Text
                                && node.label.as_deref() == Some(name)
                        })
                        .count()
                };
                assert_eq!(fit_texts(&agent, "Cover"), 1, "Fit starts at Cover");
                assert_eq!(fit_texts(&agent, "Contain"), 0);
                agent.click_label("Contain")?;
                assert_eq!(
                    fit_texts(&agent, "Contain"),
                    1,
                    "Fit prop switches to Contain"
                );
                assert_eq!(fit_texts(&agent, "Cover"), 0);
            }
            PageId::Divider => {
                agent.click_label("Orientation: Vertical")?;
                let vertical = agent.arena().iter().any(|(_, node)| {
                    node.visible && node.bounds.width <= 2.0 && node.bounds.height >= 40.0
                });
                assert!(vertical, "Divider: vertical orientation is tall");
            }
            PageId::Toggles => {
                // Starts the switch spring; settle past its animation.
                click_and_settle(&mut agent, "Both on")?;
                assert_eq!(checked_of(&agent, "Toggle"), Some(true));
                assert_eq!(checked_of(&agent, "Switch"), Some(true));
            }
            PageId::Selection => {
                agent.click_label("Select Radio C")?;
                assert_eq!(checked_of(&agent, "Radio C"), Some(true));
            }
            PageId::Slider => {
                agent.click_label("Set 100%")?;
                assert_eq!(numeric_of(&agent, "Volume"), Some(1.0));
            }
            PageId::RangeSlider => {
                agent.click_label("Range 100")?;
                assert_eq!(numeric_of(&agent, "Range"), Some(100.0));
            }
            PageId::TextFields => {
                agent.click_label("Fill sample")?;
                assert_eq!(
                    field_text(&agent, "Type your name…").as_deref(),
                    Some("Ada Lovelace")
                );
            }
            PageId::NumberInput => {
                agent.click_label("Set quantity 9")?;
                assert_eq!(field_text(&agent, "Quantity").as_deref(), Some("9"));
            }
            PageId::Select => {
                agent.click_label("Choose an option")?;
                agent.click_label("Beta")?;
                assert!(has_control(&agent, "Beta"), "Select: Beta chosen");
                agent.click_label("Clear selection")?;
                assert!(has_control(&agent, "Choose an option"), "Select: cleared");
            }
            PageId::Combobox => {
                agent.click_label("Choose iced")?;
                assert!(
                    agent.arena().iter().any(|(_, node)| node.visible
                        && node.role == zelo_core::SemanticRole::Text
                        && node.label.as_deref() == Some("iced")),
                    "Combobox: chosen value shows"
                );
            }
            PageId::ColorPicker => {
                agent.click_label("Hue 120")?;
                assert!(
                    agent
                        .arena()
                        .iter()
                        .any(|(_, node)| node.visible && node.label.as_deref() == Some("120°")),
                    "Colour Picker: hue prop shows 120°"
                );
            }
            PageId::Table => {
                agent.click_label("Sort: Size")?;
                assert!(
                    agent.arena().iter().any(|(_, node)| node.visible
                        && node
                            .label
                            .as_deref()
                            .is_some_and(|label| label.contains("Size ascending"))),
                    "Table: playground sort applies"
                );
            }
            PageId::VirtualList => {
                agent.click_label("Scroll end")?;
                assert!(
                    label_bounds(&agent, "List row 99999").is_some(),
                    "VirtualList: end row mounts"
                );
            }
            PageId::Tree => {
                assert!(
                    label_bounds(&agent, "main.rs").is_none(),
                    "Tree starts collapsed"
                );
                agent.click_label("Expand all")?;
                assert!(
                    label_bounds(&agent, "main.rs").is_some(),
                    "Tree: Expand all reveals children"
                );
            }
            PageId::Dialog => {
                agent.click_label("Open dialog")?;
                assert!(has_control(&agent, "Confirm"), "Dialog opens");
                agent.press_key(Key::Escape)?;
                assert!(!has_control(&agent, "Confirm"), "Escape dismisses dialog");
            }
            PageId::Toast => {
                agent.click_label("Toast message…")?;
                agent.type_text("Hello toast")?;
                agent.click_label("Show toast")?;
                assert!(
                    agent.arena().iter().any(|(_, node)| node.visible
                        && node
                            .label
                            .as_deref()
                            .is_some_and(|label| label.contains("Hello toast"))),
                    "Toast: playground message shows"
                );
            }
            PageId::Menu => {
                agent.click_label("Open menu")?;
                assert!(has_control(&agent, "Duplicate"), "Menu opens");
                agent.press_key(Key::Escape)?;
                assert!(!has_control(&agent, "Duplicate"), "Escape closes menu");
            }
            PageId::Tooltip => {
                let target = label_bounds(&agent, "Tooltip target")
                    .ok_or_else(|| missing("Tooltip target"))?;
                agent.target_mut().pointer_move(zelo_core::Point::new(
                    target.x + 16.0,
                    target.y + target.height * 0.5,
                ));
                agent.wait_until_quiescent(8)?;
                assert!(has_hint(&agent), "Tooltip: hint follows hover");
            }
            PageId::Popover => {
                agent.click_label("Open popover")?;
                assert!(has_control(&agent, "Close popover"), "Popover opens");
                agent.press_key(Key::Escape)?;
                assert!(
                    !has_control(&agent, "Close popover"),
                    "Escape closes popover"
                );
            }
            PageId::Drawer => {
                agent.click_label("Open drawer")?;
                assert!(has_control(&agent, "Close drawer"), "Drawer opens");
                agent.press_key(Key::Escape)?;
                assert!(!has_control(&agent, "Close drawer"), "Escape closes drawer");
            }
            PageId::ContextMenu => {
                agent.click_label("Open context menu")?;
                assert!(has_control(&agent, "Duplicate"), "Context menu opens");
                agent.press_key(Key::Escape)?;
                assert!(
                    !has_control(&agent, "Duplicate"),
                    "Escape closes context menu"
                );
            }
            PageId::Cards => {
                agent.click_label("Next tab")?;
                assert_eq!(checked_of(&agent, "Tokens"), Some(true));
            }
            PageId::ScrollView => {
                agent.click_label("Scroll to end")?;
                let row = label_bounds(&agent, "Scrolled row 13")
                    .ok_or_else(|| missing("Scrolled row 13"))?;
                assert!(
                    agent.viewport_rect().contains(zelo_core::Point::new(
                        row.x + row.width * 0.5,
                        row.y + row.height * 0.5,
                    )),
                    "ScrollView: last row scrolled into view"
                );
            }
            PageId::SplitPane => {
                agent.click_label("Split 25%")?;
                assert_eq!(numeric_of(&agent, "Outer split"), Some(0.25_f64));
            }
            PageId::Worker => {
                agent.click_label("Start worker")?;
                let deadline = Instant::now() + Duration::from_secs(10);
                while !agent.target().app().worker_finished() {
                    assert!(Instant::now() < deadline, "worker finished in time");
                    agent.frame();
                    std::thread::sleep(Duration::from_millis(2));
                }
                assert!(agent.target().app().worker_done() >= 5);
            }
            PageId::Collapsible => {
                assert_eq!(expanded_of(&agent, "Section More details"), Some(true));
                agent.click_label("Toggle section")?;
                assert_eq!(expanded_of(&agent, "Section More details"), Some(false));
            }
            PageId::Accordion => {
                agent.click_label("Open Returns")?;
                assert_eq!(expanded_of(&agent, "Section Returns"), Some(true));
                assert_eq!(expanded_of(&agent, "Section Shipping"), Some(false));
            }
            PageId::Overview | PageId::Button => unreachable!(),
        }
        assert_clean(&agent, page.title());
    }
    Ok(())
}

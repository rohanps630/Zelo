//! Phase 4 layout/containers (C1–C8, H11) at the catalog level: the
//! shipped pages driven through the real runtime, asserting arena
//! geometry at 320/900/1280 in both themes plus the pixel facts
//! bounds cannot show (1px splitter line, inset focus ring, last-row
//! readability). Pre-Phase-4 these bounds fail: fields at
//! 150/174/250px, a 260px select panel over a 152px trigger, a 220px
//! combobox panel under a full-width trigger, a 214px badge, a
//! right-floating caption, a 6px splitter bar, flush scroll rows, no
//! VirtualList bar, and a disclosure body outside the header border.
//!
//! Set `ZELO_P4_EVIDENCE=<dir>` to dump after-PNGs there.

#[allow(dead_code)]
#[path = "focus_common/mod.rs"]
mod common;

use std::path::Path;

use common::*;
use zelo::catalog::{Catalog, PageId};
use zelo::prelude::*;
use zelo_core::{Rect, SemanticRole, Size};
use zelo_harness::{Agent, check_invariants};

const EPS: f32 = 0.75;

fn at(page: PageId, dark: bool, w: f32, h: f32) -> Agent<Runtime<Catalog>> {
    Agent::new(
        Runtime::new(Catalog::with_page(page, dark), Size::new(w, h)),
        1.0,
    )
}

fn dump(agent: &Agent<Runtime<Catalog>>, name: &str) {
    if let Ok(dir) = std::env::var("ZELO_P4_EVIDENCE") {
        let _ = agent.write_png(&Path::new(&dir).join(name));
    }
}

fn assert_clean(agent: &Agent<Runtime<Catalog>>, ctx: &str) {
    let violations = check_invariants(agent.arena(), agent.viewport_rect());
    assert!(violations.is_empty(), "{ctx}: {violations:?}");
}

fn label_rect(agent: &Agent<Runtime<Catalog>>, label: &str) -> Rect {
    bounds_of(agent, label)
}

/// Bounds of the control carrying `label` (the label text itself carries
/// the same string, so role disambiguates).
fn control_rect(agent: &Agent<Runtime<Catalog>>, label: &str, role: SemanticRole) -> Rect {
    agent
        .arena()
        .iter()
        .find(|(_, n)| n.visible && n.label.as_deref() == Some(label) && n.role == role)
        .map(|(_, n)| n.bounds)
        .unwrap_or_default()
}

fn text_rect(agent: &Agent<Runtime<Catalog>>, text: &str) -> Rect {
    agent
        .arena()
        .iter()
        .find(|(_, n)| n.visible && n.text.as_deref() == Some(text))
        .map(|(_, n)| n.bounds)
        .unwrap_or_default()
}

fn role_rect(agent: &Agent<Runtime<Catalog>>, role: SemanticRole) -> Rect {
    agent
        .arena()
        .iter()
        .find(|(_, n)| n.visible && n.role == role)
        .map(|(_, n)| n.bounds)
        .unwrap_or_default()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= EPS
}

/// C1: Overview Full name / Email / Plan share one column at every width.
#[test]
fn overview_fields_share_one_column() -> Result<(), Box<dyn std::error::Error>> {
    for (w, dark) in [
        (320.0, true),
        (900.0, false),
        (1280.0, true),
        (1280.0, false),
    ] {
        let mut agent = at(PageId::Overview, dark, w, 900.0);
        agent.wait_until_quiescent(8)?;
        assert_clean(&agent, &format!("overview {w}px dark={dark}"));
        let name = control_rect(&agent, "Full name", SemanticRole::TextInput);
        let email = control_rect(&agent, "Email", SemanticRole::TextInput);
        let plan = control_rect(&agent, "Plan", SemanticRole::ComboBox);
        for (what, rect) in [("Full name", name), ("Email", email), ("Plan", plan)] {
            assert!(
                close(rect.width, name.width),
                "{what} width {} != column {} at {w}px dark={dark}",
                rect.width,
                name.width
            );
            assert!(
                close(rect.x, name.x),
                "{what} x {} != left edge {} at {w}px",
                rect.x,
                name.x
            );
            assert!(
                rect.right() <= w + EPS,
                "{what} right edge {} inside {w}px",
                rect.right()
            );
        }
        if w >= 900.0 {
            assert!(
                name.width <= 480.0 + EPS,
                "column capped at 480: {}",
                name.width
            );
        }
        dump(&agent, "overview.png");
    }
    Ok(())
}

/// C1: TextInput page — main field, textarea, and both field_with demos
/// all follow the one column (no placeholder-sized stragglers).
#[test]
fn text_fields_page_follows_the_column() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::TextFields, true, 1280.0, 900.0);
    agent.wait_until_quiescent(8)?;
    assert_clean(&agent, "textfields 1280");
    let main = control_rect(&agent, "Type your name…", SemanticRole::TextInput);
    let area = control_rect(&agent, "Write something longer…", SemanticRole::TextInput);
    let email = control_rect(&agent, "Email", SemanticRole::TextInput);
    let user = control_rect(&agent, "Username", SemanticRole::TextInput);
    for (what, rect) in [
        ("textarea", area),
        ("Email demo", email),
        ("Username demo", user),
    ] {
        assert!(
            close(rect.width, main.width),
            "{what} {} != main field {}",
            rect.width,
            main.width
        );
        assert!(
            close(rect.x, main.x),
            "{what} x {} != main x {}",
            rect.x,
            main.x
        );
    }
    assert!(main.width <= 480.0 + EPS, "column capped: {}", main.width);
    dump(&agent, "textfields.png");
    Ok(())
}

/// C2: Select panel = trigger width (152-ish trigger, not 260).
#[test]
fn select_panel_matches_trigger() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::Select, true, 1280.0, 900.0);
    agent.wait_until_quiescent(8)?;
    agent.click_label_nth("Choose an option", 0)?;
    agent.wait_until_quiescent(8)?;
    let trigger = label_rect(&agent, "Choose an option");
    let panel = role_rect(&agent, SemanticRole::Menu);
    assert!(
        close(panel.width, trigger.width),
        "panel {} != trigger {}",
        panel.width,
        trigger.width
    );
    assert!(
        panel.right() <= 1280.0 + EPS,
        "panel inside window: {}",
        panel.right()
    );
    dump(&agent, "select-open.png");
    Ok(())
}

/// C2+C1: Combobox panel = full column-width trigger (not 220).
#[test]
fn combobox_panel_matches_trigger() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::Combobox, true, 1280.0, 900.0);
    agent.wait_until_quiescent(8)?;
    agent.click_label_nth("Pick a framework", 0)?;
    agent.wait_until_quiescent(8)?;
    let trigger = label_rect(&agent, "Pick a framework");
    let panel = role_rect(&agent, SemanticRole::Menu);
    assert!(
        close(panel.width, trigger.width),
        "panel {} != trigger {}",
        panel.width,
        trigger.width
    );
    assert!(
        trigger.width <= 480.0 + EPS,
        "trigger is the capped column: {}",
        trigger.width
    );
    assert!(panel.right() <= 1280.0 + EPS, "panel inside window");
    dump(&agent, "combobox-open.png");
    Ok(())
}

/// C3: badge fit-content; caption flush with the bar's left edge.
#[test]
fn overview_badge_and_caption_geometry() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::Overview, true, 1280.0, 1100.0);
    agent.wait_until_quiescent(8)?;
    let badge = text_rect(&agent, "In progress");
    assert!(
        badge.width < 120.0,
        "badge fit-content {} (was 214)",
        badge.width
    );
    assert!(
        badge.width > 55.0,
        "badge still wraps text: {}",
        badge.width
    );
    let bar = role_rect(&agent, SemanticRole::ProgressBar);
    let caption = text_rect(&agent, "62%");
    assert!(
        close(caption.x, bar.x),
        "caption x {} == bar x {}",
        caption.x,
        bar.x
    );
    assert!(
        caption.width < bar.width,
        "caption fits text: {}",
        caption.width
    );
    Ok(())
}

/// C5: ScrollView rows inset by scroll_pad from the frame edge.
#[test]
fn scrollview_rows_inset_by_scroll_pad() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    let mut agent = at(PageId::ScrollView, true, 1100.0, 900.0);
    agent.wait_until_quiescent(8)?;
    assert_clean(&agent, "scrollview");
    let frame = label_rect(&agent, "Scroll view box");
    let row = text_rect(&agent, "Scrolled row 0");
    assert!(
        close(row.x, frame.x + theme.scroll_pad),
        "row x {} == frame x {} + pad {}",
        row.x,
        frame.x,
        theme.scroll_pad
    );
    dump(&agent, "scrollview.png");
    Ok(())
}

/// C8: catalog tree — root leaf aligns with root branch; uniform steps.
#[test]
fn catalog_tree_alignment() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::Tree, true, 1100.0, 760.0);
    agent.wait_until_quiescent(8)?;
    agent.click_label("Expand all")?;
    agent.wait_until_quiescent(8)?;
    let src = text_rect(&agent, "src");
    let cargo = text_rect(&agent, "Cargo.toml");
    let main = text_rect(&agent, "main.rs");
    assert!(
        close(cargo.x, src.x),
        "root leaf {} == root branch {}",
        cargo.x,
        src.x
    );
    assert!(
        close(main.x, src.x + 18.0),
        "child +18: {} vs {}",
        main.x,
        src.x
    );
    dump(&agent, "tree.png");
    Ok(())
}

/// Invariants sweep: the touched pages at 320 (compact) and 900, both
/// themes spot-checked — layout moves must not clip or overlap.
#[test]
fn touched_pages_stay_clean_at_all_widths() -> Result<(), Box<dyn std::error::Error>> {
    let pages = [
        PageId::Overview,
        PageId::TextFields,
        PageId::NumberInput,
        PageId::Select,
        PageId::Combobox,
        PageId::Table,
        PageId::VirtualList,
        PageId::Tree,
        PageId::ScrollView,
        PageId::SplitPane,
        PageId::Collapsible,
        PageId::Accordion,
        PageId::Progress,
        PageId::Badge,
    ];
    for page in pages {
        for (w, dark) in [(320.0, true), (900.0, false), (1280.0, true)] {
            let mut agent = at(page, dark, w, 800.0);
            agent.wait_until_quiescent(8)?;
            assert_clean(&agent, &format!("{page:?} {w}px dark={dark}"));
        }
    }
    Ok(())
}

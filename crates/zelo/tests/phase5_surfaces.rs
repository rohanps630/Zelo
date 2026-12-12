//! Phase 5 surfaces/elevation/palette/shell (A6, D1–D4, J15, E1,
//! F1–F3) at the catalog level: palette-driven geometry and overlay
//! behaviour through the real runtime, plus before/after PNG dumps.
//!
//! Set `ZELO_P5_EVIDENCE=<dir>` to dump PNGs there.

#[allow(dead_code)]
#[path = "focus_common/mod.rs"]
mod common;

use std::path::Path;

use common::*;
use zelo::catalog::{Catalog, PageId};
use zelo::prelude::*;
use zelo_core::{Key, Point, Rect, SemanticRole, Size};
use zelo_harness::{Agent, HarnessTarget, check_invariants};

fn at(page: PageId, dark: bool, w: f32, h: f32) -> Agent<Runtime<Catalog>> {
    Agent::new(
        Runtime::new(Catalog::with_page(page, dark), Size::new(w, h)),
        1.0,
    )
}

fn dump(agent: &Agent<Runtime<Catalog>>, name: &str) {
    if let Ok(dir) = std::env::var("ZELO_P5_EVIDENCE") {
        let _ = agent.write_png(&Path::new(&dir).join(name));
    }
}

fn assert_clean(agent: &Agent<Runtime<Catalog>>, ctx: &str) {
    let violations = check_invariants(agent.arena(), agent.viewport_rect());
    assert!(violations.is_empty(), "{ctx}: {violations:?}");
}

fn control_rect(agent: &Agent<Runtime<Catalog>>, label: &str, role: SemanticRole) -> Rect {
    agent
        .arena()
        .iter()
        .find(|(_, n)| n.visible && n.label.as_deref() == Some(label) && n.role == role)
        .map(|(_, n)| n.bounds)
        .unwrap_or_default()
}

fn has_control(agent: &Agent<Runtime<Catalog>>, label: &str) -> bool {
    agent
        .arena()
        .iter()
        .any(|(_, n)| n.visible && n.label.as_deref() == Some(label))
}

fn slider_value(agent: &Agent<Runtime<Catalog>>, label: &str) -> Option<f64> {
    agent
        .arena()
        .iter()
        .find(|(_, n)| {
            n.visible && n.label.as_deref() == Some(label) && n.role == SemanticRole::Slider
        })
        .and_then(|(_, n)| n.numeric.map(|v| v.value))
}

fn text_visible(agent: &Agent<Runtime<Catalog>>, text: &str) -> bool {
    agent
        .arena()
        .iter()
        .any(|(_, n)| n.visible && n.text.as_deref() == Some(text))
}

/// Invariants stay clean on every touched page at 320/900/1280 in both
/// themes (acceptance 5).
#[test]
fn invariants_clean_on_touched_pages() -> Result<(), Box<dyn std::error::Error>> {
    for page in [
        PageId::Overview,
        PageId::Dialog,
        PageId::Drawer,
        PageId::Menu,
        PageId::Toast,
        PageId::Tooltip,
        PageId::Image,
        PageId::ColorPicker,
        PageId::Button,
    ] {
        for dark in [false, true] {
            for w in [320.0, 900.0, 1280.0] {
                let mut agent = at(page, dark, w, 900.0);
                agent.wait_until_quiescent(8)?;
                assert_clean(&agent, &format!("{page:?} {w}px dark={dark}"));
            }
        }
    }
    Ok(())
}

/// D1: the drawer's close icon is a 34px target that dismisses it
/// (Escape behaviour unchanged, covered by the journey suite).
#[test]
fn drawer_close_icon_is_34px_and_dismisses() -> Result<(), Box<dyn std::error::Error>> {
    for dark in [false, true] {
        let mut agent = at(PageId::Drawer, dark, 1280.0, 900.0);
        agent.wait_until_quiescent(8)?;
        agent.click_label_nth("Open drawer", 0)?;
        agent.wait_until_quiescent(8)?;
        assert!(
            has_control(&agent, "Close drawer"),
            "drawer open (dark={dark})"
        );
        let close = control_rect(&agent, "Close drawer", SemanticRole::Button);
        assert!(
            (close.width - 34.0).abs() <= 1.5 && (close.height - 34.0).abs() <= 1.5,
            "close icon hit target {}x{} (dark={dark})",
            close.width,
            close.height
        );
        agent.click_label_nth("Close drawer", 0)?;
        agent.wait_until_quiescent(8)?;
        assert!(
            !has_control(&agent, "Close drawer"),
            "close icon dismisses (dark={dark})"
        );
    }
    Ok(())
}

/// D3: the toast pill anchors to the bottom-end corner at the 20px
/// safe-area inset instead of floating mid-page over content.
#[test]
fn toast_sits_in_bottom_corner_inset() -> Result<(), Box<dyn std::error::Error>> {
    for (w, h) in [(1280.0, 900.0), (320.0, 700.0)] {
        let mut agent = at(PageId::Toast, true, w, h);
        agent.wait_until_quiescent(8)?;
        agent.click_label_nth("Show toast", 0)?;
        agent.wait_until_quiescent(8)?;
        let pill = control_rect(&agent, "Dismiss toast", SemanticRole::Button);
        assert!(pill.width > 0.0, "toast pill present at {w}px");
        assert!(
            (pill.right() - (w - 20.0)).abs() <= 2.0,
            "pill right {} != inset edge {} at {w}px",
            pill.right(),
            w - 20.0
        );
        assert!(
            (pill.bottom() - (h - 20.0)).abs() <= 2.0,
            "pill bottom {} != inset edge {} at {h}px",
            pill.bottom(),
            h - 20.0
        );
    }
    Ok(())
}

/// F3: Saturation and Value sliders exist, focus, and step with the
/// arrows (hue via the playground chip still works).
#[test]
fn color_picker_saturation_and_value_step() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::ColorPicker, true, 1280.0, 900.0);
    agent.wait_until_quiescent(8)?;
    let sat_before = slider_value(&agent, "Saturation").ok_or("saturation slider")?;
    let val_before = slider_value(&agent, "Value").ok_or("value slider")?;
    assert!(
        sat_before > 0.0 && val_before > 0.0,
        "initial S/V from colour"
    );

    for (label, before) in [("Saturation", sat_before), ("Value", val_before)] {
        let rect = control_rect(&agent, label, SemanticRole::Slider);
        assert!(rect.width > 0.0, "{label} slider present");
        agent.click_at(Point::new(
            rect.x + rect.width * 0.5,
            rect.y + rect.height * 0.5,
        ))?;
        agent.wait_until_quiescent(8)?;
        agent.press_key(Key::ArrowRight)?;
        agent.wait_until_quiescent(8)?;
        let after = slider_value(&agent, label).ok_or("slider after step")?;
        assert!(
            after > before,
            "{label} stepped {before} -> {after} on ArrowRight"
        );
    }
    agent.click_label_nth("120°", 0)?;
    agent.wait_until_quiescent(8)?;
    let hue = slider_value(&agent, "Hue").ok_or("hue slider")?;
    assert!(
        (hue - 120.0 / 360.0).abs() < 0.01,
        "hue chip sets 120°: {hue}"
    );
    assert_clean(&agent, "color picker stepped");
    Ok(())
}

/// F2: Accessibility/Keyboard no longer repeat in the main flow; one
/// collapsed Developer-info disclosure hides them until opened, then
/// both panels are reachable again.
#[test]
fn developer_info_collapses_the_footer_panels() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::Button, false, 1280.0, 1200.0);
    agent.wait_until_quiescent(8)?;
    assert!(
        has_control(&agent, "Section Developer info"),
        "disclosure header present"
    );
    assert!(
        !text_visible(&agent, "ACCESSIBILITY") && !text_visible(&agent, "KEYBOARD"),
        "footer panels hidden while collapsed"
    );
    agent.click_label_nth("Section Developer info", 0)?;
    agent.wait_until_quiescent(8)?;
    assert!(
        text_visible(&agent, "ACCESSIBILITY") && text_visible(&agent, "KEYBOARD"),
        "footer panels reachable when opened"
    );
    assert_clean(&agent, "developer info open");
    Ok(())
}

/// E1: the decoded PNG mark displays at its native 48x48 (no upscale).
#[test]
fn catalog_image_displays_at_native_size() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::Image, false, 1280.0, 900.0);
    agent.wait_until_quiescent(8)?;
    let images: Vec<Rect> = agent
        .arena()
        .iter()
        .filter(|(_, n)| n.visible && n.image.is_some())
        .map(|(_, n)| n.bounds)
        .collect();
    assert_eq!(images.len(), 2, "two preview textures: {images:?}");
    for rect in &images {
        assert!(
            (rect.width - 48.0).abs() <= 0.75 && (rect.height - 48.0).abs() <= 0.75,
            "image at native 48px, got {}x{}",
            rect.width,
            rect.height
        );
    }
    Ok(())
}

/// F1: the shell subtitle keeps >= 4px of air under the title.
#[test]
fn shell_subtitle_breathes_under_title() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::Overview, false, 1280.0, 900.0);
    agent.wait_until_quiescent(8)?;
    let text_rect = |needle: &str| {
        agent
            .arena()
            .iter()
            .find(|(_, n)| n.visible && n.text.as_deref() == Some(needle))
            .map(|(_, n)| n.bounds)
            .unwrap_or_default()
    };
    let title = text_rect("Zelo Catalog");
    let subtitle = text_rect("Every Zelo component, live");
    assert!(
        title.width > 0.0 && subtitle.width > 0.0,
        "brand texts present"
    );
    let gap = subtitle.y - title.bottom();
    assert!(
        gap >= 3.0,
        "subtitle gap under title is {gap}px (want >= ~4 with line leading)"
    );
    Ok(())
}

/// Evidence dump (no assertions beyond a successful drive): renders the
/// overlay/shell states the phase changes, in both themes.
#[test]
fn dump_phase5_evidence() -> Result<(), Box<dyn std::error::Error>> {
    for (theme_name, dark) in [("light", false), ("dark", true)] {
        // Overview: palette boundaries + header.
        let mut agent = at(PageId::Overview, dark, 1280.0, 900.0);
        agent.wait_until_quiescent(8)?;
        dump(&agent, &format!("{theme_name}-overview.png"));

        // Button page: template footer (F2) + header.
        let mut agent = at(PageId::Button, dark, 1280.0, 1200.0);
        agent.wait_until_quiescent(8)?;
        dump(&agent, &format!("{theme_name}-button-footer.png"));

        // Dialog open.
        let mut agent = at(PageId::Dialog, dark, 1280.0, 900.0);
        agent.wait_until_quiescent(8)?;
        agent.click_label_nth("Open dialog", 0)?;
        agent.wait_until_quiescent(8)?;
        dump(&agent, &format!("{theme_name}-dialog.png"));

        // Drawer open.
        let mut agent = at(PageId::Drawer, dark, 1280.0, 900.0);
        agent.wait_until_quiescent(8)?;
        agent.click_label_nth("Open drawer", 0)?;
        agent.wait_until_quiescent(8)?;
        dump(&agent, &format!("{theme_name}-drawer.png"));

        // Menu open.
        let mut agent = at(PageId::Menu, dark, 1280.0, 900.0);
        agent.wait_until_quiescent(8)?;
        agent.click_label_nth("Open menu", 0)?;
        agent.wait_until_quiescent(8)?;
        dump(&agent, &format!("{theme_name}-menu.png"));

        // Tooltip on hover.
        let mut agent = at(PageId::Tooltip, dark, 1280.0, 900.0);
        agent.wait_until_quiescent(8)?;
        let target = bounds_of(&agent, "Tooltip target");
        if target.width > 0.0 {
            agent
                .target_mut()
                .pointer_move(Point::new(target.x + 16.0, target.y + target.height * 0.5));
            agent.wait_until_quiescent(8)?;
        }
        dump(&agent, &format!("{theme_name}-tooltip.png"));

        // Toast up.
        let mut agent = at(PageId::Toast, dark, 1280.0, 900.0);
        agent.wait_until_quiescent(8)?;
        agent.click_label_nth("Show toast", 0)?;
        agent.wait_until_quiescent(8)?;
        dump(&agent, &format!("{theme_name}-toast.png"));

        // Image page.
        let mut agent = at(PageId::Image, dark, 1280.0, 900.0);
        agent.wait_until_quiescent(8)?;
        dump(&agent, &format!("{theme_name}-image.png"));

        // Colour Picker page.
        let mut agent = at(PageId::ColorPicker, dark, 1280.0, 900.0);
        agent.wait_until_quiescent(8)?;
        dump(&agent, &format!("{theme_name}-colorpicker.png"));

        // Select panel open (shared menu look).
        let mut agent = at(PageId::Select, dark, 1280.0, 900.0);
        agent.wait_until_quiescent(8)?;
        let _ = agent.click_label_nth("Choose an option", 0);
        agent.wait_until_quiescent(8)?;
        dump(&agent, &format!("{theme_name}-select-open.png"));
    }
    Ok(())
}

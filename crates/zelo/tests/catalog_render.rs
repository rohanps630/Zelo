//! Manual render sweep: every catalog page via the sidebar, both themes.
//! Ignored by default; run with `--ignored ZELO_REVIEW_DIR=...` env override
//! or default `target/zelo-review/catalog-before` (before) / `catalog-after`.
//! Set `ZELO_RENDER_AFTER=1` to target the after directory and open Button
//! only when `ZELO_RENDER_BUTTON_ONLY=1`.

use std::path::{Path, PathBuf};

use zelo::app::Runtime;
use zelo::catalog::{Catalog, PageId};
use zelo_core::{Key, Modifiers, Point, Size};
use zelo_harness::{Agent, HarnessError, HarnessTarget, ViewportSpec};

/// Desktop sweep window and the compact sweep requested for the visual pass.
const SWEEP_DESKTOP: Size = Size::new(1100.0, 740.0);
const SWEEP_COMPACT: Size = Size::new(360.0, 740.0);

fn slug(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

fn click_nav(agent: &mut Agent<Runtime<Catalog>>, page: PageId) -> Result<(), HarnessError> {
    let title = page.title();
    let viewport = agent.viewport_rect();
    let sidebar = Point::new(40.0, viewport.y + 140.0);
    for _ in 0..48 {
        if let Some(point) = agent.label_center(title)
            && viewport.contains(point)
            && point.y < viewport.y + viewport.height - 16.0
        {
            agent.click_label_nth(title, 0)?;
            return Ok(());
        }
        agent.target_mut().pointer_move(sidebar);
        agent.scroll(0.0, 48.0)?;
    }
    Err(HarnessError::MissingLabel {
        label: title.to_owned(),
    })
}

#[test]
#[ignore = "manual PNG render sweep"]
fn render_every_page() -> Result<(), Box<dyn std::error::Error>> {
    let after = std::env::var("ZELO_RENDER_AFTER").is_ok();
    let sub = if after {
        "catalog-after"
    } else {
        "catalog-before"
    };
    let out = std::env::var("ZELO_REVIEW_DIR").map_or_else(
        |_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/zelo-review")
                .join(sub)
        },
        PathBuf::from,
    );
    let button_only = std::env::var("ZELO_RENDER_BUTTON_ONLY").is_ok();
    let pages: Vec<PageId> = if button_only {
        vec![PageId::Button]
    } else {
        PageId::ALL.to_vec()
    };
    for dark in [true, false] {
        let theme = if dark { "dark" } else { "light" };
        let mut agent = Agent::new(
            Runtime::new(
                Catalog::with_page(PageId::Overview, dark),
                Size::new(1100.0, 740.0),
            ),
            2.0,
        );
        agent.wait_until_quiescent(8)?;
        for page in pages.clone() {
            agent.resize(Size::new(1100.0, 740.0), 2.0)?;
            agent.wait_until_quiescent(8)?;
            if page != PageId::Overview {
                click_nav(&mut agent, page)?;
            }
            if std::env::var("ZELO_RENDER_PALETTE").is_ok() {
                // Resizing closes transient layers. Open the palette after
                // each resize so the screenshot really exercises the overlay.
                std::fs::create_dir_all(&out)?;
                for spec in [
                    ViewportSpec::new("desktop-1x", SWEEP_DESKTOP, 1.0),
                    ViewportSpec::new("desktop-1_5x", SWEEP_DESKTOP, 1.5),
                    ViewportSpec::DESKTOP,
                    ViewportSpec::COMPACT,
                ] {
                    agent.resize(spec.size, spec.scale_factor)?;
                    agent.wait_until_quiescent(8)?;
                    agent.press_key_with(Key::Character('k'), Modifiers::primary())?;
                    agent.type_text("tab")?;
                    agent.wait_until_quiescent(8)?;
                    assert!(agent.target().app().palette_is_open());
                    capture_state(&mut agent, &out, &format!("palette-{theme}-{}", spec.name))?;
                    agent.press_key(Key::Escape)?;
                }
            }
            let state = format!("{}-{theme}", slug(page.title()));
            let reports = agent.audit_viewports(&state, &out, &ViewportSpec::STANDARD)?;
            for report in &reports {
                assert!(
                    report.is_clean(),
                    "{} {}: {:?}",
                    report.state_name,
                    report.viewport_name,
                    report.violations
                );
            }
            if std::env::var("ZELO_RENDER_LOWER").is_ok() {
                let rect = agent.viewport_rect();
                agent.target_mut().pointer_move(Point::new(
                    rect.x + rect.width * 0.7,
                    rect.y + rect.height * 0.5,
                ));
                for _ in 0..10 {
                    agent.scroll(0.0, 320.0)?;
                }
                agent.wait_until_quiescent(8)?;
                let lower = format!("{state}-lower");
                let reports = agent.audit_viewports(&lower, &out, &ViewportSpec::STANDARD)?;
                for report in &reports {
                    assert!(
                        report.is_clean(),
                        "{} {}: {:?}",
                        report.state_name,
                        report.viewport_name,
                        report.violations
                    );
                }
            }
        }
    }
    Ok(())
}

// ---------- Interactive / compact manual PNG sweep ----------

/// Writes one exact-name PNG, keeping the frame even if an invariant is
/// violated so a human can still inspect the rendered state.
fn capture_state(
    agent: &mut Agent<Runtime<Catalog>>,
    out: &Path,
    name: &str,
) -> Result<(), HarnessError> {
    agent.settle();
    let violations = agent.check_invariants();
    agent.write_png(&out.join(format!("{name}.png")))?;
    assert!(violations.is_empty(), "{name}: {violations:?}");
    Ok(())
}

/// One fresh desktop agent per state: overlays from an earlier page never
/// bleed into the next capture.
fn desktop_state(
    out: &Path,
    dark: bool,
    name: &str,
    page: PageId,
    action: impl FnOnce(&mut Agent<Runtime<Catalog>>) -> Result<(), HarnessError>,
) -> Result<(), HarnessError> {
    let mut agent = Agent::new(
        Runtime::new(Catalog::with_page(PageId::Overview, dark), SWEEP_DESKTOP),
        2.0,
    );
    agent.resize(SWEEP_DESKTOP, 2.0)?;
    if page != PageId::Overview {
        click_nav(&mut agent, page)?;
    }
    action(&mut agent)?;
    agent.wait_until_quiescent(8)?;
    capture_state(&mut agent, out, name)
}

fn compact_state(
    out: &Path,
    dark: bool,
    name: &str,
    page: Option<PageId>,
    action: impl FnOnce(&mut Agent<Runtime<Catalog>>) -> Result<(), HarnessError>,
) -> Result<(), HarnessError> {
    let mut agent = Agent::new(
        Runtime::new(Catalog::with_page(PageId::Overview, dark), SWEEP_COMPACT),
        2.0,
    );
    agent.resize(SWEEP_COMPACT, 2.0)?;
    if let Some(page) = page {
        // Compact hides the page list until the top-bar toggle opens it;
        // opening a page closes the list again (`show_page`).
        agent.click_label_nth("Components", 0)?;
        click_nav(&mut agent, page)?;
    }
    action(&mut agent)?;
    agent.wait_until_quiescent(8)?;
    capture_state(&mut agent, out, name)
}

#[test]
#[ignore = "manual interactive PNG sweep"]
fn render_interactive_states() -> Result<(), Box<dyn std::error::Error>> {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("interactive-actual");
    std::fs::create_dir_all(&out)?;

    for dark in [true, false] {
        let theme = if dark { "dark" } else { "light" };

        let click = |label: &'static str| {
            move |agent: &mut Agent<Runtime<Catalog>>| -> Result<(), HarnessError> {
                agent.click_label_nth(label, 0)?;
                Ok(())
            }
        };
        let no_op = |_: &mut Agent<Runtime<Catalog>>| -> Result<(), HarnessError> { Ok(()) };

        // Expanded overlays and hover states that a static page sweep misses.
        desktop_state(
            &out,
            dark,
            &format!("select-open-{theme}"),
            PageId::Select,
            click("Choose an option"),
        )?;
        desktop_state(
            &out,
            dark,
            &format!("combobox-open-{theme}"),
            PageId::Combobox,
            click("Pick a framework"),
        )?;
        desktop_state(
            &out,
            dark,
            &format!("menu-open-{theme}"),
            PageId::Menu,
            click("Open menu"),
        )?;
        desktop_state(
            &out,
            dark,
            &format!("context-menu-open-{theme}"),
            PageId::ContextMenu,
            click("Open context menu"),
        )?;
        desktop_state(
            &out,
            dark,
            &format!("popover-open-{theme}"),
            PageId::Popover,
            click("Open popover"),
        )?;
        desktop_state(
            &out,
            dark,
            &format!("drawer-open-{theme}"),
            PageId::Drawer,
            click("Open drawer"),
        )?;
        desktop_state(
            &out,
            dark,
            &format!("toast-open-{theme}"),
            PageId::Toast,
            click("Show toast"),
        )?;
        desktop_state(
            &out,
            dark,
            &format!("tooltip-open-{theme}"),
            PageId::Tooltip,
            |agent| {
                let point =
                    agent
                        .label_center("Tooltip target")
                        .ok_or(HarnessError::MissingLabel {
                            label: "Tooltip target".to_owned(),
                        })?;
                agent.target_mut().pointer_move(point);
                agent.wait_until_quiescent(8)?;
                Ok(())
            },
        )?;
        desktop_state(
            &out,
            dark,
            &format!("palette-open-{theme}"),
            PageId::Overview,
            |agent| {
                agent.press_key_with(Key::Character('k'), Modifiers::primary())?;
                agent.type_text("tab")
            },
        )?;

        // Fixed views from this pass, at the same desktop viewport.
        for (name, page) in [
            ("divider-fixed", PageId::Divider),
            ("text-fixed", PageId::Text),
            ("splitpane-fixed", PageId::SplitPane),
            ("colour-picker-fixed", PageId::ColorPicker),
        ] {
            desktop_state(&out, dark, &format!("{name}-{theme}"), page, no_op)?;
        }

        // 360×740 compact sweep: overview first, then one-column page views.
        compact_state(
            &out,
            dark,
            &format!("compact-360-overview-{theme}"),
            None,
            no_op,
        )?;
        for (name, page) in [
            ("divider", PageId::Divider),
            ("button", PageId::Button),
            ("table", PageId::Table),
        ] {
            compact_state(
                &out,
                dark,
                &format!("compact-360-{name}-{theme}"),
                Some(page),
                no_op,
            )?;
        }
        compact_state(
            &out,
            dark,
            &format!("compact-360-dialog-open-{theme}"),
            Some(PageId::Dialog),
            click("Open dialog"),
        )?;
    }
    Ok(())
}

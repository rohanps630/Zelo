//! Manual render sweep: every catalog page via the sidebar, both themes.
//! Ignored by default; run with `--ignored ZELO_REVIEW_DIR=...` env override
//! or default `target/zelo-review/catalog-before` (before) / `catalog-after`.
//! Set `ZELO_RENDER_AFTER=1` to target the after directory and open Button
//! only when `ZELO_RENDER_BUTTON_ONLY=1`.

use std::path::PathBuf;

use zelo::app::Runtime;
use zelo::catalog::{Catalog, PageId};
use zelo_core::{Key, Modifiers, Point, Size};
use zelo_harness::{Agent, HarnessError, HarnessTarget, ViewportSpec};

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
                agent.press_key_with(Key::Character('k'), Modifiers::primary())?;
                agent.type_text("tab")?;
                agent.wait_until_quiescent(8)?;
                let state = format!("palette-{theme}");
                let reports = agent.audit_viewports(&state, &out, &ViewportSpec::STANDARD)?;
                for report in &reports {
                    assert!(
                        report.is_clean(),
                        "{}: {:?}",
                        report.state_name,
                        report.violations
                    );
                }
                agent.press_key(Key::Escape)?;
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

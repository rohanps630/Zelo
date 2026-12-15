//! Recipe journey + verification for `recipe_virtual_list`.

use zelo::harness::{Agent, VerifyCell, VerifyOptions, ViewportSpec, verify_app};
use zelo::prelude::*;

#[path = "../examples/recipe_virtual_list.rs"]
mod recipe;

fn agent() -> Result<Agent<Runtime<recipe::VirtualApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(recipe::VirtualApp::new(), Size::new(480.0, 560.0)),
        1.0,
    );
    agent.frame();
    Ok(agent)
}

fn has_row(agent: &Agent<Runtime<recipe::VirtualApp>>, index: usize) -> bool {
    let label = format!("Row {index}");
    agent
        .arena()
        .iter()
        .any(|(_, node)| node.label.as_deref() == Some(label.as_str()))
}

#[test]
fn only_a_window_is_mounted_and_wheel_scrolls_it() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent()?;
    let mounted = agent.arena().len();
    assert!(mounted < 100, "10k rows keep the arena small: {mounted}");
    assert!(has_row(&agent, 0));
    assert!(!has_row(&agent, 9_999));

    agent.scroll(0.0, 360.0)?;
    assert!(
        agent.target().app().list.offset() > 0.0,
        "wheel moved the window"
    );
    assert!(has_row(&agent, 10), "rows near the new top mounted");
    assert!(!has_row(&agent, 0), "the first row unmounted");
    Ok(())
}

#[test]
fn verify_is_clean() {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(recipe::VirtualApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("recipe-virtual-list")
            .write_pngs(false)
            .cells(vec![VerifyCell {
                spec: ViewportSpec::new("w800", Size::new(800.0, 600.0), 1.0),
                dark: true,
            }]),
    );
    assert!(
        report.is_clean(),
        "{}",
        report.assert_clean().err().unwrap_or_default()
    );
}

#[test]
fn entry_point_exists() {
    let _entry = recipe::main as fn() -> std::process::ExitCode;
}

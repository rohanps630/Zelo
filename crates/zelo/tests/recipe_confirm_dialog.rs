//! Recipe journey + verification for `recipe_confirm_dialog`.

use zelo::harness::{Agent, VerifyCell, VerifyOptions, ViewportSpec, verify_app};
use zelo::prelude::*;

#[path = "../examples/recipe_confirm_dialog.rs"]
mod recipe;

fn agent() -> Result<Agent<Runtime<recipe::ConfirmApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(recipe::ConfirmApp::new(), Size::new(480.0, 360.0)),
        1.0,
    );
    agent.frame();
    Ok(agent)
}

fn focused_label(agent: &Agent<Runtime<recipe::ConfirmApp>>) -> Option<String> {
    agent
        .arena()
        .focused()
        .and_then(|id| agent.arena().get(id))
        .and_then(|node| node.label.clone())
}

#[test]
fn escape_closes_and_returns_focus_to_the_opener() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent()?;
    agent.click_label("Delete account")?;
    assert!(agent.target().app().dialog_open);

    agent.press_key(Key::Escape)?;
    assert!(!agent.target().app().dialog_open, "Escape dismisses");
    assert!(!agent.target().app().deleted, "nothing was deleted");
    assert_eq!(
        focused_label(&agent).as_deref(),
        Some("Delete account"),
        "focus returned to the opener"
    );
    Ok(())
}

#[test]
fn confirm_deletes_after_a_cancel_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent()?;
    agent.click_label("Delete account")?;
    agent.click_label("Cancel")?;
    assert!(!agent.target().app().deleted);
    assert_eq!(focused_label(&agent).as_deref(), Some("Delete account"));

    agent.click_label("Delete account")?;
    agent.click_label("Confirm delete")?;
    assert!(agent.target().app().deleted);
    assert!(!agent.target().app().dialog_open);
    Ok(())
}

#[test]
fn verify_is_clean() {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(recipe::ConfirmApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("recipe-confirm-dialog")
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

//! Recipe journey + one-call verification for `recipe_form_validation`.

use zelo::harness::{Agent, VerifyCell, VerifyOptions, ViewportSpec, verify_app};
use zelo::prelude::*;

#[path = "../examples/recipe_form_validation.rs"]
mod recipe;

fn agent() -> Result<Agent<Runtime<recipe::FormApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(recipe::FormApp::new(), Size::new(480.0, 360.0)),
        1.0,
    );
    agent.frame();
    Ok(agent)
}

#[test]
fn validation_gates_submit_and_shows_errors() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent()?;
    // Disabled submit does nothing.
    agent.click_label_nth("Save", 0)?;
    assert!(!agent.target().app().saved);

    // Type an invalid email (Tab: Name field, then Email field).
    agent.press_key(Key::Tab)?;
    agent.type_text("Ada")?;
    agent.press_key(Key::Tab)?;
    agent.type_text("not-an-email")?;
    agent.press_key(Key::Enter)?;
    let app = agent.target().app();
    assert!(app.attempted, "Enter submitted the form");
    assert!(!app.saved, "invalid email blocks the save");
    let error_shown = agent.arena().iter().any(|(_, node)| {
        node.label
            .as_deref()
            .is_some_and(|label| label.contains("Enter a valid email address."))
    });
    assert!(error_shown, "field_with shows the email error");

    // Fix the email (select all, retype) and save for real.
    agent.press_key_with(Key::Character('a'), Modifiers::primary())?;
    agent.type_text("ada@example.com")?;
    agent.click_label_nth("Save", 0)?;
    assert!(agent.target().app().saved, "valid form saves");
    Ok(())
}

#[test]
fn verify_is_clean() {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(recipe::FormApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("recipe-form-validation")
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

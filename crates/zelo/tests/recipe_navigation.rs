//! Recipe journey + verification for `recipe_navigation`.

use zelo::harness::{Agent, VerifyCell, VerifyOptions, ViewportSpec, verify_app};
use zelo::prelude::*;

#[path = "../examples/recipe_navigation.rs"]
mod recipe;
use recipe::Screen;

fn agent() -> Result<Agent<Runtime<recipe::NavApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(recipe::NavApp::new(), Size::new(480.0, 360.0)),
        1.0,
    );
    agent.wait_until_quiescent(8)?;
    Ok(agent)
}

fn focused_label(agent: &Agent<Runtime<recipe::NavApp>>) -> Option<String> {
    agent
        .arena()
        .focused()
        .and_then(|id| agent.arena().get(id))
        .and_then(|node| node.label.clone())
}

#[test]
fn history_and_focus_restore_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent()?;
    assert_eq!(agent.target().app().screen, Screen::Home);
    assert_eq!(focused_label(&agent).as_deref(), Some("Open detail"));

    agent.click_label("Open detail")?;
    assert_eq!(agent.target().app().screen, Screen::Detail);
    assert_eq!(focused_label(&agent).as_deref(), Some("Open settings"));

    agent.click_label("Open settings")?;
    assert_eq!(agent.target().app().screen, Screen::Settings);
    assert_eq!(focused_label(&agent).as_deref(), Some("Done"));

    // Done goes back; focus returns to the button that opened Settings.
    agent.click_label("Done")?;
    assert_eq!(agent.target().app().screen, Screen::Detail);
    assert_eq!(focused_label(&agent).as_deref(), Some("Open settings"));

    // Alt+Left goes back home; focus returns to its opener button.
    let alt_left = Modifiers {
        shift: false,
        ctrl: false,
        alt: true,
        meta: false,
    };
    agent.press_key_with(Key::ArrowLeft, alt_left)?;
    assert_eq!(agent.target().app().screen, Screen::Home);
    assert_eq!(focused_label(&agent).as_deref(), Some("Open detail"));

    // Alt+Right goes forward again, focus back on Detail's opener.
    let alt_right = alt_left;
    agent.press_key_with(Key::ArrowRight, alt_right)?;
    assert_eq!(agent.target().app().screen, Screen::Detail);
    assert_eq!(focused_label(&agent).as_deref(), Some("Open settings"));
    Ok(())
}

#[test]
fn verify_is_clean() {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(recipe::NavApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("recipe-navigation")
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

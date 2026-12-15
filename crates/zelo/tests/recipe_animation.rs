//! Recipe journey + verification for `recipe_animation`.

use zelo::harness::{Agent, HarnessTarget, VerifyCell, VerifyOptions, ViewportSpec, verify_app};
use zelo::prelude::*;

#[path = "../examples/recipe_animation.rs"]
mod recipe;

fn agent() -> Result<Agent<Runtime<recipe::AnimApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(recipe::AnimApp::new(), Size::new(640.0, 360.0)),
        1.0,
    );
    agent.frame();
    Ok(agent)
}

/// Pointer press/release without `click_label`: its internal
/// quiescence wait would time out while the spring is still moving.
fn press(agent: &mut Agent<Runtime<recipe::AnimApp>>, label: &str) {
    let center = agent
        .arena()
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some(label))
        .map(|(_, node)| {
            Point::new(
                node.bounds.x + node.bounds.width / 2.0,
                node.bounds.y + node.bounds.height / 2.0,
            )
        })
        .unwrap_or_default();
    agent.target_mut().pointer_move(center);
    agent.frame();
    agent.target_mut().pointer_down(center);
    agent.target_mut().pointer_up(center);
    agent.frame();
}

#[test]
fn panel_springs_open_and_shut() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent()?;
    assert_eq!(agent.target().app().spring.value, 0.0, "starts closed");

    press(&mut agent, "Toggle panel");
    // Pump fixed frames: quiescence stops once motion is sub-pixel,
    // before the velocity tail settles.
    for _ in 0..240 {
        agent.frame();
    }
    let app = agent.target().app();
    assert!(app.open);
    assert!(
        (app.spring.value - 1.0).abs() < 0.01,
        "spring settled open: {}",
        app.spring.value
    );
    assert!(app.spring.is_settled());

    press(&mut agent, "Toggle panel");
    // Pump fixed frames: quiescence stops once motion is sub-pixel,
    // before the velocity tail settles.
    for _ in 0..240 {
        agent.frame();
    }
    let app = agent.target().app();
    assert!(!app.open);
    assert!(
        app.spring.value.abs() < 0.01,
        "spring settled shut: {}",
        app.spring.value
    );
    Ok(())
}

#[test]
fn verify_is_clean() {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(recipe::AnimApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("recipe-animation")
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

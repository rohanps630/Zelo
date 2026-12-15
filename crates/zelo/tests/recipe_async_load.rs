//! Recipe journey + verification for `recipe_async_load`.

use std::time::Duration;

use zelo::harness::{Agent, VerifyCell, VerifyOptions, ViewportSpec, verify_app};
use zelo::prelude::*;

#[path = "../examples/recipe_async_load.rs"]
mod recipe;
use recipe::LoadState;

fn agent() -> Result<Agent<Runtime<recipe::AsyncApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(recipe::AsyncApp::new(), Size::new(480.0, 360.0)),
        1.0,
    );
    agent.frame();
    Ok(agent)
}

fn settle(agent: &mut Agent<Runtime<recipe::AsyncApp>>) {
    let _ = agent
        .target_mut()
        .advance_timers(Duration::from_millis(400));
    agent.frame();
}

#[test]
fn load_empty_and_error_reach_their_states() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent()?;
    agent.click_label("Load")?;
    assert_eq!(agent.target().app().state, LoadState::Loading);
    settle(&mut agent);
    assert_eq!(
        agent.target().app().state,
        LoadState::Ready(vec!["alpha".to_owned(), "beta".to_owned()])
    );

    agent.click_label("Load empty")?;
    settle(&mut agent);
    assert_eq!(agent.target().app().state, LoadState::Empty);

    agent.click_label("Fail")?;
    settle(&mut agent);
    assert_eq!(
        agent.target().app().state,
        LoadState::Failed("network unreachable".to_owned())
    );
    Ok(())
}

#[test]
fn cancel_drops_the_late_result() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent()?;
    agent.click_label("Load")?;
    assert_eq!(agent.target().app().state, LoadState::Loading);
    agent.click_label("Cancel")?;
    assert_eq!(agent.target().app().state, LoadState::Idle);
    settle(&mut agent);
    assert_eq!(
        agent.target().app().state,
        LoadState::Idle,
        "the stale completion was dropped, not applied"
    );
    Ok(())
}

#[test]
fn verify_is_clean() {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(recipe::AsyncApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("recipe-async-load")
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

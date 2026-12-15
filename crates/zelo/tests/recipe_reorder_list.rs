//! Recipe journey + verification for `recipe_reorder_list`.

use zelo::harness::{Agent, HarnessTarget, VerifyCell, VerifyOptions, ViewportSpec, verify_app};
use zelo::prelude::*;

#[path = "../examples/recipe_reorder_list.rs"]
mod recipe;

fn agent() -> Result<Agent<Runtime<recipe::ReorderApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(recipe::ReorderApp::new(), Size::new(480.0, 360.0)),
        1.0,
    );
    agent.frame();
    Ok(agent)
}

fn center_of(agent: &Agent<Runtime<recipe::ReorderApp>>, label: &str) -> Point {
    agent
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .map(|(_, node)| {
            Point::new(
                node.bounds.x + node.bounds.width / 2.0,
                node.bounds.y + node.bounds.height / 2.0,
            )
        })
        .unwrap_or_default()
}

fn labels(agent: &Agent<Runtime<recipe::ReorderApp>>) -> Vec<String> {
    agent
        .target()
        .app()
        .items
        .iter()
        .map(|row| row.label.clone())
        .collect()
}

#[test]
fn drag_moves_the_row_and_alt_arrows_move_the_selection() -> Result<(), Box<dyn std::error::Error>>
{
    let mut agent = agent()?;
    assert_eq!(labels(&agent), ["Alpha", "Bravo", "Charlie", "Delta"]);

    // Drag Alpha down onto Charlie's row: live move to index 2.
    let from = center_of(&agent, "Alpha");
    let to = center_of(&agent, "Charlie");
    agent.target_mut().pointer_move(from);
    agent.target_mut().pointer_down(from);
    agent.frame();
    agent.target_mut().pointer_move(to);
    agent.frame();
    agent.target_mut().pointer_up(to);
    agent.frame();
    assert_eq!(labels(&agent), ["Bravo", "Charlie", "Alpha", "Delta"]);

    // Alt+Down moves the selected row (Alpha) one more step.
    let alt_down = Modifiers {
        shift: false,
        ctrl: false,
        alt: true,
        meta: false,
    };
    agent.press_key_with(Key::ArrowDown, alt_down)?;
    assert_eq!(labels(&agent), ["Bravo", "Charlie", "Delta", "Alpha"]);

    // Alt+Up moves it back.
    agent.press_key_with(Key::ArrowUp, alt_down)?;
    assert_eq!(labels(&agent), ["Bravo", "Charlie", "Alpha", "Delta"]);
    Ok(())
}

#[test]
fn verify_is_clean() {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(recipe::ReorderApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("recipe-reorder-list")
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

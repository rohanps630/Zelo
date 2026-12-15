//! Recipe journey + verification for `recipe_crud_list`.

use zelo::harness::{Agent, VerifyCell, VerifyOptions, ViewportSpec, verify_app};
use zelo::prelude::*;

#[path = "../examples/recipe_crud_list.rs"]
mod recipe;

fn agent() -> Result<Agent<Runtime<recipe::CrudApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(recipe::CrudApp::new(), Size::new(480.0, 360.0)),
        1.0,
    );
    agent.frame();
    Ok(agent)
}

fn has_label(agent: &Agent<Runtime<recipe::CrudApp>>, label: &str) -> bool {
    agent
        .arena()
        .iter()
        .any(|(_, node)| node.label.as_deref() == Some(label))
}

#[test]
fn add_edit_delete_and_empty_state() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent()?;
    assert!(has_label(&agent, "Nothing here yet."), "empty state first");

    agent.click_label("Todo")?;
    agent.type_text("first")?;
    agent.click_label("Add")?;
    agent.click_label("Todo")?;
    agent.type_text("second")?;
    agent.click_label("Add")?;
    let labels: Vec<&str> = agent
        .target()
        .app()
        .rows
        .iter()
        .map(|row| row.label.as_str())
        .collect();
    assert_eq!(labels, ["first", "second"]);

    // Edit the first row through the draft field.
    agent.click_label_nth("Edit", 0)?;
    assert_eq!(agent.target().app().editing, Some(1));
    agent.click_label("Todo")?;
    agent.type_text("!")?;
    agent.click_label("Save edit")?;
    assert_eq!(agent.target().app().rows[0].label, "first!");

    // Delete both rows; the empty state returns.
    agent.click_label_nth("Delete", 1)?;
    assert_eq!(agent.target().app().rows.len(), 1);
    agent.click_label_nth("Delete", 0)?;
    assert!(agent.target().app().rows.is_empty());
    assert!(has_label(&agent, "Nothing here yet."));
    Ok(())
}

#[test]
fn verify_is_clean() {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(recipe::CrudApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("recipe-crud-list")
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

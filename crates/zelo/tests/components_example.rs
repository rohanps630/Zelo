//! Composition example (D7) driven through the harness: instance ids keep two
//! counters independent, and a per-row delete removes the row it names.

use zelo::prelude::*;
use zelo_harness::{Agent, HarnessError};

#[path = "../examples/components.rs"]
mod components;

fn new_agent() -> Agent<Runtime<components::ComponentsApp>> {
    Agent::new(
        Runtime::new(components::ComponentsApp::new(), Size::new(720.0, 520.0)),
        1.0,
    )
}

#[test]
fn clicking_one_counter_never_changes_the_other() -> Result<(), HarnessError> {
    // Reference the entry point so the included module is fully used.
    let _entry = components::main as fn() -> std::process::ExitCode;

    let mut agent = new_agent();
    agent.frame();

    agent.click_label("Add A")?;
    let (a, b) = {
        let app = agent.target().app();
        (app.counters[0].count, app.counters[1].count)
    };
    assert_eq!(a, 1, "A handles its own press");
    assert_eq!(b, 0, "B never sees A's message");

    agent.click_label("Add B")?;
    let (a, b) = {
        let app = agent.target().app();
        (app.counters[0].count, app.counters[1].count)
    };
    assert_eq!(a, 1, "A is unchanged by B's press");
    assert_eq!(b, 1, "B handles its own press");
    Ok(())
}

#[test]
fn deleting_a_todo_removes_the_right_row() -> Result<(), HarnessError> {
    // Reference the entry point so the included module is fully used.
    let _entry = components::main as fn() -> std::process::ExitCode;

    let mut agent = new_agent();
    agent.frame();

    let before: Vec<u64> = agent
        .target()
        .app()
        .todos
        .items
        .iter()
        .map(|item| item.id)
        .collect();
    assert!(before.len() >= 2, "the list starts with rows to delete");
    let target = before[1];

    agent.click_label(&format!("Delete {target}"))?;

    let after: Vec<u64> = agent
        .target()
        .app()
        .todos
        .items
        .iter()
        .map(|item| item.id)
        .collect();
    assert!(!after.contains(&target), "the clicked row is gone");
    assert_eq!(after.len(), before.len() - 1, "exactly one row was removed");
    for id in before.iter().filter(|id| **id != target) {
        assert!(after.contains(id), "row {id} survived");
    }
    Ok(())
}

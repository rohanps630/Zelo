//! Journey for the `from_react` example (the Zelo side of FROM_REACT.md).

use zelo::harness::{Agent, check_invariants};
use zelo::prelude::*;

#[path = "../examples/from_react.rs"]
mod from_react;

#[test]
fn counter_and_controlled_field_behave() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(from_react::ReactMirrorApp::new(), Size::new(420.0, 320.0)),
        1.0,
    );
    agent.frame();

    agent.click_label("Increment")?;
    agent.click_label("Increment")?;
    assert_eq!(agent.target().app().count, 2);

    agent.click_label("Note")?;
    agent.type_text("Ada")?;
    assert_eq!(agent.target().app().draft.text(), "Ada");
    let greeted = agent
        .arena()
        .iter()
        .any(|(_, node)| node.label.as_deref() == Some("Hello, Ada"));
    assert!(
        greeted,
        "conditional greeting renders: {:?}",
        agent.arena().iter().count()
    );

    let violations = check_invariants(agent.arena(), Rect::new(0.0, 0.0, 420.0, 320.0));
    assert!(violations.is_empty(), "{violations:?}");
    Ok(())
}

#[test]
fn entry_point_exists() {
    let _entry = from_react::main as fn() -> std::process::ExitCode;
}

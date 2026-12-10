//! The compiled guide app (T30f): drives `examples/notes.rs` through
//! the harness — keyed field editing, save, dialog Escape, and timer.

use std::time::Duration;

use zelo::prelude::*;
use zelo_harness::{Agent, HarnessError};

#[path = "../examples/notes.rs"]
mod notes;

#[test]
fn notes_example_full_journey() -> Result<(), HarnessError> {
    // Reference the entry point so the included module is fully used.
    let _entry = notes::main as fn() -> std::process::ExitCode;

    let mut agent = Agent::new(
        Runtime::new(notes::NotesApp::new(), Size::new(560.0, 420.0)),
        1.0,
    );
    agent.frame();

    // Timer greeting arrives on the virtual clock.
    let _ = agent
        .target_mut()
        .advance_timers(Duration::from_millis(400));
    agent.frame();
    assert_eq!(agent.target().app().greeting, "Welcome to Notes");

    // Type into the keyed draft (Tab focuses it), Backspace edits.
    agent.press_key(Key::Tab)?;
    agent.type_text("first note")?;
    agent.press_key(Key::Backspace)?;
    assert_eq!(agent.target().app().draft.text(), "first not");

    // Save appends a keyed row and clears the draft.
    agent.click_label_nth("Add note", 0)?;
    assert_eq!(agent.target().app().notes.len(), 1);
    assert_eq!(agent.target().app().notes[0].1, "first not");
    assert_eq!(agent.target().app().draft.text(), "");

    // Dialog opens and Escape dismisses it via the framework Dismiss.
    agent.click_label_nth("About", 0)?;
    assert!(agent.target().app().dialog_open);
    agent.press_key(Key::Escape)?;
    assert!(
        !agent.target().app().dialog_open,
        "Escape must dismiss the dialog scope"
    );
    Ok(())
}

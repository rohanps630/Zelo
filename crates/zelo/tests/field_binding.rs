//! D3 field binding: `Cx::edit_field` routes typed text by the `TextEdit`
//! instance id, so same-label fields stay distinct and no `.key(..)` (or
//! ancestor key path) is needed. `edit_text` + `focused_key` keep working but
//! are no longer the recipe.

use zelo::kit::EditOutcome;
use zelo::prelude::*;
use zelo_harness::Agent;

struct BindingApp {
    first: TextEdit,
    second: TextEdit,
    first_outcome: EditOutcome,
    second_outcome: EditOutcome,
    paste_error: Option<String>,
}

impl BindingApp {
    fn new() -> Self {
        Self {
            // Same label on purpose: label routing would conflate them.
            first: TextEdit::single_line().with_label("Name"),
            second: TextEdit::single_line().with_label("Name"),
            first_outcome: EditOutcome::default(),
            second_outcome: EditOutcome::default(),
            paste_error: None,
        }
    }
}

impl App for BindingApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        // The paste test needs a known clipboard. A headless host reports
        // ZELO-005 instead; the test allows for that explicitly.
        let _ = cx.clipboard.set("pasted");
    }

    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col().key("root").p(12.0).gap(8.0).w(320.0).children([
            // Unkeyed ancestor: the old focused_key path gains a positional
            // segment here and stops matching.
            col().child(self.first.view_auto(&theme, true)),
            // Keyed ancestor that is not the field itself.
            row().key("box").child(self.second.view_auto(&theme, true)),
        ])
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        // No routing: every field sees the event, and only the focused one
        // edits. The field elements carry no keys of their own.
        self.first_outcome = cx.edit_field(&mut self.first, &event);
        self.second_outcome = cx.edit_field(&mut self.second, &event);
        if let Some(error) = self
            .first_outcome
            .error
            .as_ref()
            .or(self.second_outcome.error.as_ref())
        {
            self.paste_error = Some(error.clone());
        }
        if self.first_outcome.changed || self.second_outcome.changed {
            Update::Rebuild
        } else {
            Update::None
        }
    }
}

fn binding_agent() -> Agent<Runtime<BindingApp>> {
    let mut agent = Agent::new(
        Runtime::new(BindingApp::new(), Size::new(320.0, 200.0)),
        1.0,
    );
    agent.frame();
    agent
}

#[test]
fn same_label_fields_edit_independently_without_keys() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = binding_agent();
    // Tab focuses the first field; typing reaches only it.
    agent.press_key(Key::Tab)?;
    agent.type_text("alpha")?;
    assert_eq!(agent.target().app().first.text(), "alpha");
    assert_eq!(agent.target().app().second.text(), "");

    // Tab to the second (same label, different instance id): edits land
    // there now, and the first field keeps its text.
    agent.press_key(Key::Tab)?;
    agent.type_text("beta")?;
    assert_eq!(agent.target().app().first.text(), "alpha");
    assert_eq!(agent.target().app().second.text(), "beta");
    Ok(())
}

#[test]
fn fields_under_unkeyed_and_keyed_ancestors_still_edit() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = binding_agent();
    // The field under the unkeyed column takes focus first.
    agent.press_key(Key::Tab)?;
    agent.type_text("one")?;
    assert_eq!(agent.target().app().first.text(), "one");

    // The field under the keyed row takes it after one Tab.
    agent.press_key(Key::Tab)?;
    agent.type_text("two")?;
    assert_eq!(agent.target().app().second.text(), "two");
    Ok(())
}

#[test]
fn edit_field_is_a_no_op_for_an_unfocused_field() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = binding_agent();
    // Nothing is focused yet: typing reaches neither field.
    agent.type_text("lost")?;
    assert_eq!(agent.target().app().first.text(), "");
    assert_eq!(agent.target().app().second.text(), "");
    assert!(
        !agent.target().app().first_outcome.handled,
        "an unfocused field reports the event as unhandled"
    );

    // Focus the first field: it handles the text, the second stays a no-op.
    agent.press_key(Key::Tab)?;
    agent.type_text("kept")?;
    let app = agent.target().app();
    assert!(app.first_outcome.handled, "the focused field handled it");
    assert!(
        !app.second_outcome.handled,
        "the unfocused field ignored it"
    );
    assert_eq!(app.first.text(), "kept");
    assert_eq!(app.second.text(), "");
    Ok(())
}

#[test]
fn ime_preedit_and_key_repeat_reach_the_focused_field() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = binding_agent();
    agent.press_key(Key::Tab)?;

    // IME composition lands in the focused field only.
    agent.ime_preedit(Some("に".to_owned()), None)?;
    assert_eq!(agent.target().app().first.preedit(), Some("に"));
    assert_eq!(agent.target().app().second.preedit(), None);
    assert!(agent.target().app().first_outcome.handled);
    agent.ime_preedit(None, None)?;
    assert_eq!(agent.target().app().first.preedit(), None);

    // Held Backspace repeats through the same path as edit_text.
    agent.type_text("abc")?;
    agent.key_repeat(Key::Backspace, Modifiers::NONE)?;
    assert_eq!(agent.target().app().first.text(), "ab");
    assert_eq!(agent.target().app().second.text(), "");
    Ok(())
}

#[test]
fn clipboard_paste_reaches_the_focused_field() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = binding_agent();
    agent.press_key(Key::Tab)?;
    agent.press_key_with(Key::Character('v'), Modifiers::primary())?;

    let app = agent.target().app();
    if let Some(error) = app.paste_error.as_deref() {
        // Headless CI has no clipboard backend: the failure is surfaced
        // (ZELO-005) and nothing is inserted, never a silent no-op.
        assert!(!error.is_empty(), "the clipboard failure is reported");
        assert_eq!(app.first.text(), "");
        assert_eq!(app.second.text(), "");
    } else {
        assert_eq!(app.first.text(), "pasted");
        assert_eq!(app.second.text(), "", "paste never crosses fields");
    }
    Ok(())
}

#[test]
fn update_from_edit_outcome_rebuilds_only_when_changed() {
    assert_eq!(Update::from(EditOutcome::default()), Update::None);
    assert_eq!(
        Update::from(EditOutcome {
            handled: true,
            changed: true,
            error: None,
        }),
        Update::Rebuild
    );
    assert_eq!(
        Update::from(EditOutcome {
            handled: true,
            changed: false,
            error: None,
        }),
        Update::None
    );
}

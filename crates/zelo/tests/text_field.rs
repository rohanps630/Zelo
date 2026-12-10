//! Facade text-field journeys (T27a): the guide recipe — keyed fields,
//! `focused_key` routing, `Cx::edit_text` — editing with the keyboard,
//! including two fields that share one label.

use zelo::kit::{EditOutcome, TextEdit, Theme};
use zelo::prelude::*;
use zelo_harness::Agent;

/// The guide pattern: each field has a stable key; routing matches the
/// focused key, never the label string.
struct TwoFields {
    first: TextEdit,
    second: TextEdit,
}

impl TwoFields {
    fn new() -> Self {
        Self {
            // Same label on purpose: label routing would conflate them.
            first: TextEdit::single_line().with_label("Name"),
            second: TextEdit::single_line().with_label("Name"),
        }
    }
}

fn first_key() -> NodeKey {
    NodeKey::path(&["root", "first"])
}

fn second_key() -> NodeKey {
    NodeKey::path(&["root", "second"])
}

impl App for TwoFields {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        col().key("root").w(300.0).h(120.0).children([
            self.first.view_auto(&theme, true).key("first"),
            self.second.view_auto(&theme, true).key("second"),
        ])
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        let focused = cx.focused_key();
        let outcome = if focused == Some(first_key()) {
            cx.edit_text(&mut self.first, &e)
        } else if focused == Some(second_key()) {
            cx.edit_text(&mut self.second, &e)
        } else {
            EditOutcome::default()
        };
        if outcome.changed {
            Update::Rebuild
        } else {
            Update::None
        }
    }
}

#[test]
fn same_label_fields_route_independently_by_key() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = Agent::new(Runtime::new(TwoFields::new(), Size::new(300.0, 120.0)), 1.0);
    agent.frame();
    // Tab focuses the first field; typing plus Backspace edits only it.
    agent.press_key(Key::Tab)?;
    agent.type_text("hello")?;
    agent.press_key(Key::Backspace)?;
    assert_eq!(agent.target().app().first.text(), "hell");
    assert_eq!(agent.target().app().second.text(), "");

    // Tab to the second field (same label): edits land there now.
    agent.press_key(Key::Tab)?;
    agent.type_text("world")?;
    assert_eq!(agent.target().app().first.text(), "hell");
    assert_eq!(agent.target().app().second.text(), "world");

    // Shift+Left selects, Ctrl+A selects all, Ctrl+Z undoes.
    agent.press_key_with(Key::ArrowLeft, Modifiers::SHIFT)?;
    agent.press_key_with(Key::Character('a'), Modifiers::CTRL)?;
    agent.press_key_with(Key::Character('z'), Modifiers::CTRL)?;
    assert_eq!(
        agent.target().app().second.text(),
        "",
        "undo reverts the typed insertion (selection ops are not undo steps)"
    );
    Ok(())
}

/// The minimal guide example: one keyed field, Backspace works.
struct GuideField {
    name: TextEdit,
}

impl App for GuideField {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        col()
            .key("root")
            .w(300.0)
            .h(80.0)
            .child(self.name.view_auto(&theme, true).key("name"))
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        if cx.focused_key() == Some(NodeKey::path(&["root", "name"])) {
            let outcome = cx.edit_text(&mut self.name, &e);
            if outcome.changed {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

#[test]
fn guide_recipe_field_edits_with_backspace() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = Agent::new(
        Runtime::new(
            GuideField {
                name: TextEdit::single_line(),
            },
            Size::new(300.0, 80.0),
        ),
        1.0,
    );
    agent.frame();
    agent.press_key(Key::Tab)?;
    agent.type_text("Zelo")?;
    agent.press_key(Key::Backspace)?;
    agent.press_key(Key::Backspace)?;
    assert_eq!(agent.target().app().name.text(), "Ze");
    Ok(())
}

#[test]
fn textarea_wheel_scroll_moves_content() -> Result<(), zelo_harness::HarnessError> {
    struct Area {
        edit: TextEdit,
    }
    impl App for Area {
        fn view(&mut self, _cx: &mut Cx<'_>) -> El {
            let theme = Theme::dark();
            col()
                .key("root")
                .w(300.0)
                .h(140.0)
                .child(self.edit.view_auto(&theme, true).key("area"))
        }
        fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
            if cx.focused_key() == Some(NodeKey::path(&["root", "area"])) {
                let outcome = cx.edit_text(&mut self.edit, &e);
                if outcome.changed {
                    return Update::Rebuild;
                }
            }
            Update::None
        }
    }
    let text: String = (0..20).map(|i| format!("line{i}\n")).collect();
    let mut agent = Agent::new(
        Runtime::new(
            Area {
                edit: TextEdit::multiline().with_text(text),
            },
            Size::new(300.0, 140.0),
        ),
        1.0,
    );
    agent.frame();
    agent.press_key(Key::Tab)?;
    agent.scroll(0.0, 60.0)?;
    assert!(
        agent.target().app().edit.scroll_y() > 0.0,
        "wheel over the focused textarea scrolls it"
    );
    Ok(())
}

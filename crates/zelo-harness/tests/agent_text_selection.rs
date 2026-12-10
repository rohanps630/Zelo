//! Harness journey for AccessKit `SetTextSelection` (T24e): the
//! scripted action reaches the app's `TextEdit` through the real
//! runtime and the rebuilt arena carries the applied byte range.

use zelo::kit::TextEdit;
use zelo::prelude::*;
use zelo_harness::{AccessActionKind, Agent, HarnessError};

struct SelectionJourney {
    edit: TextEdit,
}

impl App for SelectionJourney {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = zelo::kit::Theme::dark();
        col()
            .w(300.0)
            .h(120.0)
            .child(self.edit.view_auto(&theme, true).key("field"))
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::SetTextSelection { anchor, focus, .. } => {
                self.edit.select_range(anchor, focus);
                Update::Rebuild
            }
            _ => Update::None,
        }
    }
}

#[test]
fn agent_set_text_selection_applies_characters_as_bytes() -> Result<(), HarnessError> {
    // "héllo": characters h=0, é=1, l=2, l=3, o=4; bytes of "éll" are 1..5.
    let app = SelectionJourney {
        edit: TextEdit::single_line()
            .with_text("héllo")
            .with_label("Name"),
    };
    let mut agent = Agent::new(Runtime::new(app, Size::new(300.0, 120.0)), 1.0);
    agent.frame();
    let handled = agent.access_action_on(
        "Name",
        AccessActionKind::SetTextSelection {
            anchor: 1,
            focus: 4,
        },
    )?;
    assert!(handled, "runtime accepts the selection request");
    let edit = &agent.target().app().edit;
    assert_eq!(edit.selection(), Some((1, 5)));
    assert_eq!(edit.anchor(), 1);
    assert_eq!(edit.cursor(), 5);

    agent.frame();
    let node = agent
        .arena()
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some("Name"))
        .map(|(_, n)| n.selection)
        .ok_or(HarnessError::MissingLabel {
            label: "Name".to_owned(),
        })?;
    assert_eq!(node, Some((1, 5)), "rebuilt field publishes the range");
    Ok(())
}

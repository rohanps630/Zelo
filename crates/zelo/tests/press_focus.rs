//! Press-focus contract (Phase 7a gap G9): ARCHITECTURE's interaction
//! model says "a press focuses that control". Before this file, a
//! pointer press never moved keyboard focus (the catalog papered over
//! it app-side); these tests pin the runtime behaviour directly.

use zelo::prelude::*;
use zelo_harness::Agent;

struct ProbeApp {
    edit: TextEdit,
}

impl App for ProbeApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        col()
            .key("root")
            .p(10.0)
            .gap(8.0)
            .child(
                button_auto(&theme, "Go", ButtonVariant::Primary, true)
                    .key("go")
                    .action(ActionId::new("probe.go")),
            )
            .child(button_auto(&theme, "Off", ButtonVariant::Secondary, false).key("off"))
            .child(self.edit.view_auto(&theme, true).key("field").w(200.0))
    }
    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        if cx.focused_label().as_deref() == Some("Field") {
            let outcome = cx.edit_text(&mut self.edit, &event);
            if outcome.changed {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

fn agent() -> Agent<Runtime<ProbeApp>> {
    let app = ProbeApp {
        edit: TextEdit::single_line().with_label("Field"),
    };
    let mut agent = Agent::new(Runtime::new(app, Size::new(320.0, 200.0)), 1.0);
    agent.frame();
    agent
}

#[test]
fn primary_press_focuses_the_pressed_button() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent();
    agent.click_label("Go")?;
    assert_eq!(
        agent.target().focused_label().as_deref(),
        Some("Go"),
        "a primary press must move keyboard focus to the pressed control"
    );
    Ok(())
}

#[test]
fn primary_press_focuses_the_pressed_text_field_and_typing_lands()
-> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent();
    agent.click_label("Field")?;
    assert_eq!(
        agent.target().focused_label().as_deref(),
        Some("Field"),
        "clicking a text field focuses it"
    );
    agent.type_text("hi")?;
    assert_eq!(
        agent.target().app().edit.text(),
        "hi",
        "typed text lands in the clicked field without Tab first"
    );
    Ok(())
}

#[test]
fn press_on_disabled_or_empty_space_never_takes_focus() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent();
    agent.click_label("Go")?;
    assert_eq!(agent.target().focused_label().as_deref(), Some("Go"));
    // Disabled button: press passes through / does not focus it.
    agent.click_label("Off")?;
    assert_eq!(
        agent.target().focused_label().as_deref(),
        Some("Go"),
        "a disabled control never takes focus"
    );
    Ok(())
}

#[test]
fn secondary_press_does_not_focus() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent();
    agent.click_label_with(PointerButton::Secondary, "Go")?;
    assert_eq!(
        agent.target().focused_label(),
        None,
        "only primary presses move focus (context menus must not steal it)"
    );
    Ok(())
}

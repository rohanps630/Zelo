//! Facade measure supply (T27d/T35b): `Cx::edit_text` feeds the real
//! text engine's measured prefix widths + the focused field's inner
//! width into the kit's measured key path, so single-line caret
//! scrolling follows shaped widths (not the 0.55em approximation)
//! and ArrowUp/Down travel wrapped visual lines.

use zelo::kit::{TextEdit, Theme};
use zelo::prelude::*;
use zelo_harness::Agent;

struct Field {
    edit: TextEdit,
}

impl Field {
    fn key() -> NodeKey {
        NodeKey::path(&["root", "field"])
    }
}

impl App for Field {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        col()
            .key("root")
            .w(140.0)
            .h(160.0)
            .child(self.edit.view_auto(&theme, true).key("field"))
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        if cx.focused_key() == Some(Self::key()) {
            let outcome = cx.edit_text(&mut self.edit, &e);
            if outcome.changed || outcome.handled {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

#[test]
fn typed_wide_text_scrolls_by_measured_width() -> Result<(), zelo_harness::HarnessError> {
    // 12 W's at 14px: shaped width ~155px > the ~120px inner well,
    // while the 0.55em approximation (12 * 14 * 0.55 = 92px) fits.
    let mut agent = Agent::new(
        Runtime::new(
            Field {
                edit: TextEdit::single_line(),
            },
            Size::new(140.0, 160.0),
        ),
        1.0,
    );
    agent.frame();
    agent.press_key(Key::Tab)?;
    agent.type_text("WWWWWWWWWWWW")?;
    let app = agent.target().app();
    assert_eq!(app.edit.text(), "WWWWWWWWWWWW");
    assert!(
        app.edit.scroll_x() > 10.0,
        "caret scrolls by measured width, not the approximation: scroll_x={}",
        app.edit.scroll_x()
    );
    Ok(())
}

#[test]
fn arrow_down_travels_wrapped_visual_lines() -> Result<(), zelo_harness::HarnessError> {
    // One logical line of 30 chars in a ~120px well wraps to several
    // visual lines. Down from Home must land mid-buffer (next visual
    // line), where the logical path would clamp to the buffer end.
    let text = "a".repeat(30);
    let mut agent = Agent::new(
        Runtime::new(
            Field {
                edit: TextEdit::multiline().with_text(text),
            },
            Size::new(140.0, 160.0),
        ),
        1.0,
    );
    agent.frame();
    agent.press_key(Key::Tab)?;
    agent.press_key(Key::Home)?;
    agent.press_key(Key::ArrowDown)?;
    let app = agent.target().app();
    assert_eq!(app.edit.text().len(), 30);
    assert!(
        app.edit.cursor() > 0 && app.edit.cursor() < 30,
        "Down lands on the next visual line, not the buffer end: cursor={}",
        app.edit.cursor()
    );
    Ok(())
}

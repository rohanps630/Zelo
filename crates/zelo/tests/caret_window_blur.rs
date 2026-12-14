//! Phase 3(a): window blur hides the caret, so the focused text input
//! must be repainted (PAINT dirty + redraw) or the last painted caret
//! stays on screen in the inactive window.

use zelo::kit::{TextEdit, Theme};
use zelo::prelude::*;

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
}

struct Field {
    edit: TextEdit,
}

impl App for Field {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        col()
            .key("root")
            .w(300.0)
            .h(80.0)
            .child(self.edit.view_auto(&theme, true).key("name"))
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        if cx.focused_key() == Some(NodeKey::path(&["root", "name"])) {
            let outcome = cx.edit_text(&mut self.edit, &e);
            if outcome.changed {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

#[test]
fn window_blur_repaints_focused_text_input_so_caret_disappears() {
    let mut rt = Runtime::new(
        Field {
            edit: TextEdit::single_line(),
        },
        Size::new(300.0, 80.0),
    );
    frame(&mut rt);
    // Focus the text input.
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Tab, Modifiers::NONE),
    });
    frame(&mut rt);
    frame(&mut rt);
    assert!(
        rt.focused_key() == Some(NodeKey::path(&["root", "name"])),
        "text input must hold focus before blur, focused={:?}",
        rt.focused_key()
    );
    assert!(
        !rt.wants_paint_frame(),
        "settled focused field must want no paint frame before blur"
    );

    let _ = rt.handle_app_event(AppEvent::FocusChanged(false));

    assert!(
        rt.wants_paint_frame(),
        "blur hiding a visible caret must mark the focused node PAINT \
         and set needs_redraw so the caret is erased"
    );
    let focused_dirty = rt.arena().focused().is_some_and(|id| {
        rt.arena()
            .get(id)
            .is_some_and(|node| !node.dirty.is_empty())
    });
    assert!(
        focused_dirty,
        "focused text input must be PAINT-dirty after blur hides its caret"
    );
}

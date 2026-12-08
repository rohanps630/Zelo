//! Audit-v4 regression tests: scroll-into-view following and the
//! AccessKit one-reducer rule.

use super::*;
use crate::app::tests::access_click;
use zelo_core::{Modifiers, Rect, Size};
use zelo_kit::ScrollState;

/// App whose view follows Tab focus with the public `Cx` scroll helper.
struct ScrollFocusApp {
    scroll: ScrollState,
}

impl App for ScrollFocusApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let _ = cx.scroll_focused_into_view(&mut self.scroll, Rect::new(0.0, 0.0, 400.0, 200.0));
        let rows = (0..10)
            .map(|index| button(format!("B{index}")).h(40.0))
            .collect::<Vec<_>>();
        // Like `scroll_view_stateful`: layout bounds are screen-space
        // (shifted by -offset), which is what the helper's maths expects.
        col().child(col().children(rows).scroll_offset(-self.scroll.offset()))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn tab(runtime: &mut Runtime<ScrollFocusApp>) {
    let _ = runtime.on_event(PlatformEvent::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::NONE,
        repeat: false,
    });
}

#[test]
fn scroll_focused_into_view_follows_tab_focus_both_ways() {
    let mut runtime = Runtime::new(
        ScrollFocusApp {
            scroll: ScrollState::new(400.0).with_viewport(200.0),
        },
        Size::new(400.0, 200.0),
    );
    runtime.frame(400, 200);
    assert_eq!(runtime.app().scroll.offset(), 0.0, "no focus, no scroll");

    // Focus the first (already visible) row: still no scroll.
    tab(&mut runtime);
    runtime.frame(400, 200);
    assert_eq!(runtime.app().scroll.offset(), 0.0);

    // Tab part-way down (row 7): a first scroll lands it at the fold.
    for _ in 0..7 {
        tab(&mut runtime);
    }
    runtime.frame(400, 200);
    let offset_before = runtime.app().scroll.offset();
    assert!(offset_before > 0.0, "row 7 required a downward scroll");

    // Tab to the last row: from a nonzero offset, the helper must convert
    // screen-space bounds back to content space (bounds + offset) — a sign
    // flip here leaves the offset untouched and fails this assertion.
    for _ in 0..2 {
        tab(&mut runtime);
    }
    let focused_bottom_screen = runtime
        .arena()
        .focused()
        .and_then(|id| runtime.arena().get(id))
        .map_or(0.0, |node| node.bounds.bottom());
    let focused_bottom = focused_bottom_screen + offset_before;
    assert!(
        focused_bottom > 200.0 + offset_before,
        "last row starts below the fold, content bottom at {focused_bottom}"
    );
    runtime.frame(400, 200);
    assert_eq!(
        runtime.app().scroll.offset(),
        focused_bottom - 200.0,
        "offset lands the focused row exactly at the viewport bottom"
    );

    // Tab wraps to the first row, above the fold: scrolls back to the top.
    tab(&mut runtime);
    runtime.frame(400, 200);
    assert_eq!(runtime.app().scroll.offset(), 0.0);
}

/// Counts both reducers so the one-reducer rule is observable per input path.
struct OneReducerPage {
    actions: u32,
    activations: u32,
}

const ONE_REDUCER_SAVE: ActionId = ActionId::new("test.one-reducer.save");

fn at_key(part: &str) -> NodeKey {
    NodeKey::path(&["at-page", part])
}

impl App for OneReducerPage {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().key("at-page").p(8.0).gap(8.0).children([
            button("Save").key("save").action(ONE_REDUCER_SAVE).h(30.0),
            button("Plain").key("plain").h(30.0),
        ])
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::Activate { .. } => {
                self.activations = self.activations.saturating_add(1);
                Update::Rebuild
            }
            _ => Update::None,
        }
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        if action == ONE_REDUCER_SAVE {
            self.actions = self.actions.saturating_add(1);
            return Update::Rebuild;
        }
        Update::None
    }
}

/// The AccessKit route obeys the same one-reducer rule as pointer/keyboard:
/// `.action(..)` nodes reach `on_action` only, plain nodes `Activate` only.
#[test]
fn accesskit_activation_never_double_dispatches() {
    let mut runtime = Runtime::new(
        OneReducerPage {
            actions: 0,
            activations: 0,
        },
        Size::new(200.0, 120.0),
    );
    runtime.frame(200, 120);
    assert!(access_click(&mut runtime, at_key("save")));
    assert_eq!(runtime.app().actions, 1);
    assert_eq!(runtime.app().activations, 0);
    assert!(access_click(&mut runtime, at_key("plain")));
    assert_eq!(runtime.app().actions, 1);
    assert_eq!(runtime.app().activations, 1);
}

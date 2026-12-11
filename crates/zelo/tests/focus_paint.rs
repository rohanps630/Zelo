//! Programmatic focus must repaint the old and new rings (V6-6):
//! `Cx::focus_node` from a keymap action used to move focus without
//! dirtying either node, so the frame reported an empty dirty set and
//! the old ring stayed painted while the new one never drew.

use zelo::prelude::*;
use zelo_core::DirtyFlags;

const FOCUS_BETA: ActionId = ActionId::new("focus_paint.beta");
const CLEAR_FOCUS: ActionId = ActionId::new("focus_paint.clear");

struct TwoButtons;

impl App for TwoButtons {
    fn init(&mut self, cx: &mut Cx<'_>) {
        cx.keymap
            .bind(None, KeyChord::primary(Key::Character('b')), FOCUS_BETA);
        cx.keymap
            .bind(None, KeyChord::primary(Key::Character('c')), CLEAR_FOCUS);
    }

    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().key("root").w(300.0).h(120.0).children([
            El::button("Alpha").key("a").w(120.0).h(32.0),
            El::button("Beta").key("b").w(120.0).h(32.0),
        ])
    }

    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }

    fn on_action(&mut self, action: ActionId, cx: &mut Cx<'_>) -> Update {
        if action == FOCUS_BETA {
            let beta = cx
                .arena
                .iter()
                .find(|(_, node)| node.visible && node.label.as_deref() == Some("Beta"))
                .map(|(id, _)| id);
            cx.focus_node(beta);
            return Update::Rebuild;
        }
        if action == CLEAR_FOCUS {
            cx.focus_node(None);
            return Update::Rebuild;
        }
        Update::None
    }
}

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
}

/// Frames until the pipeline reports a fully idle frame.
fn settle<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    for _ in 0..8 {
        frame(rt);
        if rt.last_dirty().is_empty() {
            return;
        }
    }
    assert!(rt.last_dirty().is_empty(), "frame never settled to idle");
}

fn node_by_label<A: App, R: RenderBackend>(rt: &Runtime<A, R>, label: &str) -> Option<NodeId> {
    rt.arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .map(|(id, _)| id)
}

fn key_down<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>, chord: KeyChord) {
    let _ = rt.handle_app_event(AppEvent::KeyDown { key: chord });
}

#[test]
fn action_focus_repaints_both_rings_and_clearing_repaints_the_old_one() {
    let mut rt = Runtime::new(TwoButtons, Size::new(300.0, 120.0));
    frame(&mut rt);
    settle(&mut rt);

    // Focus Alpha through ordinary Tab traversal first.
    key_down(&mut rt, KeyChord::new(Key::Tab));
    frame(&mut rt);
    assert_eq!(rt.focused_label().as_deref(), Some("Alpha"));
    settle(&mut rt);

    let Some(alpha) = node_by_label(&rt, "Alpha") else {
        assert!(false, "Alpha button must be mounted");
        return;
    };
    let Some(beta) = node_by_label(&rt, "Beta") else {
        assert!(false, "Beta button must be mounted");
        return;
    };
    assert_eq!(
        rt.arena().get(alpha).map(|node| node.dirty),
        Some(DirtyFlags::NONE),
        "settled Alpha carries no pending dirt"
    );

    // The keymap action moves focus programmatically and rebuilds.
    key_down(&mut rt, KeyChord::primary(Key::Character('b')));
    assert_eq!(
        rt.arena().get(beta).map(|node| node.dirty),
        Some(DirtyFlags::PAINT),
        "the new focus target must be marked PAINT so its ring draws"
    );
    assert_eq!(
        rt.arena().get(alpha).map(|node| node.dirty),
        Some(DirtyFlags::PAINT),
        "the old focus holder must be marked PAINT so its ring erases"
    );
    frame(&mut rt);
    assert_eq!(rt.focused_label().as_deref(), Some("Beta"));
    assert!(
        !rt.last_dirty().is_empty(),
        "the focus-move frame must repaint the rings"
    );
    settle(&mut rt);

    // Clearing focus programmatically repaints the old holder too.
    key_down(&mut rt, KeyChord::primary(Key::Character('c')));
    assert_eq!(
        rt.arena().get(beta).map(|node| node.dirty),
        Some(DirtyFlags::PAINT),
        "clearing focus must mark the old holder PAINT"
    );
    frame(&mut rt);
    assert_eq!(rt.focused_label(), None);
    assert!(
        !rt.last_dirty().is_empty(),
        "the focus-clear frame must repaint the erased ring"
    );
}

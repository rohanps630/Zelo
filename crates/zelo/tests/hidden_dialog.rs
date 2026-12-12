//! Invisible ancestors must not contribute focus or dismiss scopes
//! (V6-7): a `Dialog` under a `visible(false)` wrapper used to trap Tab
//! with no stops and swallow Escape, although every stop collector and
//! the AccessKit tree already skip invisible subtrees.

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

fn key<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>, key: Key) {
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(key, Modifiers::NONE),
    });
    frame(rt);
}

fn tab<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    key(rt, Key::Tab);
}

/// Scoped key of the parent of the node labelled `label`.
fn parent_key<A: App, R: RenderBackend>(rt: &Runtime<A, R>, label: &str) -> Option<NodeKey> {
    rt.arena()
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some(label))
        .and_then(|(_, node)| node.parent)
        .and_then(|id| rt.arena().get(id))
        .and_then(|node| node.key)
}

// ---------- (a) a dialog under an invisible wrapper owns nothing ----------

struct HiddenWrappedDialog {
    dismissed: Vec<Option<NodeKey>>,
}

impl App for HiddenWrappedDialog {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let hidden = El::new()
            .role(SemanticRole::Dialog)
            .key("hidden")
            .child(El::button("HiddenBtn").key("hidden-btn").w(120.0).h(32.0));
        col().w(400.0).h(400.0).children([
            El::new().key("wrapper").visible(false).child(hidden),
            El::button("Visible").key("vis").w(120.0).h(32.0),
        ])
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Dismiss { key, .. } = e {
            self.dismissed.push(key);
            return Update::Rebuild;
        }
        Update::None
    }
}

#[test]
fn hidden_dialog_tab_reaches_the_visible_button_and_escape_is_not_swallowed() {
    let mut rt = Runtime::new(
        HiddenWrappedDialog { dismissed: vec![] },
        Size::new(400.0, 400.0),
    );
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(
        rt.focused_label(),
        Some("Visible".to_owned()),
        "Tab must focus the visible button, not trap in the hidden dialog"
    );
    tab(&mut rt);
    assert_eq!(
        rt.focused_label(),
        Some("Visible".to_owned()),
        "the visible button is the only stop"
    );
    key(&mut rt, Key::Escape);
    assert!(
        rt.app().dismissed.is_empty(),
        "a hidden dialog must not swallow Escape as a Dismiss, got {:?}",
        rt.app().dismissed
    );
}

// ---------- (b) visible nested dialogs still pick the topmost ----------

struct NestedVisibleDialogs;

impl App for NestedVisibleDialogs {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(400.0).h(400.0).children([
            El::button("Page").key("page").w(120.0).h(32.0),
            El::new().role(SemanticRole::Dialog).key("outer").children([
                El::button("OuterBtn").key("ob").w(120.0).h(32.0),
                El::new()
                    .role(SemanticRole::Dialog)
                    .key("inner")
                    .child(El::button("InnerBtn").key("ib").w(120.0).h(32.0)),
            ]),
        ])
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn visible_nested_dialogs_still_pick_the_topmost() {
    let mut rt = Runtime::new(NestedVisibleDialogs, Size::new(400.0, 400.0));
    frame(&mut rt);
    for _ in 0..3 {
        tab(&mut rt);
        assert_eq!(
            rt.focused_label(),
            Some("InnerBtn".to_owned()),
            "Tab must trap in the topmost visible dialog"
        );
    }
}

// ---------- (c) a hidden dialog does not steal Escape from a menu ----------

struct HiddenDialogWithMenu {
    dismissed: Vec<Option<NodeKey>>,
}

impl App for HiddenDialogWithMenu {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let hidden = El::new()
            .role(SemanticRole::Dialog)
            .key("hidden")
            .child(El::button("HiddenBtn").key("hidden-btn").w(120.0).h(32.0));
        // The hidden wrapper comes last in preorder: an invisible-blind
        // walk would report the hidden dialog as the topmost scope.
        col().w(400.0).h(400.0).children([
            El::new()
                .role(SemanticRole::Menu)
                .key("menu")
                .child(El::button("MenuBtn").key("menu-btn").w(120.0).h(32.0)),
            El::new().key("wrapper").visible(false).child(hidden),
        ])
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Dismiss { key, .. } = e {
            self.dismissed.push(key);
            return Update::Rebuild;
        }
        Update::None
    }
}

#[test]
fn hidden_dialog_does_not_swallow_escape_from_the_visible_menu() {
    let mut rt = Runtime::new(
        HiddenDialogWithMenu { dismissed: vec![] },
        Size::new(400.0, 400.0),
    );
    frame(&mut rt);
    key(&mut rt, Key::Escape);
    assert_eq!(
        rt.app().dismissed.len(),
        1,
        "Escape must dismiss exactly one scope"
    );
    assert_eq!(
        rt.app().dismissed[0],
        parent_key(&rt, "MenuBtn"),
        "Escape must dismiss the visible menu"
    );
    assert_ne!(
        rt.app().dismissed[0],
        parent_key(&rt, "HiddenBtn"),
        "the hidden dialog must not own the dismiss scope"
    );
}

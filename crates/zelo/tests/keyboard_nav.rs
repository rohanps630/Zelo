//! Role-driven keyboard navigation journeys (T28): radio groups, tab
//! strips, menus, list typeahead, trees, tables, and Escape dismiss.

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

// ---------- Radio group ----------

struct RadioApp {
    selected: usize,
}

impl App for RadioApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let labels = ["Alpha", "Beta", "Gamma"];
        let mut group = El::new().role(SemanticRole::RadioGroup).key("radios");
        for (index, label) in labels.iter().enumerate() {
            group = group.child(
                El::new()
                    .role(SemanticRole::Radio)
                    .key(*label)
                    .label(*label)
                    .focusable(true)
                    .checked(index == self.selected)
                    .w(100.0)
                    .h(20.0),
            );
        }
        col()
            .w(300.0)
            .h(200.0)
            .children([group, El::button("After").key("after")])
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Step { label, .. } = e
            && let Some(label) = label
        {
            self.selected = ["Alpha", "Beta", "Gamma"]
                .iter()
                .position(|l| *l == label.as_str())
                .unwrap_or(self.selected);
            return Update::Rebuild;
        }
        Update::None
    }
}

#[test]
fn radio_arrows_move_focus_and_selection() {
    let mut rt = Runtime::new(RadioApp { selected: 0 }, Size::new(300.0, 200.0));
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("Alpha".to_owned()));
    key(&mut rt, Key::ArrowDown);
    assert_eq!(rt.focused_label(), Some("Beta".to_owned()));
    assert_eq!(rt.app().selected, 1, "selection follows focus");
    key(&mut rt, Key::ArrowUp);
    assert_eq!(rt.focused_label(), Some("Alpha".to_owned()));
    assert_eq!(rt.app().selected, 0);
    // Home/End jump within the group.
    key(&mut rt, Key::End);
    assert_eq!(rt.focused_label(), Some("Gamma".to_owned()));
    key(&mut rt, Key::Home);
    assert_eq!(rt.focused_label(), Some("Alpha".to_owned()));
    // One Tab leaves the whole group.
    tab(&mut rt);
    assert_eq!(
        rt.focused_label(),
        Some("After".to_owned()),
        "roving: Tab skips remaining radios"
    );
}

// ---------- Tab strip ----------

struct TabsApp {
    active: usize,
}

impl App for TabsApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let labels = ["One", "Two", "Three"];
        let mut strip = El::new().key("strip");
        for (index, label) in labels.iter().enumerate() {
            strip = strip.child(
                El::new()
                    .role(SemanticRole::Tab)
                    .key(*label)
                    .label(*label)
                    .focusable(true)
                    .checked(index == self.active)
                    .w(80.0)
                    .h(20.0),
            );
        }
        col()
            .w(300.0)
            .h(120.0)
            .children([strip, El::button("Next").key("next")])
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Step { label, .. } = e
            && let Some(label) = label
        {
            self.active = ["One", "Two", "Three"]
                .iter()
                .position(|l| *l == label.as_str())
                .unwrap_or(self.active);
            return Update::Rebuild;
        }
        Update::None
    }
}

#[test]
fn tab_strip_roving_one_tab_stop_and_arrows_select() {
    let mut rt = Runtime::new(TabsApp { active: 0 }, Size::new(300.0, 120.0));
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("One".to_owned()));
    key(&mut rt, Key::ArrowRight);
    assert_eq!(rt.focused_label(), Some("Two".to_owned()));
    assert_eq!(rt.app().active, 1);
    tab(&mut rt);
    assert_eq!(
        rt.focused_label(),
        Some("Next".to_owned()),
        "Tab leaves the strip in one press (roving)"
    );
}

// ---------- Menu ----------

struct MenuApp {
    activated: Vec<String>,
    dismissed: usize,
}

impl App for MenuApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut menu = El::new().role(SemanticRole::Menu).key("menu");
        for label in ["New", "Open", "Save"] {
            menu = menu.child(
                El::new()
                    .role(SemanticRole::MenuItem)
                    .key(label)
                    .label(label)
                    .focusable(true)
                    .w(100.0)
                    .h(20.0),
            );
        }
        col()
            .w(300.0)
            .h(200.0)
            .children([menu, El::button("Below").key("below")])
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        match e {
            AppEvent::Activate { label, .. } => {
                if let Some(label) = label {
                    self.activated.push(label);
                }
                Update::Rebuild
            }
            AppEvent::Dismiss { .. } => {
                self.dismissed += 1;
                Update::Rebuild
            }
            _ => Update::None,
        }
    }
}

#[test]
fn menu_arrows_enter_and_escape_dismiss() {
    let mut rt = Runtime::new(
        MenuApp {
            activated: vec![],
            dismissed: 0,
        },
        Size::new(300.0, 200.0),
    );
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("New".to_owned()));
    key(&mut rt, Key::ArrowDown);
    assert_eq!(rt.focused_label(), Some("Open".to_owned()));
    key(&mut rt, Key::Enter);
    assert_eq!(rt.app().activated, vec!["Open".to_owned()]);
    key(&mut rt, Key::Escape);
    assert_eq!(rt.app().dismissed, 1, "Escape dismisses the menu scope");
    // Tab leaves the menu group in one press from its active member.
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("Below".to_owned()));
}

// ---------- List typeahead ----------

struct ListApp;

impl App for ListApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut list = El::new().role(SemanticRole::List).key("list");
        for label in ["Apple", "Banana", "Cherry", "Date"] {
            list = list.child(
                El::new()
                    .role(SemanticRole::ListItem)
                    .key(label)
                    .label(label)
                    .focusable(true)
                    .w(120.0)
                    .h(20.0),
            );
        }
        col().w(300.0).h(200.0).child(list)
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn list_typeahead_and_arrows() {
    let mut rt = Runtime::new(ListApp, Size::new(300.0, 200.0));
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("Apple".to_owned()));
    // Typeahead: 'c' jumps to Cherry.
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Character('c'), Modifiers::NONE),
    });
    frame(&mut rt);
    assert_eq!(rt.focused_label(), Some("Cherry".to_owned()));
    key(&mut rt, Key::ArrowDown);
    assert_eq!(rt.focused_label(), Some("Date".to_owned()));
    key(&mut rt, Key::Home);
    assert_eq!(rt.focused_label(), Some("Apple".to_owned()));
}

// ---------- Tree ----------

struct TreeApp {
    expanded: bool,
    activations: Vec<String>,
}

impl App for TreeApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut outer = El::new()
            .role(SemanticRole::TreeItem)
            .key("outer")
            .label("Outer")
            .focusable(true)
            .expanded(self.expanded)
            .w(150.0)
            .h(20.0);
        if self.expanded {
            outer = outer.child(
                El::new()
                    .role(SemanticRole::TreeItem)
                    .key("inner")
                    .label("Inner")
                    .focusable(true)
                    .w(150.0)
                    .h(20.0),
            );
        }
        col().w(300.0).h(200.0).child(outer)
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Activate { label, .. } = e {
            if let Some(label) = label {
                self.activations.push(label);
            }
            self.expanded = !self.expanded;
            return Update::Rebuild;
        }
        Update::None
    }
}

#[test]
fn tree_right_expands_left_collapses() {
    let mut rt = Runtime::new(
        TreeApp {
            expanded: false,
            activations: vec![],
        },
        Size::new(300.0, 200.0),
    );
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("Outer".to_owned()));
    key(&mut rt, Key::ArrowRight);
    assert!(
        rt.app().expanded,
        "Right on collapsed item expands via Activate"
    );
    assert_eq!(rt.app().activations, vec!["Outer".to_owned()]);
    // Now expanded: Down reaches the inner item, Left collapses back up.
    frame(&mut rt);
    key(&mut rt, Key::ArrowDown);
    assert_eq!(rt.focused_label(), Some("Inner".to_owned()));
    key(&mut rt, Key::ArrowLeft);
    assert!(
        rt.app().expanded,
        "Left on a leaf item does not collapse the parent"
    );
    assert_eq!(
        rt.focused_label(),
        Some("Outer".to_owned()),
        "Left on the leaf returns focus to the parent item"
    );
    key(&mut rt, Key::ArrowLeft);
    assert!(!rt.app().expanded, "Left on expanded item collapses it");
}

// ---------- Table rows ----------

struct TableApp;

impl App for TableApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut table = El::new().role(SemanticRole::Table).key("table");
        for label in ["Row one", "Row two", "Row three"] {
            table = table.child(
                El::new()
                    .role(SemanticRole::TableRow)
                    .key(label)
                    .label(label)
                    .focusable(true)
                    .checked(label == "Row one")
                    .w(150.0)
                    .h(20.0),
            );
        }
        col().w(300.0).h(200.0).child(table)
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn table_rows_move_with_arrows() {
    let mut rt = Runtime::new(TableApp, Size::new(300.0, 200.0));
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("Row one".to_owned()));
    key(&mut rt, Key::ArrowDown);
    assert_eq!(rt.focused_label(), Some("Row two".to_owned()));
    key(&mut rt, Key::End);
    assert_eq!(rt.focused_label(), Some("Row three".to_owned()));
}

// ---------- Escape dismisses only the topmost scope ----------

struct TwoDialogs {
    dismissed_keys: Vec<Option<NodeKey>>,
}

impl App for TwoDialogs {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(400.0).h(400.0).children([
            El::new()
                .role(SemanticRole::Dialog)
                .key("outer")
                .child(El::button("OuterBtn").key("ob")),
            El::new()
                .role(SemanticRole::Dialog)
                .key("inner")
                .child(El::button("InnerBtn").key("ib")),
        ])
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Dismiss { key, .. } = e {
            self.dismissed_keys.push(key);
            return Update::Rebuild;
        }
        Update::None
    }
}

#[test]
fn escape_dismisses_only_the_topmost_scope() {
    let mut rt = Runtime::new(
        TwoDialogs {
            dismissed_keys: vec![],
        },
        Size::new(400.0, 400.0),
    );
    frame(&mut rt);
    key(&mut rt, Key::Escape);
    assert_eq!(rt.app().dismissed_keys.len(), 1, "one Dismiss per Escape");
    // The dismissed key is the inner (topmost) dialog's scoped key: the
    // parent of the InnerBtn node.
    let inner_btn_parent = rt
        .arena()
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some("InnerBtn"))
        .and_then(|(_, n)| n.parent)
        .and_then(|id| rt.arena().get(id))
        .and_then(|n| n.key);
    assert_eq!(
        rt.app().dismissed_keys[0],
        inner_btn_parent,
        "Escape must dismiss the topmost (inner) dialog only"
    );
}

// ---------- Popover does not trap (T28g) ----------

struct PopoverApp;

impl App for PopoverApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(300.0).h(200.0).children([
            El::button("Before").key("before"),
            El::new()
                .role(SemanticRole::Popover)
                .key("pop")
                .child(El::button("PopBtn").key("pop-btn")),
            El::button("After").key("after"),
        ])
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn popover_does_not_trap_tab() {
    let mut rt = Runtime::new(PopoverApp, Size::new(300.0, 200.0));
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("Before".to_owned()));
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("PopBtn".to_owned()));
    tab(&mut rt);
    assert_eq!(
        rt.focused_label(),
        Some("After".to_owned()),
        "a popover must not trap Tab like a dialog"
    );
}

// ---------- Popover dismisses on Escape without trapping (V6-23) ----------

struct PopoverDismissApp {
    dismissed: Vec<Option<NodeKey>>,
}

impl App for PopoverDismissApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(300.0).h(200.0).children([
            El::button("Before").key("before"),
            El::new()
                .role(SemanticRole::Popover)
                .key("pop")
                .child(El::button("PopBtn").key("pop-btn")),
            El::button("After").key("after"),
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
fn popover_escape_dismisses_without_trapping_tab() {
    let mut rt = Runtime::new(
        PopoverDismissApp { dismissed: vec![] },
        Size::new(300.0, 200.0),
    );
    frame(&mut rt);
    key(&mut rt, Key::Escape);
    assert_eq!(
        rt.app().dismissed.len(),
        1,
        "Escape inside a popover must emit one Dismiss"
    );
    // The dismissed scope is the popover (the PopBtn node's parent).
    let popover_key = rt
        .arena()
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some("PopBtn"))
        .and_then(|(_, n)| n.parent)
        .and_then(|id| rt.arena().get(id))
        .and_then(|n| n.key);
    assert_eq!(rt.app().dismissed[0], popover_key);
    // Tab still leaves the popover: it is dismissible, not modal.
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("Before".to_owned()));
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("PopBtn".to_owned()));
    tab(&mut rt);
    assert_eq!(
        rt.focused_label(),
        Some("After".to_owned()),
        "a popover must not trap Tab like a dialog"
    );
}

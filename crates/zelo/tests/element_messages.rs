//! D1/D2: typed element messages (`El::on_press`) delivered through
//! `App::on_message`, with the automatic single rebuild that makes a forgotten
//! `Update::Rebuild` impossible for element-originated messages.

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo::prelude::*;

fn frame<A: App>(rt: &mut Runtime<A>) {
    let size = rt.viewport();
    let scale = rt.scale_factor();
    rt.frame_with_dt(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
        1.0 / 60.0,
    );
}

fn key(rt: &mut Runtime<impl App>, key: Key) {
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(key, Modifiers::NONE),
    });
    frame(rt);
}

fn center<A: App>(rt: &Runtime<A>, label: &str) -> Point {
    rt.arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .map(|(_, node)| {
            Point::new(
                node.bounds.x + node.bounds.width / 2.0,
                node.bounds.y + node.bounds.height / 2.0,
            )
        })
        .unwrap_or_default()
}

fn click<A: App>(rt: &mut Runtime<A>, label: &str) {
    let position = center(rt, label);
    let _ = rt.handle_app_event(AppEvent::PointerMoved(position));
    frame(rt);
    let _ = rt.handle_app_event(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position,
    });
    let _ = rt.handle_app_event(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position,
    });
    frame(rt);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Bump,
    Delete(u64),
}

struct ClickApp {
    clicks: u32,
    deliveries: u32,
    view_calls: u32,
    handler: Update,
}

impl ClickApp {
    fn new(handler: Update) -> Self {
        Self {
            clicks: 0,
            deliveries: 0,
            view_calls: 0,
            handler,
        }
    }
}

impl App for ClickApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        self.view_calls += 1;
        col().key("root").p(8.0).gap(8.0).children([
            text(format!("Clicks: {}", self.clicks)).font_size(14.0),
            button("Bump").on_press(Msg::Bump),
        ])
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Msg>() == Some(&Msg::Bump) {
            self.deliveries += 1;
            self.clicks += 1;
        }
        self.handler
    }
}

#[test]
fn a_pointer_click_delivers_exactly_once_with_the_payload() {
    let mut rt = Runtime::new(ClickApp::new(Update::None), Size::new(240.0, 160.0));
    frame(&mut rt);
    click(&mut rt, "Bump");

    assert_eq!(rt.app().deliveries, 1, "one delivery per activation");
    assert_eq!(rt.app().clicks, 1);
    assert_eq!(rt.app().handler, Update::None);
}

#[test]
fn a_message_rebuilds_even_when_the_handler_returns_none() {
    let mut rt = Runtime::new(ClickApp::new(Update::None), Size::new(240.0, 160.0));
    frame(&mut rt);
    click(&mut rt, "Bump");

    assert!(
        rt.arena()
            .iter()
            .any(|(_, node)| node.text.as_deref() == Some("Clicks: 1")),
        "D2: the view was rebuilt although the handler returned Update::None"
    );
}

#[test]
fn a_handler_returning_rebuild_rebuilds_exactly_once() {
    let mut rt = Runtime::new(ClickApp::new(Update::Rebuild), Size::new(240.0, 160.0));
    frame(&mut rt);
    // Pre-hover so the click itself changes no read interaction state.
    let position = center(&rt, "Bump");
    let _ = rt.handle_app_event(AppEvent::PointerMoved(position));
    frame(&mut rt);

    let before = rt.app().view_calls;
    let _ = rt.handle_app_event(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position,
    });
    let _ = rt.handle_app_event(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position,
    });
    frame(&mut rt);
    frame(&mut rt);

    assert_eq!(
        rt.app().view_calls - before,
        1,
        "the returned Rebuild and the forced one collapse into a single rebuild"
    );
}

struct KeysApp {
    deliveries: u32,
}

impl App for KeysApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        // Deliberately unkeyed: a message must deliver before the key match.
        col()
            .key("root")
            .p(8.0)
            .children([button("Activate").on_press(Msg::Bump)])
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Msg>() == Some(&Msg::Bump) {
            self.deliveries += 1;
        }
        Update::None
    }
}

#[test]
fn enter_and_space_each_deliver_once_and_repeat_never_delivers() {
    let mut rt = Runtime::new(KeysApp { deliveries: 0 }, Size::new(240.0, 160.0));
    frame(&mut rt);
    key(&mut rt, Key::Tab);
    assert!(
        rt.arena()
            .focused()
            .and_then(|focused| rt.arena().get(focused))
            .is_some_and(|node| node.label.as_deref() == Some("Activate")),
        "Tab reaches the message-only control"
    );

    key(&mut rt, Key::Enter);
    assert_eq!(rt.app().deliveries, 1);

    key(&mut rt, Key::Space);
    assert_eq!(rt.app().deliveries, 2);

    let _ = rt.handle_app_event(AppEvent::KeyRepeat {
        key: KeyChord::with_modifiers(Key::Enter, Modifiers::NONE),
    });
    frame(&mut rt);
    assert_eq!(rt.app().deliveries, 2, "a held key never activates");
}

struct GuardedApp {
    deliveries: u32,
}

impl App for GuardedApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().key("root").p(8.0).gap(8.0).children([
            button("Disabled")
                .key("disabled")
                .disabled(true)
                .on_press(Msg::Bump),
            button("Hidden")
                .key("hidden")
                .visible(false)
                .on_press(Msg::Bump),
        ])
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Msg>() == Some(&Msg::Bump) {
            self.deliveries += 1;
        }
        Update::None
    }
}

#[test]
fn disabled_and_invisible_controls_never_deliver() {
    let mut rt = Runtime::new(GuardedApp { deliveries: 0 }, Size::new(240.0, 160.0));
    frame(&mut rt);

    click(&mut rt, "Disabled");
    assert_eq!(rt.app().deliveries, 0, "a disabled control never activates");

    // The invisible control is not hittable and not focusable, so neither the
    // pointer nor Tab can reach it.
    click(&mut rt, "Hidden");
    key(&mut rt, Key::Tab);
    key(&mut rt, Key::Enter);
    assert_eq!(
        rt.app().deliveries,
        0,
        "an invisible control never activates"
    );
}

struct WorkerApp {
    deliveries: u32,
    view_calls: u32,
}

impl App for WorkerApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        self.view_calls += 1;
        col()
            .key("root")
            .p(8.0)
            .children([text("worker").font_size(14.0)])
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Msg>() == Some(&Msg::Bump) {
            self.deliveries += 1;
        }
        // Explicit semantics for worker messages: None means "no rebuild".
        Update::None
    }
}

#[test]
fn a_worker_message_returning_none_does_not_rebuild() {
    let mut rt = Runtime::new(
        WorkerApp {
            deliveries: 0,
            view_calls: 0,
        },
        Size::new(240.0, 160.0),
    );
    frame(&mut rt);
    let before = rt.app().view_calls;

    rt.wakeup_sender().send(Msg::Bump);
    frame(&mut rt);

    assert_eq!(rt.app().deliveries, 1, "the worker message was handled");
    assert_eq!(
        rt.app().view_calls,
        before,
        "only element-originated messages force a rebuild"
    );
}

struct RowsApp {
    rows: Vec<u64>,
    deleted: Vec<u64>,
}

impl App for RowsApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut list = col().key("root").p(4.0).gap(2.0);
        for id in &self.rows {
            list = list.child(
                button(format!("Row {id}"))
                    .key(*id)
                    .on_press(Msg::Delete(*id)),
            );
        }
        list
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if let Some(Msg::Delete(id)) = message.downcast_ref::<Msg>() {
            self.deleted.push(*id);
            self.rows.retain(|row| row != id);
        }
        Update::None
    }
}

#[test]
fn a_hundred_keyed_rows_delete_only_the_clicked_row() {
    let rows: Vec<u64> = (0..100).collect();
    let mut rt = Runtime::new(
        RowsApp {
            rows,
            deleted: Vec::new(),
        },
        Size::new(320.0, 400.0),
    );
    frame(&mut rt);
    click(&mut rt, "Row 37");

    assert_eq!(rt.app().deleted, vec![37], "only row 37 was deleted");
    assert_eq!(rt.app().rows.len(), 99);
    assert!(!rt.app().rows.contains(&37));
    for id in [0, 36, 38, 99] {
        assert!(rt.app().rows.contains(&id), "row {id} survived");
    }

    // Focus never points at a removed node.
    if let Some(focused) = rt.arena().focused() {
        assert!(
            rt.arena().get(focused).is_some(),
            "focus was cleaned up with the removed subtree"
        );
        assert_ne!(
            rt.arena().get(focused).and_then(|node| node.label.clone()),
            Some("Row 37".to_owned())
        );
    }
}

const CONFLICT: ActionId = ActionId::new("test.conflict");

struct ConflictApp {
    messages: u32,
    actions: u32,
}

impl App for ConflictApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().key("root").p(8.0).children([button("Both")
            .key("both")
            .action(CONFLICT)
            .on_press(Msg::Bump)])
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        if action == CONFLICT {
            self.actions += 1;
        }
        Update::None
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Msg>() == Some(&Msg::Bump) {
            self.messages += 1;
        }
        Update::None
    }
}

#[test]
fn action_plus_message_delivers_the_message_and_reports_the_conflict_once() {
    let mut rt = Runtime::new(
        ConflictApp {
            messages: 0,
            actions: 0,
        },
        Size::new(240.0, 160.0),
    );
    frame(&mut rt);

    let position = center(&rt, "Both");
    let _ = rt.handle_app_event(AppEvent::PointerMoved(position));
    frame(&mut rt);
    let _ = rt.handle_app_event(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position,
    });
    let _ = rt.handle_app_event(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position,
    });

    assert_eq!(rt.app().messages, 1, "the message wins");
    assert_eq!(rt.app().actions, 0, "the typed action is ignored");
    assert_eq!(
        rt.last_error_code(),
        Some(ErrorCode::ActionMessageConflict),
        "ZELO-015 is reported before the frame reset"
    );
    let reports = rt
        .diagnostics()
        .iter()
        .filter(|entry| entry.code == "ZELO-015")
        .count();
    assert_eq!(reports, 1, "reported once through note_once");

    frame(&mut rt);
    // The next frame clears the list like last_error; a second activation in
    // the same frame would dedupe, so the count stays one per frame.
    assert_eq!(
        rt.diagnostics()
            .iter()
            .filter(|entry| entry.code == "ZELO-015")
            .count(),
        0
    );
}

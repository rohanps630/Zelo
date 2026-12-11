//! Interaction matrix (Phase 2, Workstream B): cases the older suites did
//! not already cover — modal-stack focus restore, programmatic focus from
//! every entry point, disabled pass-through, pointer-button routing, press
//! cancellation, Shift+Tab scope wrapping, and key-repeat editing and IME
//! routing. The virtualized-list group (focus under removal/reorder by
//! index key) lives in `identity.rs`, where key-identity is the subject.
//! Tab/roving/typeahead/Step basics live in `keyboard_nav.rs`; hover and
//! activation basics in `app/tests` and `audit_core_runtime`.

use zelo::platform::PointerButton;
use zelo::prelude::*;
use zelo_harness::{AccessActionKind, Agent, HarnessError};

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
}

fn settle<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    for _ in 0..8 {
        frame(rt);
        if rt.last_dirty().is_empty() {
            return;
        }
    }
    assert!(rt.last_dirty().is_empty(), "frame never settled to idle");
}

fn key<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>, chord: KeyChord) {
    let _ = rt.handle_app_event(AppEvent::KeyDown { key: chord });
    frame(rt);
}

fn tab<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    key(rt, KeyChord::new(Key::Tab));
}

fn shift_tab<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    key(rt, KeyChord::with_modifiers(Key::Tab, Modifiers::SHIFT));
}

fn text_event<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>, text: &str) {
    let _ = rt.handle_app_event(AppEvent::Text(text.to_owned()));
    frame(rt);
}

// ---------- 1. Modal stack: trap, topmost-only dismiss, focus restore ----------

struct ModalStack {
    overlays: OverlayHost,
    outer: bool,
    inner: bool,
    dismissed: Vec<Option<NodeKey>>,
}

fn dialog(key: &str, buttons: [(&str, &str); 2]) -> El {
    let mut el = El::new().role(SemanticRole::Dialog).key(key);
    for (label, btn_key) in buttons {
        el = el.child(El::button(label).key(btn_key).w(140.0).h(32.0));
    }
    el
}

impl App for ModalStack {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut children = vec![
            El::button("Open outer")
                .key("page-trigger")
                .w(140.0)
                .h(32.0),
        ];
        if self.outer {
            children.push(dialog(
                "outer",
                [("Open inner", "inner-trigger"), ("OuterOnly", "outer-only")],
            ));
        }
        if self.inner {
            children.push(dialog("inner", [("InnerA", "ia"), ("InnerB", "ib")]));
        }
        col().key("root").w(400.0).h(400.0).children(children)
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        match e {
            AppEvent::Activate { key, label, .. } if label.as_deref() == Some("Open outer") => {
                self.overlays.open_dialog_for(key);
                self.outer = true;
                Update::Rebuild
            }
            AppEvent::Activate { key, label, .. } if label.as_deref() == Some("Open inner") => {
                self.overlays.open_dialog_for(key);
                self.inner = true;
                Update::Rebuild
            }
            AppEvent::Dismiss { key, .. } => {
                self.dismissed.push(key);
                if self.overlays.handle_escape_restoring(&mut *cx.arena) {
                    if self.inner {
                        self.inner = false;
                    } else {
                        self.outer = false;
                    }
                    return Update::Rebuild;
                }
                Update::None
            }
            _ => Update::None,
        }
    }
}

#[test]
fn modal_stack_traps_tab_dismisses_only_topmost_and_restores_focus() {
    let app = ModalStack {
        overlays: OverlayHost::new(),
        outer: false,
        inner: false,
        dismissed: vec![],
    };
    let mut rt = Runtime::new(app, Size::new(400.0, 400.0));
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label().as_deref(), Some("Open outer"));
    key(&mut rt, KeyChord::new(Key::Enter));
    assert!(rt.app().outer, "outer dialog opens from the trigger");
    tab(&mut rt);
    assert_eq!(rt.focused_label().as_deref(), Some("Open inner"));
    key(&mut rt, KeyChord::new(Key::Enter));
    assert!(rt.app().inner, "inner dialog opens from its trigger");
    // Tab traps in the topmost dialog; Shift+Tab wraps the other way.
    for expected in ["InnerA", "InnerB", "InnerA"] {
        tab(&mut rt);
        assert_eq!(rt.focused_label().as_deref(), Some(expected));
    }
    shift_tab(&mut rt);
    assert_eq!(
        rt.focused_label().as_deref(),
        Some("InnerB"),
        "Shift+Tab wraps inside the scope"
    );
    // Escape dismisses only the inner dialog and restores its trigger.
    key(&mut rt, KeyChord::new(Key::Escape));
    assert_eq!(rt.app().dismissed.len(), 1);
    assert!(!rt.app().inner && rt.app().outer, "only the topmost closes");
    assert_eq!(
        rt.focused_label().as_deref(),
        Some("Open inner"),
        "focus restores to the inner trigger"
    );
    // Escape again dismisses the outer dialog and restores the page trigger.
    key(&mut rt, KeyChord::new(Key::Escape));
    assert_eq!(rt.app().dismissed.len(), 2);
    assert!(!rt.app().outer, "the outer dialog closes second");
    assert_eq!(rt.focused_label().as_deref(), Some("Open outer"));
}

// ---------- 2. Programmatic focus from every entry point ----------

const FOCUS_BETA: ActionId = ActionId::new("matrix.focus_beta");

struct ProgFocus {
    focus_on_tick: bool,
}

fn focus_beta(cx: &mut Cx<'_>) {
    let beta = cx
        .arena
        .iter()
        .find(|(_, n)| n.visible && n.label.as_deref() == Some("Beta"))
        .map(|(id, _)| id);
    cx.focus_node(beta);
}

impl App for ProgFocus {
    fn init(&mut self, cx: &mut Cx<'_>) {
        cx.keymap
            .bind(None, KeyChord::primary(Key::Character('b')), FOCUS_BETA);
    }
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().key("root").w(300.0).h(120.0).children([
            El::button("Alpha").key("a").w(120.0).h(32.0),
            El::button("Beta").key("b").w(120.0).h(32.0),
        ])
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        match e {
            AppEvent::Text(t) if t == "event" => {
                focus_beta(cx);
                Update::Rebuild
            }
            AppEvent::Text(t) if t == "msg" => {
                cx.wakeup_sender().send(t);
                Update::None
            }
            AppEvent::Text(t) if t == "tick" => {
                self.focus_on_tick = true;
                Update::None
            }
            AppEvent::Text(t) if t == "noop" => Update::Rebuild,
            _ => Update::None,
        }
    }
    fn on_action(&mut self, action: ActionId, cx: &mut Cx<'_>) -> Update {
        if action == FOCUS_BETA {
            focus_beta(cx);
            return Update::Rebuild;
        }
        Update::None
    }
    fn on_message(&mut self, _m: WorkerMessage, cx: &mut Cx<'_>) -> Update {
        focus_beta(cx);
        Update::Rebuild
    }
    fn on_tick(&mut self, _dt: f32, cx: &mut Cx<'_>) -> Update {
        if self.focus_on_tick {
            self.focus_on_tick = false;
            focus_beta(cx);
            return Update::Rebuild;
        }
        Update::None
    }
}

fn reset_focus_to_alpha<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    tab(rt);
    assert_eq!(rt.focused_label().as_deref(), Some("Alpha"));
    settle(rt);
}

#[test]
fn programmatic_focus_from_event_action_message_and_tick_repaints() {
    let mut rt = Runtime::new(
        ProgFocus {
            focus_on_tick: false,
        },
        Size::new(300.0, 120.0),
    );
    frame(&mut rt);
    settle(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label().as_deref(), Some("Alpha"));
    settle(&mut rt);
    // From on_event; focus then survives a rebuild by key.
    text_event(&mut rt, "event");
    assert_eq!(rt.focused_label().as_deref(), Some("Beta"));
    assert!(!rt.last_dirty().is_empty(), "on_event focus must repaint");
    settle(&mut rt);
    text_event(&mut rt, "noop");
    assert_eq!(
        rt.focused_label().as_deref(),
        Some("Beta"),
        "focus survives rebuild by key"
    );
    reset_focus_to_alpha(&mut rt);
    // From on_action (keymap).
    key(&mut rt, KeyChord::primary(Key::Character('b')));
    assert_eq!(rt.focused_label().as_deref(), Some("Beta"));
    assert!(!rt.last_dirty().is_empty(), "on_action focus must repaint");
    reset_focus_to_alpha(&mut rt);
    // From on_message (worker wakeup, drained at frame start).
    text_event(&mut rt, "msg");
    assert_eq!(rt.focused_label().as_deref(), Some("Beta"));
    assert!(!rt.last_dirty().is_empty(), "on_message focus must repaint");
    reset_focus_to_alpha(&mut rt);
    // From on_tick.
    text_event(&mut rt, "tick");
    assert_eq!(rt.focused_label().as_deref(), Some("Beta"));
    assert!(!rt.last_dirty().is_empty(), "on_tick focus must repaint");
}

// ---------- 3. Disabled child: pointer passes through, AccessKit blocked ----------

struct DisabledStack {
    activated: Vec<String>,
}

impl App for DisabledStack {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let child = El::button("Child")
            .key("child")
            .disabled(true)
            .w(200.0)
            .h(60.0);
        let parent = El::button("Parent")
            .key("parent")
            .w(200.0)
            .h(60.0)
            .child(child);
        col().key("root").w(300.0).h(160.0).children([parent])
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Activate { label, .. } = e
            && let Some(label) = label
        {
            self.activated.push(label);
            return Update::Rebuild;
        }
        Update::None
    }
}

#[test]
fn disabled_child_passes_pointer_to_parent_and_blocks_accesskit() -> Result<(), HarnessError> {
    let mut agent = Agent::new(
        Runtime::new(DisabledStack { activated: vec![] }, Size::new(300.0, 160.0)),
        1.0,
    );
    agent.frame();
    agent.click_label("Child")?;
    assert_eq!(
        agent.target().app().activated,
        vec!["Parent".to_owned()],
        "click passes through the disabled child"
    );
    assert_eq!(
        agent.target().hovered_key(),
        Some(NodeKey::path(&["root", "parent"])),
        "hover follows the parent"
    );
    let handled = agent.access_action_on("Child", AccessActionKind::Click)?;
    assert!(
        !handled,
        "a disabled control must not activate via AccessKit"
    );
    assert_eq!(agent.target().app().activated, vec!["Parent".to_owned()]);
    Ok(())
}

// ---------- 4+5. Pointer buttons and press cancellation ----------

struct ButtonProbe {
    activations: Vec<String>,
    contexts: u32,
}

impl App for ButtonProbe {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .key("root")
            .w(300.0)
            .h(120.0)
            .child(El::button("Btn").key("btn").w(140.0).h(40.0))
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        match e {
            AppEvent::Activate { label, .. } => {
                if let Some(label) = label {
                    self.activations.push(label);
                }
                Update::Rebuild
            }
            AppEvent::ContextMenu { .. } => {
                self.contexts += 1;
                Update::Rebuild
            }
            _ => Update::None,
        }
    }
}

#[test]
fn secondary_raises_context_menu_never_activates_middle_ignored() -> Result<(), HarnessError> {
    let probe = ButtonProbe {
        activations: vec![],
        contexts: 0,
    };
    let mut agent = Agent::new(Runtime::new(probe, Size::new(300.0, 120.0)), 1.0);
    agent.frame();
    agent.click_label_with(PointerButton::Secondary, "Btn")?;
    assert_eq!(agent.target().app().contexts, 1);
    assert!(
        agent.target().app().activations.is_empty(),
        "a secondary press must never activate"
    );
    agent.click_label_with(PointerButton::Middle, "Btn")?;
    assert_eq!(agent.target().app().contexts, 1, "middle raises no menu");
    assert!(
        agent.target().app().activations.is_empty(),
        "a middle press must be ignored"
    );
    agent.click_label("Btn")?;
    assert_eq!(agent.target().app().activations, vec!["Btn".to_owned()]);
    Ok(())
}

#[test]
fn pointer_left_and_window_focus_loss_end_the_press_without_activation() {
    let probe = ButtonProbe {
        activations: vec![],
        contexts: 0,
    };
    let mut rt = Runtime::new(probe, Size::new(300.0, 120.0));
    frame(&mut rt);
    let center = rt
        .arena()
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some("Btn"))
        .map(|(_, n)| {
            Point::new(
                n.bounds.x + n.bounds.width * 0.5,
                n.bounds.y + n.bounds.height * 0.5,
            )
        });
    let Some(p) = center else {
        assert!(false, "Btn button must be mounted");
        return;
    };
    let down = AppEvent::PointerDown {
        button: PointerButton::Primary,
        position: p,
    };
    let up = AppEvent::PointerUp {
        button: PointerButton::Primary,
        position: p,
    };
    let _ = rt.handle_app_event(down.clone());
    assert_eq!(rt.pressed_label(), Some("Btn"));
    let _ = rt.handle_app_event(AppEvent::PointerLeft);
    assert_eq!(rt.pressed_label(), None, "pointer-left ends the press");
    let _ = rt.handle_app_event(up.clone());
    frame(&mut rt);
    assert!(
        rt.app().activations.is_empty(),
        "a cancelled press must not fire"
    );
    let _ = rt.handle_app_event(down);
    assert_eq!(rt.pressed_label(), Some("Btn"));
    let _ = rt.handle_app_event(AppEvent::FocusChanged(false));
    assert_eq!(rt.pressed_label(), None, "window focus loss ends the press");
    assert_eq!(rt.hovered_label(), None, "and clears hover");
    let _ = rt.handle_app_event(up);
    frame(&mut rt);
    assert!(
        rt.app().activations.is_empty(),
        "a focus-lost press must not fire"
    );
}

// ---------- 6. Key repeat edits but never activates; IME preedit/commit ----------

struct FieldProbe {
    edit: TextEdit,
    activations: u32,
}

fn field_key() -> NodeKey {
    NodeKey::path(&["root", "field"])
}

impl App for FieldProbe {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        col().key("root").w(300.0).h(160.0).children([
            El::button("Go").key("go").w(120.0).h(32.0),
            self.edit.view_auto(&theme, true).key("field"),
        ])
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        if matches!(e, AppEvent::Activate { .. }) {
            self.activations += 1;
            return Update::Rebuild;
        }
        if cx.focused_key() == Some(field_key()) && cx.edit_text(&mut self.edit, &e).changed {
            return Update::Rebuild;
        }
        Update::None
    }
}

#[test]
fn key_repeat_edits_but_never_activates_and_ime_routes() -> Result<(), HarnessError> {
    let app = FieldProbe {
        edit: TextEdit::single_line().with_text("ab"),
        activations: 0,
    };
    let mut agent = Agent::new(Runtime::new(app, Size::new(300.0, 160.0)), 1.0);
    agent.frame();
    agent.press_key(Key::Tab)?;
    assert_eq!(agent.target().focused_label().as_deref(), Some("Go"));
    agent.key_repeat(Key::Enter, Modifiers::NONE)?;
    assert_eq!(
        agent.target().app().activations,
        0,
        "a held Enter repeat must never activate"
    );
    agent.press_key(Key::Enter)?;
    assert_eq!(agent.target().app().activations, 1);
    agent.press_key(Key::Tab)?;
    assert_eq!(agent.target().focused_key(), Some(field_key()));
    agent.key_repeat(Key::Backspace, Modifiers::NONE)?;
    assert_eq!(agent.target().app().edit.text(), "a", "repeat edits text");
    agent.key_repeat(Key::Backspace, Modifiers::NONE)?;
    assert_eq!(agent.target().app().edit.text(), "");
    agent.type_text("hi")?;
    agent.ime_preedit(Some("!".to_owned()), None)?;
    assert_eq!(agent.target().app().edit.display_text(), "hi!");
    assert_eq!(agent.target().app().edit.text(), "hi");
    agent.ime_preedit(None, None)?;
    agent.type_text("!")?;
    assert_eq!(agent.target().app().edit.text(), "hi!");
    assert_eq!(agent.target().app().edit.display_text(), "hi!");
    Ok(())
}

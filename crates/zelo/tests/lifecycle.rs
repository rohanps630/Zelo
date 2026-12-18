//! Lifecycle contract tests (T22): close veto, pointer-left hover
//! clearing, key-repeat visibility, and focus-loss state clearing.

use zelo::platform::PlatformApp;
use zelo::prelude::*;

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
    rt.mark_frame_presented();
}

fn center(arena: &Arena, label: &str) -> Point {
    let b = arena
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some(label))
        .map(|(_, n)| n.bounds)
        .unwrap_or(Rect::ZERO);
    Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0)
}

struct LifecycleApp {
    veto_close: bool,
    activations: usize,
    repeats_seen: usize,
    close_requests: usize,
    pointer_left_seen: bool,
}

impl App for LifecycleApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(300.0).h(300.0).children([
            El::button("Go").key("go").w(80.0).h(30.0),
            El::button("Next").key("next").w(80.0).h(30.0),
        ])
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        match e {
            AppEvent::CloseRequested => {
                self.close_requests += 1;
                if self.veto_close {
                    cx.cancel_close();
                }
            }
            AppEvent::Activate { .. } => self.activations += 1,
            AppEvent::KeyRepeat { .. } => self.repeats_seen += 1,
            AppEvent::PointerLeft => self.pointer_left_seen = true,
            _ => {}
        }
        Update::None
    }
}

fn app(veto_close: bool) -> LifecycleApp {
    LifecycleApp {
        veto_close,
        activations: 0,
        repeats_seen: 0,
        close_requests: 0,
        pointer_left_seen: false,
    }
}

#[test]
fn close_veto_keeps_window_open_then_later_request_closes() {
    let mut rt = Runtime::new(app(true), Size::new(300.0, 300.0));
    frame(&mut rt);
    // Vetoed: on_event returns false (do not close).
    assert!(!PlatformApp::on_event(
        &mut rt,
        zelo::platform::PlatformEvent::CloseRequested
    ));
    assert_eq!(rt.app().close_requests, 1);
    // Veto cleared: the next request closes.
    rt.app_mut().veto_close = false;
    assert!(PlatformApp::on_event(
        &mut rt,
        zelo::platform::PlatformEvent::CloseRequested
    ));
    assert_eq!(rt.app().close_requests, 2, "one event per request");
}

#[test]
fn default_app_close_request_allows_close() {
    let mut rt = Runtime::new(app(false), Size::new(300.0, 300.0));
    frame(&mut rt);
    assert!(PlatformApp::on_event(
        &mut rt,
        zelo::platform::PlatformEvent::CloseRequested
    ));
}

#[test]
fn pointer_left_clears_hover() {
    let mut rt = Runtime::new(app(false), Size::new(300.0, 300.0));
    frame(&mut rt);
    let p = center(rt.arena(), "Go");
    let _ = rt.handle_app_event(AppEvent::PointerMoved(p));
    assert_eq!(rt.hovered_label(), Some("Go"));
    let _ = rt.handle_app_event(AppEvent::PointerLeft);
    assert_eq!(rt.hovered_label(), None, "hover must clear on pointer-left");
    assert!(rt.app().pointer_left_seen);
    assert!(rt.wants_frame(), "a redraw is requested after clearing");
}

#[test]
fn held_enter_activates_once_repeats_are_visible() {
    let mut rt = Runtime::new(app(false), Size::new(300.0, 300.0));
    frame(&mut rt);
    // Focus "Go" via Tab.
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Tab, Modifiers::NONE),
    });
    frame(&mut rt);
    assert_eq!(rt.focused_label(), Some("Go".to_owned()));
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Enter, Modifiers::NONE),
    });
    for _ in 0..3 {
        let _ = rt.handle_app_event(AppEvent::KeyRepeat {
            key: KeyChord::with_modifiers(Key::Enter, Modifiers::NONE),
        });
    }
    frame(&mut rt);
    assert_eq!(rt.app().activations, 1, "held Enter activates exactly once");
    assert_eq!(rt.app().repeats_seen, 3, "the app sees each repeat");
}

#[test]
fn repeated_tab_still_traverses() {
    let mut rt = Runtime::new(app(false), Size::new(300.0, 300.0));
    frame(&mut rt);
    let _ = rt.handle_app_event(AppEvent::KeyRepeat {
        key: KeyChord::with_modifiers(Key::Tab, Modifiers::NONE),
    });
    frame(&mut rt);
    let first = rt.focused_label();
    let _ = rt.handle_app_event(AppEvent::KeyRepeat {
        key: KeyChord::with_modifiers(Key::Tab, Modifiers::NONE),
    });
    frame(&mut rt);
    assert_ne!(first, rt.focused_label(), "repeated Tab advances focus");
}

#[test]
fn focus_loss_clears_press_so_release_does_not_activate() {
    let mut rt = Runtime::new(app(false), Size::new(300.0, 300.0));
    frame(&mut rt);
    let p = center(rt.arena(), "Go");
    let _ = rt.handle_app_event(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position: p,
    });
    assert_eq!(rt.pressed_label(), Some("Go"));
    let _ = rt.handle_app_event(AppEvent::FocusChanged(false));
    assert_eq!(rt.pressed_label(), None, "press cleared on focus loss");
    assert_eq!(rt.hovered_label(), None, "hover cleared on focus loss");
    let _ = rt.handle_app_event(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position: p,
    });
    frame(&mut rt);
    assert_eq!(
        rt.app().activations,
        0,
        "release after focus loss must not activate"
    );
}

// ---------- T25b: view purity guard (debug) ----------

struct ImpureView;

impl App for ImpureView {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        // Anti-pattern: mutating the live arena mid-view.
        if let Ok(_id) = cx.arena.insert(Node::default()) {
            // Intentionally leaked node: the purity guard must fire.
        }
        col().w(100.0).h(50.0)
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn view_mutating_the_arena_is_reported_in_debug() {
    let mut rt = Runtime::new(ImpureView, Size::new(200.0, 100.0));
    rt.rebuild();
    frame(&mut rt);
    if cfg!(debug_assertions) {
        let err = rt.last_error().map(str::to_owned);
        assert!(
            err.as_deref().is_some_and(|e| e.contains("view mutated")),
            "impure view must be reported, got {err:?}"
        );
    }
}

// ---------- T26: IME anchor uses real caret geometry ----------

struct ImeApp {
    edit: zelo::kit::TextEdit,
}

impl App for ImeApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = zelo::kit::Theme::dark();
        col()
            .w(300.0)
            .h(100.0)
            .p(10.0)
            .child(self.edit.view_auto(&theme, true))
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn ime_runtime(scrolled: bool) -> Runtime<ImeApp> {
    let mut edit = zelo::kit::TextEdit::single_line().with_text("iiiiiiiiii WWW");
    let len = edit.text().len();
    edit.set_cursor(len);
    if scrolled {
        edit.scroll_caret_into_view(50.0);
    }
    let mut rt = Runtime::new(ImeApp { edit }, Size::new(300.0, 100.0));
    frame(&mut rt);
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Tab, Modifiers::NONE),
    });
    frame(&mut rt);
    rt
}

#[test]
fn ime_area_uses_real_caret_geometry_and_scroll() {
    let mut plain = ime_runtime(false);
    let rect = PlatformApp::ime_cursor_area(&mut plain).unwrap_or_default();
    let focused = plain.arena().focused();
    assert!(focused.is_some(), "field must hold focus after Tab");
    let (bounds, padding, text_len) = {
        let node = plain
            .arena()
            .get(focused.unwrap_or(NodeId::from_raw(0)))
            .cloned()
            .unwrap_or_default();
        (
            node.bounds,
            node.layout.padding,
            node.text.as_ref().map_or(0, String::len),
        )
    };
    let approx = zelo_core::caret_rect("iiiiiiiiii WWW", text_len, bounds, 14.0, padding);
    assert_ne!(
        rect.x, approx.x,
        "real shaping must differ from the char-count approximation (real {} vs approx {})",
        rect.x, approx.x
    );
    assert!(rect.x > bounds.x && rect.x < bounds.right());

    let mut scrolled = ime_runtime(true);
    let scrolled_rect = PlatformApp::ime_cursor_area(&mut scrolled).unwrap_or_default();
    assert!(
        scrolled_rect.x < rect.x,
        "scrolled caret anchors left of the unscrolled one ({} vs {})",
        scrolled_rect.x,
        rect.x
    );
}

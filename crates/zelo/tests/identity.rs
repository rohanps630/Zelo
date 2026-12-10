//! Identity contract tests: duplicate keys (T10a), topmost-dialog focus
//! scope incl. nesting/hidden dialogs (T9), append refusal reporting
//! (T10b), and the OverlayHost mount contract (T9b).

use zelo::core::PhaseError;
use zelo::kit::OverlayHost;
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

fn tab<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Tab, Modifiers::NONE),
    });
    frame(rt);
}

// ---------- T10a: duplicate keys are reported and stable ----------

struct Dup {
    labels: [&'static str; 3],
}

impl App for Dup {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(300.0).h(300.0).children([
            El::button(self.labels[0]).key("dup"),
            El::button(self.labels[1]).key("dup"),
            El::button(self.labels[2]).key("dup"),
        ])
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn duplicate_keys_are_reported_once_with_a_stable_message() {
    let mut rt = Runtime::new(
        Dup {
            labels: ["A", "B", "C"],
        },
        Size::new(300.0, 300.0),
    );
    frame(&mut rt);
    let first = rt.last_error().map(str::to_owned);
    assert!(
        first.as_deref().is_some_and(|e| e.contains("duplicate")),
        "duplicate keys must be reported, got {first:?}"
    );
    for _ in 0..3 {
        rt.rebuild();
        frame(&mut rt);
        assert_eq!(
            rt.last_error().map(str::to_owned),
            first,
            "duplicate report must be the same string every rebuild"
        );
    }
}

#[test]
fn three_duplicates_resolve_deterministically_in_order() {
    let mut rt = Runtime::new(
        Dup {
            labels: ["A", "B", "C"],
        },
        Size::new(300.0, 300.0),
    );
    frame(&mut rt);
    tab(&mut rt);
    tab(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("C".to_owned()));
    for _ in 0..3 {
        rt.rebuild();
        frame(&mut rt);
        assert_eq!(
            rt.focused_label(),
            Some("C".to_owned()),
            "focus must stay on C"
        );
        assert_eq!(
            rt.last_reconcile_stats().inserted,
            0,
            "unchanged rebuild must not re-mount duplicates"
        );
    }
}

// ---------- T9: nested and hidden dialogs ----------

struct Nested;

impl App for Nested {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(400.0).h(400.0).children([
            El::button("PageBtn").key("page"),
            El::new()
                .role(SemanticRole::Dialog)
                .key("outer")
                .child(El::button("OuterBtn").key("outer-btn"))
                .child(
                    El::new()
                        .role(SemanticRole::Dialog)
                        .key("inner")
                        .child(El::button("InnerBtn").key("inner-btn")),
                ),
        ])
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn nested_dialog_owns_the_tab_scope() {
    let mut rt = Runtime::new(Nested, Size::new(400.0, 400.0));
    frame(&mut rt);
    for _ in 0..3 {
        tab(&mut rt);
        assert_eq!(
            rt.focused_label(),
            Some("InnerBtn".to_owned()),
            "tab must trap in the nested (topmost) dialog"
        );
    }
}

struct HiddenDialog;

impl App for HiddenDialog {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let hidden = El::new()
            .role(SemanticRole::Dialog)
            .key("hidden")
            .visible(false)
            .child(El::button("HiddenBtn").key("hidden-btn"));
        col().w(400.0).h(400.0).children([
            hidden,
            El::new()
                .role(SemanticRole::Dialog)
                .key("shown")
                .child(El::button("ShownBtn").key("shown-btn")),
        ])
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn hidden_dialog_does_not_own_the_tab_scope() {
    let mut rt = Runtime::new(HiddenDialog, Size::new(400.0, 400.0));
    frame(&mut rt);
    for _ in 0..3 {
        tab(&mut rt);
        assert_eq!(rt.focused_label(), Some("ShownBtn".to_owned()));
    }
}

// ---------- T10b: arena refusal is reported ----------

#[test]
fn append_child_cycle_is_reported() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let child = arena.insert(Node::default())?;
    assert!(arena.append_child(root, child).is_ok());
    // Attaching the root under its own descendant would form a cycle.
    assert_eq!(
        arena.append_child(child, root),
        Err(PhaseError::CycleOrDepthLimit),
        "cycle-forming append must be reported, not silently dropped"
    );
    assert_eq!(
        arena.append_child(root, root),
        Err(PhaseError::CycleOrDepthLimit)
    );
    Ok(())
}

// ---------- T9b: OverlayHost contract ----------

struct OverlayApp {
    host: OverlayHost,
    overlay_mounted: bool,
    with_base_dialog: bool,
}

impl OverlayApp {
    fn mount_overlay(&mut self, cx: &mut Cx<'_>) {
        // The trigger is the focused node's actual (scoped) key.
        match cx.focused_key() {
            Some(key) => self.host.open_dialog_for(key),
            None => self.host.open_dialog(),
        }
        if let Some(root) = cx.arena.root() {
            let mut host = std::mem::take(&mut self.host);
            let mounted = host.mount_into(cx.arena, root, |_| {
                Some(
                    El::new()
                        .role(SemanticRole::Dialog)
                        .key("overlay-dialog")
                        .w(200.0)
                        .h(120.0)
                        .child(El::button("OverlayBtn").key("overlay-btn")),
                )
            });
            self.host = host;
            self.overlay_mounted = mounted.is_ok_and(|n| n == 1);
        }
    }
}

impl App for OverlayApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut root = col()
            .w(400.0)
            .h(400.0)
            .child(El::button("Open").key("open-btn"));
        if self.with_base_dialog {
            root = root.child(
                El::new()
                    .role(SemanticRole::Dialog)
                    .key("base-dialog")
                    .child(El::button("BaseBtn").key("base-btn")),
            );
        }
        root
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        match e {
            AppEvent::Activate { label, .. } if label.as_deref() == Some("Open") => {
                self.mount_overlay(cx);
            }
            AppEvent::Dismiss { .. } => {
                let _ = self.host.close_top_restoring(cx.arena);
            }
            AppEvent::KeyDown { key } if key.key == Key::Escape => {
                let _ = self.host.close_top_restoring(cx.arena);
            }
            _ => {}
        }
        Update::None
    }
}

fn open_overlay(rt: &mut Runtime<OverlayApp>) {
    let open = rt
        .arena()
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some("Open"))
        .map(|(id, n)| (id, n.bounds));
    let Some((_, bounds)) = open else {
        assert!(open.is_some(), "Open button must exist");
        return;
    };
    let p = Point::new(
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    );
    let _ = rt.handle_app_event(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position: p,
    });
    let _ = rt.handle_app_event(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position: p,
    });
    frame(rt);
}

#[test]
fn overlay_dialog_above_base_dialogs_traps_tab() {
    let mut rt = Runtime::new(
        OverlayApp {
            host: OverlayHost::new(),
            overlay_mounted: false,
            with_base_dialog: true,
        },
        Size::new(400.0, 400.0),
    );
    frame(&mut rt);
    open_overlay(&mut rt);
    assert!(rt.app().overlay_mounted, "overlay must mount");
    for _ in 0..3 {
        tab(&mut rt);
        assert_eq!(
            rt.focused_label(),
            Some("OverlayBtn".to_owned()),
            "tab must trap in the topmost (overlay) dialog"
        );
    }
}

#[test]
fn closing_overlay_restores_focus_to_trigger() {
    let mut rt = Runtime::new(
        OverlayApp {
            host: OverlayHost::new(),
            overlay_mounted: false,
            with_base_dialog: false,
        },
        Size::new(400.0, 400.0),
    );
    frame(&mut rt);
    // Focus the trigger the way a keyboard user would.
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("Open".to_owned()));
    open_overlay(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("OverlayBtn".to_owned()));
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Escape, Modifiers::NONE),
    });
    frame(&mut rt);
    assert_eq!(
        rt.focused_label(),
        Some("Open".to_owned()),
        "closing the overlay must restore focus to its trigger"
    );
}

/// Characterises the documented T9b contract: an overlay mounted with
/// `OverlayHost::mount_into` lives outside reconcile, so the next
/// ordinary rebuild removes its nodes. Apps that need a persistent
/// overlay keep its content in the view plan (the catalog pattern) and
/// use the host for stack/focus bookkeeping; `mount_into` overlays must
/// be re-mounted after rebuilds or closed explicitly.
#[test]
fn mount_into_overlay_is_removed_by_the_next_rebuild_as_documented() {
    let mut rt = Runtime::new(
        OverlayApp {
            host: OverlayHost::new(),
            overlay_mounted: false,
            with_base_dialog: true,
        },
        Size::new(400.0, 400.0),
    );
    frame(&mut rt);
    open_overlay(&mut rt);
    assert!(rt.app().overlay_mounted);
    assert!(
        rt.arena()
            .iter()
            .any(|(_, n)| n.label.as_deref() == Some("OverlayBtn")),
        "overlay content present before rebuild"
    );
    rt.rebuild();
    frame(&mut rt);
    assert!(
        !rt.arena()
            .iter()
            .any(|(_, n)| n.label.as_deref() == Some("OverlayBtn")),
        "documented contract: mount_into overlay nodes are reconciled away"
    );
}

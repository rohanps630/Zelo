//! D11 runtime diagnostics carry the offending node's construction site
//! (debug builds): the action/message conflict names its control, and the
//! duplicate-key report names the first node carrying the duplicated key.

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo::prelude::*;

#[cfg(debug_assertions)]
fn frame<A: App>(rt: &mut Runtime<A>) {
    let size = rt.viewport();
    let scale = rt.scale_factor();
    rt.frame_with_dt(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
        1.0 / 60.0,
    );
}

#[cfg(debug_assertions)]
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

#[cfg(debug_assertions)]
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

#[cfg(debug_assertions)]
fn assert_site_in_range(entry: &zelo::core::Diagnostic, range: (u32, u32), node_label: &str) {
    assert!(entry.node.is_some(), "the diagnostic names its node");
    assert_eq!(
        entry.node_label.as_deref(),
        Some(node_label),
        "the diagnostic names the offending element"
    );
    let Some(at) = entry.at else {
        assert!(
            entry.at.is_some(),
            "debug builds stamp the construction site"
        );
        return;
    };
    assert!(
        at.file().ends_with("diagnostic_sites.rs"),
        "site is this test file: {}:{}",
        at.file(),
        at.line()
    );
    assert!(
        (range.0..=range.1).contains(&at.line()),
        "site line {} within the construction block {:?}",
        at.line(),
        range
    );
}

#[cfg(debug_assertions)]
#[test]
fn the_conflict_report_carries_the_controls_site() {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Msg {
        Bump,
    }
    const BOTH: ActionId = ActionId::new("test.both");

    struct ConflictApp {
        site: (u32, u32),
        delivered: u32,
    }

    impl App for ConflictApp {
        fn view(&mut self, _cx: &mut Cx<'_>) -> El {
            let before = line!();
            let both = button("Both").action(BOTH).on_press(Msg::Bump);
            let after = line!();
            self.site = (before, after);
            col().key("root").child(both)
        }

        fn on_message(&mut self, _message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
            self.delivered += 1;
            Update::None
        }
    }

    let mut rt = Runtime::new(
        ConflictApp {
            site: (0, 0),
            delivered: 0,
        },
        Size::new(320.0, 200.0),
    );
    frame(&mut rt);
    // handle_app_event dispatches immediately: assert before the next
    // frame clears the per-frame list (the element_messages pattern).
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
    assert_eq!(rt.app().delivered, 1, "the message was delivered");

    let entry = rt
        .diagnostics()
        .iter()
        .find(|entry| entry.code == "ZELO-015");
    assert!(
        entry.is_some(),
        "the conflict is reported: {:?}",
        rt.diagnostics()
    );
    let Some(entry) = entry else {
        return;
    };
    assert_site_in_range(entry, rt.app().site, "Both");
}

#[cfg(debug_assertions)]
#[test]
fn the_duplicate_key_report_carries_the_first_nodes_site() {
    struct DupApp {
        site: (u32, u32),
    }

    impl App for DupApp {
        fn view(&mut self, _cx: &mut Cx<'_>) -> El {
            let before = line!();
            let first = text("first").key("dup");
            let after = line!();
            self.site = (before, after);
            col()
                .key("root")
                .children([first, text("second").key("dup")])
        }
    }

    let mut rt = Runtime::new(DupApp { site: (0, 0) }, Size::new(320.0, 200.0));
    frame(&mut rt);

    let entry = rt
        .diagnostics()
        .iter()
        .find(|entry| entry.code == "ZELO-001");
    assert!(
        entry.is_some(),
        "the duplicate is reported: {:?}",
        rt.diagnostics()
    );
    let Some(entry) = entry else {
        return;
    };
    assert_site_in_range(entry, rt.app().site, "first");
}

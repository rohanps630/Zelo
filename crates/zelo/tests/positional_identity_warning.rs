//! Task 7: the debug positional-identity warning (`ZELO-016`). Shrinking an
//! unkeyed list around the focused row shifts identity by slot and reports
//! once; keyed lists, unchanged counts, and focus elsewhere stay silent.
//! Release builds never record the warning (the check is `cfg`-gated).

use zelo::app::{App, AppEvent, Cx, ErrorCode, Runtime, Update};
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

/// The shrink trigger: `d` removes the first row (or just rebuilds, when
/// `shrink` is off), through the ordinary key event path.
fn press_d<A: App>(rt: &mut Runtime<A>) {
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Character('d'), Modifiers::NONE),
    });
    frame(rt);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Bump,
}

struct RowsApp {
    rows: Vec<u64>,
    keyed: bool,
    outside: bool,
    shrink: bool,
}

impl RowsApp {
    fn new(keyed: bool, outside: bool, shrink: bool) -> Self {
        Self {
            rows: vec![1, 2, 3],
            keyed,
            outside,
            shrink,
        }
    }
}

impl App for RowsApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let mut root = col().key("root").p(8.0).gap(8.0);
        if self.outside {
            root = root.child(
                button_auto(&theme, "Outside", ButtonVariant::Secondary, true)
                    .key("outside")
                    .on_press(Msg::Bump),
            );
        }
        let mut list = col().key("rows").gap(4.0);
        for id in &self.rows {
            let mut row = button_auto(&theme, format!("Row {id}"), ButtonVariant::Primary, true)
                .on_press(Msg::Bump);
            if self.keyed {
                row = row.key(*id);
            }
            list = list.child(row);
        }
        root.child(list)
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if matches!(event, AppEvent::KeyDown { key } if key.key == Key::Character('d')) {
            if self.shrink && self.rows.len() > 1 {
                self.rows.remove(0);
            }
            return Update::Rebuild;
        }
        Update::None
    }

    fn on_message(&mut self, _message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn warned(rt: &Runtime<RowsApp>) -> bool {
    rt.diagnostics()
        .iter()
        .any(|entry| entry.code == "ZELO-016")
}

#[test]
fn shrinking_an_unkeyed_list_under_focus_reports_once() -> Result<(), Box<dyn std::error::Error>> {
    let mut rt = Runtime::new(RowsApp::new(false, false, true), Size::new(320.0, 200.0));
    frame(&mut rt);

    // Focus the second row, then shrink the list under it.
    click(&mut rt, "Row 2");
    press_d(&mut rt);

    assert_eq!(
        rt.last_error_code(),
        Some(ErrorCode::PositionalIdentityShift),
        "ZELO-016 is the frame's error before the next reset"
    );
    let report = rt
        .diagnostics()
        .iter()
        .find(|entry| entry.code == "ZELO-016")
        .ok_or("the positional shift was diagnosed")?;
    assert!(
        report.message.contains(".key(..)"),
        "the warning names the fix: {}",
        report.message
    );
    Ok(())
}

#[test]
fn a_keyed_list_shrinking_under_focus_stays_silent() {
    let mut rt = Runtime::new(RowsApp::new(true, false, true), Size::new(320.0, 200.0));
    frame(&mut rt);

    click(&mut rt, "Row 2");
    press_d(&mut rt);

    assert!(!warned(&rt), "keyed rows keep identity, so no warning");
    assert_ne!(
        rt.last_error_code(),
        Some(ErrorCode::PositionalIdentityShift)
    );
}

#[test]
fn an_unchanged_unkeyed_count_stays_silent() {
    let mut rt = Runtime::new(RowsApp::new(false, false, false), Size::new(320.0, 200.0));
    frame(&mut rt);

    click(&mut rt, "Row 2");
    press_d(&mut rt);

    assert!(!warned(&rt), "same count, same slots: no warning");
    assert_ne!(
        rt.last_error_code(),
        Some(ErrorCode::PositionalIdentityShift)
    );
}

#[test]
fn shrinking_with_focus_elsewhere_stays_silent() {
    let mut rt = Runtime::new(RowsApp::new(false, true, true), Size::new(320.0, 220.0));
    frame(&mut rt);

    // Focus lives on the keyed Outside button, not among the rows.
    click(&mut rt, "Outside");
    press_d(&mut rt);

    assert!(!warned(&rt), "focus is not among the shifting siblings");
    assert_ne!(
        rt.last_error_code(),
        Some(ErrorCode::PositionalIdentityShift)
    );
}

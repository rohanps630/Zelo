//! B7/ADR 0009: `TaskSlot::spawn` delivers once, drops late results after
//! cancel/shutdown, and reports panics as `SpawnPanic` instead of dying.

use std::time::Duration;

use zelo::app::SpawnPanic;
use zelo::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Cmd {
    Once,
    Sleepy,
    Boom,
    Cancel,
}

struct SpawnApp {
    slot: TaskSlot,
    results: Vec<i32>,
    panics: u32,
}

impl SpawnApp {
    fn new() -> Self {
        Self {
            slot: TaskSlot::new(),
            results: Vec::new(),
            panics: 0,
        }
    }
}

impl App for SpawnApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col().key("root").gap(theme.space_sm).children([
            text(format!(
                "results={} panics={}",
                self.results.len(),
                self.panics
            ))
            .fg(theme.text),
            button("Once").on_press(Cmd::Once),
            button("Sleepy").on_press(Cmd::Sleepy),
            button("Boom").on_press(Cmd::Boom),
            button("Cancel").on_press(Cmd::Cancel),
        ])
    }

    fn on_message(&mut self, message: WorkerMessage, cx: &mut Cx<'_>) -> Update {
        if let Some(cmd) = message.downcast_ref::<Cmd>() {
            match cmd {
                Cmd::Once => {
                    let _ = self.slot.spawn(cx, async { 42 });
                }
                Cmd::Sleepy => {
                    let _ = self.slot.spawn(cx, async {
                        std::thread::sleep(Duration::from_millis(60));
                        7
                    });
                }
                Cmd::Boom => {
                    let _ = self.slot.spawn(cx, async {
                        let zero = std::hint::black_box(0);
                        1 / zero
                    });
                }
                Cmd::Cancel => self.slot.cancel(),
            }
            return Update::None;
        }
        if let Some(value) = message.downcast_ref::<i32>() {
            self.results.push(*value);
        } else if message.downcast_ref::<SpawnPanic>().is_some() {
            self.panics += 1;
        }
        Update::None
    }
}

fn frame<A: App>(rt: &mut Runtime<A>) {
    let size = rt.viewport();
    let scale = rt.scale_factor();
    rt.frame_with_dt(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
        1.0 / 60.0,
    );
}

fn click<A: App>(rt: &mut Runtime<A>, label: &str) {
    let position = rt
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .map(|(_, node)| {
            Point::new(
                node.bounds.x + node.bounds.width / 2.0,
                node.bounds.y + node.bounds.height / 2.0,
            )
        })
        .unwrap_or_default();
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

/// Pumps frames (and real time, for the worker thread) until `done`.
fn pump_until<A: App>(rt: &mut Runtime<A>, mut done: impl FnMut(&A) -> bool) {
    for _ in 0..200 {
        if done(rt.app()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        frame(rt);
    }
}

#[test]
fn result_arrives_once() {
    let mut rt = Runtime::new(SpawnApp::new(), Size::new(320.0, 200.0));
    frame(&mut rt);
    click(&mut rt, "Once");
    pump_until(&mut rt, |app| !app.results.is_empty());
    frame(&mut rt);
    assert_eq!(rt.app().results, [42]);
}

#[test]
fn cancelled_result_is_dropped() {
    let mut rt = Runtime::new(SpawnApp::new(), Size::new(320.0, 200.0));
    frame(&mut rt);
    click(&mut rt, "Sleepy");
    click(&mut rt, "Cancel");
    std::thread::sleep(Duration::from_millis(150));
    frame(&mut rt);
    frame(&mut rt);
    assert!(
        rt.app().results.is_empty(),
        "late result dropped: {:?}",
        rt.app().results
    );
}

#[test]
fn panic_is_reported_not_propagated() {
    let mut rt = Runtime::new(SpawnApp::new(), Size::new(320.0, 200.0));
    frame(&mut rt);
    click(&mut rt, "Boom");
    pump_until(&mut rt, |app| app.panics > 0);
    assert_eq!(rt.app().panics, 1);
    assert!(rt.app().results.is_empty());
    frame(&mut rt); // runtime still alive after the caught panic
}

#[test]
fn shutdown_stops_delivery() {
    let mut rt = Runtime::new(SpawnApp::new(), Size::new(320.0, 200.0));
    frame(&mut rt);
    click(&mut rt, "Sleepy");
    rt.shutdown();
    std::thread::sleep(Duration::from_millis(150));
    assert!(
        rt.app().results.is_empty(),
        "no delivery after shutdown: {:?}",
        rt.app().results
    );
}

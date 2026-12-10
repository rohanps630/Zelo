//! Timer/task contract tests (T23): absolute deadlines on the virtual
//! clock, deadline-ordered firing, cancel handles, cap diagnostics,
//! wakeup-drop reporting, and the stale-result recipe.

use std::time::Duration;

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

struct Recorder {
    fired: Vec<&'static str>,
}

impl App for Recorder {
    fn init(&mut self, cx: &mut Cx<'_>) {
        cx.after(Duration::from_secs(10), "A");
    }
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(100.0).h(100.0)
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        if matches!(e, AppEvent::KeyDown { .. }) {
            // Schedule B after A has been pending 1s: its deadline must
            // be now+2s, not derived from A's stale anchor.
            let _ = cx.after(Duration::from_secs(2), "B");
        }
        Update::None
    }
    fn on_message(&mut self, m: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if let Some(s) = m.downcast_ref::<&'static str>() {
            self.fired.push(s);
        }
        Update::None
    }
}

#[test]
fn timer_scheduled_later_fires_on_time_virtual_clock() {
    let mut rt = Runtime::new(Recorder { fired: vec![] }, Size::new(100.0, 100.0));
    // 1 virtual second passes with A (10s) pending.
    let _ = rt.advance_timers(Duration::from_secs(1));
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Escape, Modifiers::NONE),
    });
    // B's deadline is 2s from its scheduling point: after 1.9s more it
    // must NOT have fired; after 2.1s total it must.
    let _ = rt.advance_timers(Duration::from_millis(1900));
    assert!(
        !rt.app().fired.contains(&"B"),
        "B fired early: {:?}",
        rt.app().fired
    );
    let _ = rt.advance_timers(Duration::from_millis(200));
    assert!(
        rt.app().fired.contains(&"B"),
        "B must fire at its deadline: {:?}",
        rt.app().fired
    );
}

struct Order {
    fired: Vec<&'static str>,
}

impl App for Order {
    fn init(&mut self, cx: &mut Cx<'_>) {
        cx.after(Duration::from_millis(100), "slow");
        cx.after(Duration::from_millis(50), "fast");
        cx.after(Duration::from_millis(50), "also-fast");
    }
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
    fn on_message(&mut self, m: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if let Some(s) = m.downcast_ref::<&'static str>() {
            self.fired.push(s);
        }
        Update::None
    }
}

#[test]
fn coarse_tick_fires_in_deadline_then_insertion_order() {
    let mut rt = Runtime::new(Order { fired: vec![] }, Size::new(100.0, 100.0));
    let _ = rt.advance_timers(Duration::from_millis(200));
    assert_eq!(rt.app().fired, vec!["fast", "also-fast", "slow"]);
}

struct Canceller {
    fired: Vec<&'static str>,
    first_cancel: Option<bool>,
    second_cancel: Option<bool>,
}

impl App for Canceller {
    fn init(&mut self, cx: &mut Cx<'_>) {
        let doomed = cx.after(Duration::from_millis(10), "doomed");
        let survivor = cx.after(Duration::from_millis(10), "survivor");
        self.first_cancel = Some(cx.cancel(doomed));
        self.second_cancel = Some(cx.cancel(doomed));
        let _ = survivor;
        // Inert id never cancels.
        assert!(!cx.cancel(TimerId::INERT));
    }
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
    fn on_message(&mut self, m: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if let Some(s) = m.downcast_ref::<&'static str>() {
            self.fired.push(s);
        }
        Update::None
    }
}

#[test]
fn cancel_before_firing_prevents_delivery() {
    let mut rt = Runtime::new(
        Canceller {
            fired: vec![],
            first_cancel: None,
            second_cancel: None,
        },
        Size::new(100.0, 100.0),
    );
    assert_eq!(rt.app().first_cancel, Some(true));
    assert_eq!(
        rt.app().second_cancel,
        Some(false),
        "double cancel is false"
    );
    let _ = rt.advance_timers(Duration::from_secs(1));
    assert_eq!(rt.app().fired, vec!["survivor"]);
}

struct Flooder {
    ticks: usize,
}

impl App for Flooder {
    fn init(&mut self, cx: &mut Cx<'_>) {
        for _ in 0..(1024 + 40) {
            let _ = cx.after(Duration::from_secs(30), "tick");
        }
    }
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(10.0).h(10.0)
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
    fn on_message(&mut self, m: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if m.downcast_ref::<&'static str>() == Some(&"tick") {
            self.ticks += 1;
        }
        Update::None
    }
}

#[test]
fn timer_cap_drop_is_reported_and_earlier_timers_still_fire() {
    let mut rt = Runtime::new(Flooder { ticks: 0 }, Size::new(100.0, 100.0));
    frame(&mut rt);
    let err = rt.last_error().map(str::to_owned);
    assert!(
        err.as_deref()
            .is_some_and(|e| e.contains("timer queue full")),
        "cap drop must set last_error, got {err:?}"
    );
    let _ = rt.advance_timers(Duration::from_secs(31));
    assert_eq!(rt.app().ticks, 1024, "the accepted 1024 timers fire");
}

#[test]
fn wakeup_flood_drop_is_reported() {
    let mut rt = Runtime::new(Recorder { fired: vec![] }, Size::new(100.0, 100.0));
    let sender = rt.wakeup_sender();
    for _ in 0..(1024 + 25) {
        sender.send("tick");
    }
    frame(&mut rt);
    let err = rt.last_error().map(str::to_owned);
    assert!(
        err.as_deref()
            .is_some_and(|e| e.contains("wakeup queue full")),
        "wakeup drop must set last_error, got {err:?}"
    );
}

/// Stale-result recipe (T23c): tag each request; ignore results whose
/// tag is no longer current.
struct StaleApp {
    latest_token: u64,
    applied: Vec<String>,
}

impl App for StaleApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(100.0).h(100.0)
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        if matches!(e, AppEvent::KeyDown { .. }) {
            self.latest_token += 1;
            let token = self.latest_token;
            let sender = cx.wakeup_sender();
            // Simulated worker: answers request 1 late, request 2 now.
            if token == 1 {
                sender.send((token, "stale".to_owned()));
                sender.send((token + 1, "fresh".to_owned()));
            } else {
                sender.send((token, "second".to_owned()));
                sender.send((1_u64, "stale-late".to_owned()));
            }
        }
        Update::None
    }
    fn on_message(&mut self, m: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if let Some((token, value)) = m.downcast_ref::<(u64, String)>()
            && *token == self.latest_token
        {
            self.applied.push(value.clone());
        }
        Update::None
    }
}

#[test]
fn stale_worker_results_are_suppressed_by_token() {
    let mut rt = Runtime::new(
        StaleApp {
            latest_token: 0,
            applied: vec![],
        },
        Size::new(100.0, 100.0),
    );
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Escape, Modifiers::NONE),
    });
    // Token 1 current: "stale" (token 1) applies, "fresh" (token 2) ignored.
    frame(&mut rt);
    assert_eq!(rt.app().applied, vec!["stale".to_owned()]);
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Escape, Modifiers::NONE),
    });
    frame(&mut rt);
    assert_eq!(
        rt.app().applied,
        vec!["stale".to_owned(), "second".to_owned()],
        "late token-1 result must be ignored after request 2"
    );
}

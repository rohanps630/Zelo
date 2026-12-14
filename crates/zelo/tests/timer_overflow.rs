//! Phase 3(c): huge timer delays and clock ticks saturate instead of
//! panicking with "overflow when adding durations".

use std::time::Duration;

use zelo::prelude::*;

struct Far {
    fired: Vec<&'static str>,
}

impl App for Far {
    fn init(&mut self, cx: &mut Cx<'_>) {
        let _ = cx.after(Duration::MAX, "far");
        let _ = cx.after(Duration::from_millis(500), "near");
    }
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(100.0).h(100.0)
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
fn huge_delay_and_huge_tick_saturate_instead_of_panicking() {
    let mut rt = Runtime::new(Far { fired: vec![] }, Size::new(100.0, 100.0));

    // Scheduling Duration::MAX must not panic, and a normal 1s advance
    // delivers only the near timer.
    let _ = rt.advance_timers(Duration::from_secs(1));
    assert_eq!(
        rt.app().fired,
        vec!["near"],
        "the far (MAX-delay) timer must not be delivered by a normal advance"
    );

    // Advancing by Duration::MAX must not panic either (clock saturates).
    let _ = rt.advance_timers(Duration::MAX);
    assert!(
        rt.app().fired.contains(&"far"),
        "after a MAX advance the saturated far timer is due: {:?}",
        rt.app().fired
    );

    // A second MAX tick (and a schedule sync against the saturated
    // clock) must still not panic.
    let _ = rt.advance_timers(Duration::MAX);
}

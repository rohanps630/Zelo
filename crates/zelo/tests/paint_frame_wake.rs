//! Phase 4 (web frame-loop lifecycle): `Runtime::wants_paint_frame` is
//! the timer-free paint/animation check. A settled runtime whose only
//! pending work is a 60 s timer must report no paint frame (so the web
//! backend arms one `setTimeout` instead of spinning rAF at 60 fps),
//! while `wants_frame()` stays true. Native `wants_animation()` must
//! keep returning the same timer-free answer.

use std::time::Duration;

use zelo::prelude::*;
use zelo_platform::PlatformApp;

struct TimerOnly;

impl App for TimerOnly {
    fn init(&mut self, cx: &mut Cx<'_>) {
        cx.after(Duration::from_secs(60), "wake");
    }

    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(100.0).h(100.0)
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }

    fn on_message(&mut self, _message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

struct Idle;

impl App for Idle {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(100.0).h(100.0)
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }

    fn on_message(&mut self, _message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn settle<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let size = rt.viewport();
    let scale = rt.scale_factor();
    let w = (size.width * scale).round() as u32;
    let h = (size.height * scale).round() as u32;
    rt.frame_with_dt(w, h, 1.0 / 60.0);
    rt.frame_with_dt(w, h, 1.0 / 60.0);
}

#[test]
fn settled_timer_only_runtime_wants_no_paint_frame() {
    let mut rt = Runtime::new(TimerOnly, Size::new(100.0, 100.0));
    // Before the first settled frame a redraw is pending, so the
    // timer-free check is true for the paint reason (not the timer).
    assert!(rt.wants_paint_frame(), "initial redraw wants a paint frame");
    settle(&mut rt);

    assert!(
        rt.next_timer_in()
            .is_some_and(|due| due <= Duration::from_secs(60)),
        "the 60 s timer is still pending after settling: {:?}",
        rt.next_timer_in()
    );
    assert!(
        rt.wants_frame(),
        "wants_frame still counts the pending timer"
    );
    assert!(
        !rt.wants_paint_frame(),
        "only a pending timer must not count as a paint frame (falsifier: \
         adding next_timer_in to wants_paint_frame fails here)"
    );
    assert!(
        !rt.wants_animation(),
        "native wants_animation stays timer-free and unchanged"
    );
}

#[test]
fn settled_idle_runtime_wants_no_paint_frame() {
    let mut rt = Runtime::new(Idle, Size::new(100.0, 100.0));
    settle(&mut rt);
    assert!(!rt.wants_frame(), "nothing pending at all");
    assert!(!rt.wants_paint_frame(), "nothing to paint");
    assert!(!rt.wants_animation(), "native behaviour unchanged");
}

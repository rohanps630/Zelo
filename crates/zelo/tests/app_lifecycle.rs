//! App lifecycle / task-ownership contracts (Phase 7a): a late timer or
//! worker result must never reach an app after shutdown, and tagged
//! results must not reach an owner that was cancelled, superseded, or
//! dropped. The token seam itself is specified in `docs/APP_LIFECYCLE.md`.

use std::time::Duration;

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
}

/// App that schedules one late timer and records every delivered message.
struct LateApp {
    fired: Vec<&'static str>,
    shutdown_seen: bool,
}

impl App for LateApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        cx.after(Duration::from_millis(10), "late-timer");
    }
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(100.0).h(100.0)
    }
    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if matches!(event, AppEvent::Shutdown) {
            self.shutdown_seen = true;
        }
        Update::None
    }
    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if let Some(text) = message.downcast_ref::<&'static str>() {
            self.fired.push(text);
        }
        Update::None
    }
}

#[test]
fn late_timer_after_shutdown_is_not_delivered() {
    let mut rt = Runtime::new(
        LateApp {
            fired: vec![],
            shutdown_seen: false,
        },
        Size::new(100.0, 100.0),
    );
    frame(&mut rt);
    let _ = PlatformApp::on_event(&mut rt, zelo::platform::PlatformEvent::Shutdown);
    assert!(rt.app().shutdown_seen, "the app must see Shutdown first");
    let _ = rt.advance_timers(Duration::from_secs(1));
    assert!(
        rt.app().fired.is_empty(),
        "a timer due after shutdown must be dropped, got {:?}",
        rt.app().fired
    );
    assert!(rt.is_shutdown(), "runtime must report its terminal state");
}

#[test]
fn late_wakeup_after_shutdown_is_not_delivered() {
    let mut rt = Runtime::new(
        LateApp {
            fired: vec![],
            shutdown_seen: false,
        },
        Size::new(100.0, 100.0),
    );
    frame(&mut rt);
    let sender = rt.wakeup_sender();
    sender.send("late-worker");
    let _ = PlatformApp::on_event(&mut rt, zelo::platform::PlatformEvent::Shutdown);
    frame(&mut rt);
    assert!(
        rt.app().fired.is_empty(),
        "a queued worker message must not deliver after shutdown, got {:?}",
        rt.app().fired
    );
}

/// Owner-panel app: the panel (and its slot) exists only while the
/// Tasks tab is shown, mirroring a real screen that unmounts. Removing
/// the panel drops the slot, which must cancel its in-flight work.
struct PanelApp {
    panel: Option<TaskSlot>,
    last_token: Option<TaskToken>,
    applied: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum TaskMsg {
    Progress(u8),
    Failed(String),
    Done,
}

impl App for PanelApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(100.0).h(100.0)
    }
    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        if matches!(event, AppEvent::KeyDown { .. }) {
            if let Some(slot) = self.panel.as_ref() {
                let token = slot.begin();
                self.last_token = Some(token.clone());
                cx.after_tagged(&token, Duration::from_millis(10), TaskMsg::Progress(50));
                cx.after_tagged(
                    &token,
                    Duration::from_millis(20),
                    TaskMsg::Failed("boom".to_owned()),
                );
                cx.after_tagged(&token, Duration::from_millis(30), TaskMsg::Done);
            } else {
                self.panel = Some(TaskSlot::new());
            }
            return Update::None;
        }
        Update::None
    }
    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if let Some(msg) = message.downcast_ref::<TaskMsg>() {
            match msg {
                TaskMsg::Progress(pct) => self.applied.push(format!("progress:{pct}")),
                TaskMsg::Failed(err) => self.applied.push(format!("failed:{err}")),
                TaskMsg::Done => self.applied.push("done".to_owned()),
            }
            return Update::Rebuild;
        }
        Update::None
    }
}

fn keydown() -> AppEvent {
    AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Enter, Modifiers::NONE),
    }
}

fn panel_app() -> PanelApp {
    PanelApp {
        panel: None,
        last_token: None,
        applied: vec![],
    }
}

#[test]
fn tagged_progress_error_and_done_deliver_while_the_owner_lives() {
    let mut rt = Runtime::new(panel_app(), Size::new(100.0, 100.0));
    // First keydown mounts the panel; second starts the task.
    let _ = rt.handle_app_event(keydown());
    let _ = rt.handle_app_event(keydown());
    let _ = rt.advance_timers(Duration::from_millis(100));
    assert_eq!(
        rt.app().applied,
        vec![
            "progress:50".to_owned(),
            "failed:boom".to_owned(),
            "done".to_owned()
        ],
        "progress, error, and completion must all deliver for a live owner"
    );
}

#[test]
fn late_tagged_result_after_owner_unmount_is_dropped() {
    let mut rt = Runtime::new(panel_app(), Size::new(100.0, 100.0));
    let _ = rt.handle_app_event(keydown()); // mount panel
    let _ = rt.handle_app_event(keydown()); // start task
    // Unmount: dropping the slot cancels its token.
    rt.app_mut().panel = None;
    let _ = rt.advance_timers(Duration::from_secs(1));
    assert!(
        rt.app().applied.is_empty(),
        "no tagged result may reach an unmounted owner, got {:?}",
        rt.app().applied
    );
}

#[test]
fn cancel_and_double_cancel_drop_tagged_results() {
    let mut rt = Runtime::new(panel_app(), Size::new(100.0, 100.0));
    let _ = rt.handle_app_event(keydown());
    let _ = rt.handle_app_event(keydown());
    let live_token = rt.app().last_token.clone();
    assert!(
        live_token.as_ref().is_some_and(|token| token.is_current()),
        "the started task's token must be live before cancel"
    );
    if let Some(slot) = rt.app().panel.as_ref() {
        slot.cancel();
        slot.cancel();
    }
    assert!(
        live_token.is_some_and(|token| !token.is_current()),
        "double cancel must stale the token (and stay safe)"
    );
    let _ = rt.advance_timers(Duration::from_secs(1));
    assert!(
        rt.app().applied.is_empty(),
        "cancelled (twice) work must not deliver, got {:?}",
        rt.app().applied
    );
}

#[test]
fn superseded_task_results_are_dropped_new_task_results_deliver() {
    let mut rt = Runtime::new(panel_app(), Size::new(100.0, 100.0));
    let _ = rt.handle_app_event(keydown()); // mount
    let _ = rt.handle_app_event(keydown()); // task A (token 1)
    let _ = rt.handle_app_event(keydown()); // task B supersedes (token 2), same 10/20/30ms schedule
    let _ = rt.advance_timers(Duration::from_millis(15));
    // A's progress (10ms) was due but stale; B's progress also due at 10ms
    // relative to its own schedule — both deadlines fall in this window.
    assert_eq!(
        rt.app().applied,
        vec!["progress:50".to_owned()],
        "exactly one (the live task's) progress may apply"
    );
    let _ = rt.advance_timers(Duration::from_millis(100));
    assert_eq!(
        rt.app().applied,
        vec![
            "progress:50".to_owned(),
            "failed:boom".to_owned(),
            "done".to_owned()
        ],
        "the superseding task completes normally"
    );
}

#[test]
fn worker_thread_result_after_unmount_is_dropped() {
    let mut rt = Runtime::new(panel_app(), Size::new(100.0, 100.0));
    let _ = rt.handle_app_event(keydown()); // mount panel
    let token = match rt.app().panel.as_ref() {
        Some(slot) => slot.begin(),
        None => {
            assert!(false, "panel must be mounted before the worker starts");
            TaskSlot::new().begin()
        }
    };
    let sender = rt.wakeup_sender();
    let worker = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(30));
        sender.send_tagged(&token, TaskMsg::Progress(99));
    });
    // Owner unmounts (slot dropped) while the worker is in flight.
    rt.app_mut().panel = None;
    assert!(worker.join().is_ok());
    frame(&mut rt);
    assert!(
        rt.app().applied.is_empty(),
        "a worker result sent after unmount must be dropped, got {:?}",
        rt.app().applied
    );
}

#[test]
fn scheduling_with_a_stale_token_is_inert() {
    struct StaleScheduler {
        inert_seen: bool,
        fired: Vec<TaskMsg>,
    }
    impl App for StaleScheduler {
        fn view(&mut self, _cx: &mut Cx<'_>) -> El {
            col().w(100.0).h(100.0)
        }
        fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
            if matches!(event, AppEvent::KeyDown { .. }) {
                let slot = TaskSlot::new();
                let token = slot.begin();
                slot.cancel();
                let id = cx.after_tagged(&token, Duration::from_millis(1), TaskMsg::Done);
                self.inert_seen = id == TimerId::INERT;
            }
            Update::None
        }
        fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
            if let Some(msg) = message.downcast_ref::<TaskMsg>() {
                self.fired.push(msg.clone());
            }
            Update::None
        }
    }
    let mut rt = Runtime::new(
        StaleScheduler {
            inert_seen: false,
            fired: vec![],
        },
        Size::new(100.0, 100.0),
    );
    let _ = rt.handle_app_event(keydown());
    assert!(rt.app().inert_seen, "stale scheduling must return INERT");
    let _ = rt.advance_timers(Duration::from_secs(1));
    assert!(rt.app().fired.is_empty());
}

#[test]
fn shutdown_is_idempotent_and_stops_the_frame_clock_for_messages() {
    let mut rt = Runtime::new(
        LateApp {
            fired: vec![],
            shutdown_seen: false,
        },
        Size::new(100.0, 100.0),
    );
    rt.shutdown();
    rt.shutdown();
    assert!(rt.is_shutdown());
    assert_eq!(rt.next_timer_in(), None, "pending timers are cleared");
    let _ = rt.advance_timers(Duration::from_secs(5));
    assert!(rt.app().fired.is_empty());
}

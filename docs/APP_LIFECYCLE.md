# Application lifecycle and task ownership (ADR, Phase 7a)

Decision: **the smallest explicit task model that makes stale results
impossible by construction** — an owner slot, a generation token,
tagged delivery through the existing `Cx::after` timer queue and
`WakeupSender` worker channel, and a terminal runtime shutdown gate.
There is no task runtime, no scheduler, no priority, and no
persistence (yet). If a future phase needs structured concurrency it
must justify it against this baseline with measured evidence
(`ZELO_EVOLUTION_PLAN.md` §9, `ZELO_VISION.md` §15).

## The problem this closes

Before Phase 7a an app could tag worker results with its own counter
and ignore stale ones by hand (the "stale-result recipe" in
`crates/zelo/tests/timers_tasks.rs`). That recipe was correct but
*opt-in per message*: forget one check and a late result mutates a
dead owner. And nothing stopped delivery after the platform
`Shutdown` event at all. Both holes are now closed in the runtime:

- tagged results are dropped **before** `App::on_message` when their
  token is stale;
- after shutdown, timers and worker messages never deliver again.

## States

| State | Entered by | Background delivery | Input |
|---|---|---|---|
| Running | `Runtime::new` | timers + wakeups deliver | normal |
| Close requested | window close (vetoable, `Cx::cancel_close`) | normal until the close is allowed | normal |
| Shutdown | `Runtime::shutdown()`, or platform `Shutdown` after the app's `AppEvent::Shutdown` dispatch | **terminal**: pending timers/workers dropped, new schedules inert | still dispatched if a frontend sends any (real platforms don't) |

Suspend/resume is **not** modelled, because the platform seam does not
exist yet (see "Known seam gaps" below). Window focus loss is
`AppEvent::FocusChanged(bool)` and clears runtime press/hover state;
it does not pause timers — the virtual clock keeps the deadlines an
app scheduled, which is the documented behaviour journeys rely on.

## Ownership and the token rule

One [`TaskSlot`] per logical owner (a screen, a panel, a search box).
The slot owns a generation counter; [`TaskSlot::begin`] bumps it and
returns a cheap, cloneable [`TaskToken`]. Exactly one token per slot
is current at any time:

- `begin()` again **supersedes**: the previous token goes stale.
- `cancel()` **cancels**: the live token goes stale. Calling it twice
  is safe (it bumps again; nothing becomes current by accident).
- **Dropping the slot cancels**: `self.panel = None` in the reducer
  that unmounts a subtree is a complete cancel-on-unmount. `TaskSlot`
  is deliberately not `Clone` — clone the token into messages, never
  the owner.
- `Runtime::shutdown()` cancels *every* owner at once by closing the
  delivery gates (see States).

The rule for app code: **a result may only mutate state through the
token it was tagged with, and the runtime checks that token at
delivery.** Workers may poll `token.is_current()` to stop early
(cooperative), but correctness never depends on them doing so.

## Delivery paths

| Path | API | Stale handling |
|---|---|---|
| Deferred timer (UI thread) | `Cx::after_tagged(&token, delay, msg)` | dropped at fire time; scheduling with a stale token returns `TimerId::INERT` |
| Worker thread / async task | `WakeupSender::send_tagged(&token, msg)` | dropped at drain time; sending with a stale token queues nothing |
| Untagged (legacy) | `Cx::after`, `WakeupSender::send` | delivered while running; dropped after shutdown |

Progress and errors are plain app message types carried by either
path — the token envelope is unwrapped by the runtime, so
`on_message` still receives the app's own `WorkerMessage` payload:

```rust
enum ExportMsg { Progress(u8), Failed(String), Done }

struct ExportPanel {
    slot: TaskSlot,          // owned by the panel; dropping the panel cancels
    token: Option<TaskToken>, // the token begin() issued; reused for every tick
    progress: u8,
    error: Option<String>,
}

impl ExportPanel {
    fn start(&mut self, cx: &mut Cx<'_>) {
        let token = self.slot.begin();            // supersedes any previous run
        self.token = Some(token.clone());
        cx.after_tagged(&token, Duration::from_millis(120), ExportMsg::Progress(20));
    }
    fn cancel(&mut self) { self.slot.cancel(); }  // idempotent
}

impl App for MyApp {
    fn on_message(&mut self, message: WorkerMessage, cx: &mut Cx<'_>) -> Update {
        // Only live-token messages arrive here; chain the next tick.
        if let Some(ExportMsg::Progress(pct)) = message.downcast_ref::<ExportMsg>() {
            self.panel.progress = *pct;
            if let Some(token) = &self.panel.token {
                // schedule the next increment with the same live token…
                cx.after_tagged(token, Duration::from_millis(120), ExportMsg::Progress(pct + 20));
            }
            return Update::Rebuild;
        }
        Update::None
    }
    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if matches!(event, AppEvent::Shutdown) {
            self.panel.slot.cancel(); // flush/cancel before the gate closes
        }
        Update::None
    }
}
```

A complete, compiling version of this pattern is the reference app's
Tasks screen (`crates/zelo/examples/reference/`); the guide recipe in
`docs/AGENT_APP_GUIDE.md` §4 is the minimal form.

## Close, shutdown, and veto interplay

- `CloseRequested` is unchanged: the app may veto with
  `cx.cancel_close()`. Allowing the close does not itself shut the
  runtime down in a headless run; the platform runner follows an
  allowed close with `Shutdown`, which does. Headless journeys that
  want the terminal state call `Runtime::shutdown()` or dispatch
  `PlatformEvent::Shutdown` (which dispatches `AppEvent::Shutdown`
  first, then closes the gates — the final event is still delivered).
- `shutdown()` is idempotent and clears both queues; `is_shutdown()`
  reports the state. `next_timer_in()` returns `None` afterwards, so
  frontends stop requesting frames for timers.

## Native and web

The seam lives in `zelo::Runtime`, so it is identical on native and
web: the wasm build compiles the same timer/wakeup/token code
(`cargo check -p zelo-web --target wasm32-unknown-unknown` is gated).
On web there are no worker threads in the current backend — timers
are the background path — and unmount drops the whole runtime
(`WebHandle::unmount`), which is stronger than cancellation: nothing
can deliver into a dropped runtime. What is **not** verified: a
browser session driving `shutdown()` (no browser harness runs the
reference app yet); the lifecycle tests run natively against the same
code path web compiles.

## Known seam gaps (stop-and-report items, not silently skipped)

1. **Suspend/resume**: `PlatformEvent` has no `Suspended`/`Resumed`
   variants and the winit backend does not forward them; `zelo-web`
   has no `visibilitychange` listener. Adding them is platform work
   outside the Phase 7 allow-list ("stop and ask first"). Until then:
   apps that need suspend semantics should treat `FocusChanged(false)`
   as a hint only — timers keep their deadlines.
2. **No automatic unmount hook** on the `App` trait: cancelling on
   unmount is the owner reducer dropping/cancelling its slot (the
   panel pattern above). A runtime `on_unmount(key)` hook tied to
   subtree removal was rejected for 7a as non-minimal; revisit trigger:
   a second app shape that needs it.
3. **Screen-reader announcements** for task progress/errors are the
   app's live-region composition (see `docs/COMPONENT_CONTRACTS.md`,
   toast/live-region row); no AT session has verified them (**NOT
   VERIFIED**).

## What is not provided

No task runtime, no spawn API, no join/handle futures, no priority
or fairness, no persistence across shutdown, no cross-app tokens.
`Cx::after` + `WakeupSender` + a `TaskSlot` per owner is the whole
model; threads, channels, and async executors stay the app's choice
behind `send_tagged`.

## Evidence

`crates/zelo/tests/app_lifecycle.rs` (9 tests): late timer/worker
after shutdown dropped; idempotent shutdown; tagged
progress/error/done delivery for a live owner; unmount-drop,
cancel + double-cancel, supersede; a real worker thread racing
unmount; stale-token scheduling inert. Unit tests for the slot/token
counter live in `crates/zelo/src/app/tasks.rs`. Mutants for this seam
are listed in `P7_REPORT.md` for a separate approved run; none were
run during development.

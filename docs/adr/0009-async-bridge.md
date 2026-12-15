# ADR 0009 — Async bridge: `TaskSlot::spawn` over the existing tagged path

**Status:** Accepted (Phase B, Task B7; amends the task's draft signature
in two recorded ways below).

## Context

Apps need fire-and-forget async work whose result lands in `on_message`.
Today that means hand-rolling a thread plus `WakeupSender::send_tagged`
(the reference app's export panel does exactly this), or abusing timers
for anything that is not really a timer. Vision §15 requires clear
ownership — "an operation must not unexpectedly update a component …
after its owner has been removed or the application shut down" — and
warns against "a massive task-orchestration framework when a smaller,
explicit task and cancellation model is sufficient". The existing model
(`TaskSlot` generations + tagged delivery + runtime drop of stale
results, `docs/APP_LIFECYCLE.md`) already provides exactly that; the
missing piece is only *driving* a future to completion.

## Decision

Add `TaskSlot::spawn` as a thin driver over that model — no new paradigm:

```rust
pub fn spawn<F, T>(&self, cx: &Cx<'_>, future: F) -> Result<TaskToken, ErrorCode>
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
```

Two recorded amendments to the task draft (`&mut self … -> TaskToken`):

1. **`&self`, not `&mut self`.** `begin`/`cancel` already take `&self`
   (the generation counter is interior-shared); `spawn` follows them so
   a slot behind a `RefCell` or in a child struct needs no extra plumbing.
2. **`Result<_, ErrorCode>`, not bare `TaskToken`.** Two failure modes
   need reporting instead of pretending success: threads that cannot
   start, and (below) targets with no executor. Both surface as
   `ErrorCode::SpawnFailed` (`ZELO-023`, new) so apps can show a state
   instead of hanging in "loading" forever.

Execution per target, std-only on desktop:

- **Desktop:** one OS thread per spawn running a minimal `block_on`
  (a `std::task::Wake` waker that unparks the thread; park-loop poll).
  The result is delivered with `WakeupSender::send_tagged(&token, out)`,
  so cancellation/supersede/shutdown drop it exactly like worker
  messages today. A panic while polling is caught (`catch_unwind`
  around `block_on`; the lints deny the `panic!` macro, not catching)
  and reported as a delivered `SpawnPanic` message instead of killing
  the worker thread silently; the default panic hook still prints.
- **wasm32:** `wasm_bindgen_futures::spawn_local` (already a workspace
  dependency via `zelo-web`, which uses it the same way), result sent
  through the same tagged path. A panicking future on wasm aborts to a
  JS exception instead — documented asymmetry; there is no unwind there.

Out of scope, deliberately: no executor choice, no task priorities, no
join handles (the token *is* the handle), no `tokio`/async-std
dependency, no cancellation of the future itself (dropping the result
is the contract, matching §15's smaller-model guidance).

## Consequences

- `recipe_async_load` shows both styles: tagged timers for delayed work,
  `spawn` for real futures.
- Thread-per-spawn is the desktop price; apps spawning thousands of
  futures should do their own pooling behind one tagged worker (the
  existing pattern still works). If that becomes common in practice,
  revisit with a small pool — not before.

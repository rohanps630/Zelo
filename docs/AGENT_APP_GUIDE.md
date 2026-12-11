# Building a personal Zelo app — note for coding agents

From an empty crate to a lean Zelo app you can verify headlessly.
CPU-first and deterministic: window painting == harness PNG painting.

## 1. Crate skeleton: lean by default, harness only for tests

```toml
[package]
name = "notes"
version = "0.1.0"
edition = "2024"

[dependencies]
# Framework only — no catalog, harness bridge, or GPU in the binary.
# The crate is not published yet, so use a path dependency on a checkout.
zelo = { path = "../zelo/crates/zelo", default-features = false }
# When published:
# zelo = { version = "0.10.0", default-features = false }

[dev-dependencies]
# Dev-only: enables `zelo::harness` + the Runtime bridge. Not in releases.
zelo = { path = "../zelo/crates/zelo", default-features = false, features = ["harness"] }
# When published:
# zelo = { version = "0.10.0", default-features = false, features = ["harness"] }
```

## 2. App shape: `view()` builds, `on_event()`/`on_action()` reduce

State lives in plain fields; `view()` builds the tree from state + `Theme`.
Controls painted from interaction state the view itself reads (via
`cx.state_of(..)`) rebuild on every hover; controls that don't are painted
declaratively and hover for free — see the habits below. Prefer state-free
widgets; reach for interaction state only when the *tree shape* truly
depends on it.

```rust
use zelo::prelude::*;

const SAVE: ActionId = ActionId::new("notes.save");

struct NotesApp {
    name: TextEdit,
    error: Option<String>,
}

impl Default for NotesApp {
    fn default() -> Self {
        Self {
            name: TextEdit::single_line().with_label("Name"),
            error: None,
        }
    }
}

impl App for NotesApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        col()
            .key("notes")
            .p(20.0)
            .gap(12.0)
            .child(text("Name"))
            .child(self.name.view_auto(&theme, true).key("name").w(280.0))
            .child(button_auto(&theme, "Save", ButtonVariant::Primary, true).action(SAVE))
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        // Route editing by identity (never by label): the field gets the
        // stable key "name" in `view()` below via `.key(..)` — here the
        // field element carries it through `field_with`'s control — and
        // `Cx::edit_text` owns the whole key map (Backspace, arrows,
        // selection, undo, clipboard, IME, repeats).
        if cx.focused_key() == Some(NodeKey::path(&["notes", "name"])) {
            let outcome = cx.edit_text(&mut self.name, &event);
            if outcome.changed {
                return Update::Rebuild;
            }
        }
        Update::None
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        if action == SAVE { /* validate; set self.error */ return Update::Rebuild; }
        Update::None
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut options = WindowOptions::default();
    options.title = "Notes".to_owned();
    options.size = Size::new(1100.0, 740.0);
    Ok(zelo::run(options, NotesApp::default())?)
}
```

Widget habits worth copying:

- **State-free first (`*_auto`, `view_auto`), styled on purpose.** Every
  control exists in two dialects: the styled/bare form takes an
  `InteractionState` you resolve in `view()` (`cx.state_of(..)`), and the
  `*_auto` form takes plain app state (`on`, `checked`, `enabled`) and
  paints hover/press/focus declaratively — hover then repaints one node
  instead of rebuilding `view()`. Use `*_auto` unless the tree shape
  genuinely depends on interaction state (springs, drags). Mixed views
  are fine: the fast path is per control, so a state-reading control
  only rebuilds itself. (`button_auto`/`checkbox_auto`/`toggle_auto`/
  `slider_auto`/`select_auto`/`table_auto`/`tree_auto`/… — the whole
  family is in the prelude.) The bare `text_input`/`textarea` helpers are
  state-free (`view_auto` underneath): focus rings and the caret paint
  declaratively when the field holds focus. And `button_auto`'s older
  3-arg form is gone, `enabled` is explicit.
- **Activation has one reducer.** Give a control an `.action(ID)` and
  handle it in `on_action` (pointer, keyboard, and assistive tech all
  funnel there). The alternative — `.key(..)` plus matching
  `AppEvent::Activate` in `on_event` — is for controls without actions.
  Pick one per control, never both.
- **`field_with(&theme, label, required, control, helper, error)`** renders
  label row + control + exactly one of error line (announced
  `"{label}: {message}"`) or helper text, and gives the control `label` as
  its accessible name (helper and error text both link as its
  description). Route editing by the control's `.key(..)` +
  `cx.focused_key()` — never by label string, which two same-label fields
  would conflate.

### Keyboard patterns the runtime owns

Radio groups, tab strips, menus, lists, trees, and table rows get
WAI-ARIA-style arrow/Home/End movement, roving Tab stops (one stop per
group), list typeahead, and Escape-as-`AppEvent::Dismiss` for the
topmost dialog/menu scope — no per-widget key code. Held keys repeat as
`AppEvent::KeyRepeat` (activation never fires on repeats; editing and
traversal treat repeats like presses via `Cx::edit_text`).

## 3. The visual self-review loop (5 lines)

After any layout/paint/widget change, audit every viewport, assert clean,
and *look at the PNGs*. For a whole-app verdict without PNGs, use
`zelo_harness::sweep(factory, &ViewportSpec::STANDARD, settle_frames)` —
the same accounting `zelo check` runs over the catalog. Invariants catch clipping/overlap/contrast/
zero-size/offscreen-focus mechanically; the PNG catches everything else —
alignment, spacing, "this looks broken" — that a human sees in 200 ms and
no assertion does.

```rust
use std::path::Path;
use zelo::harness::{Agent, ViewportSpec};

let mut agent = Agent::new(zelo::Runtime::new(NotesApp::default(), Size::new(1100.0, 740.0)), 2.0);
let reports = agent.audit_viewports("notes-home", Path::new("artifacts/audit"), &ViewportSpec::STANDARD)?;
for report in &reports {
    assert!(report.is_clean(), "{}: {:?}", report.viewport_name, report.violations);
}
```

That writes `notes-home-desktop.png/.json` and `notes-home-compact.png/.json`
(1100×740 and 360×640, both @2.0). Each JSON sidecar carries the violations
plus the full semantic tree (roles, labels, bounds) — read it when a
viewport fails instead of guessing. Then review the PNGs like a user:
nothing clipped or overlapping, focus visible, text legible at compact
width. Fix, re-run, re-view until clean *and* boring.

Loop notes:

- Looping animation never goes quiescent: `agent.set_paused(true)` first.
- Script interactions on the same agent (`click_label`, `type_text`, ...)
  and audit the *resulting* state — error/empty states break layout first.
  `agent.check_invariants()` gives the same violations without files.
- Custom sweeps: pass your own `&[ViewportSpec::new("tablet", Size::new(768.0, 1024.0), 2.0)]`.

## 4. Background work with ownership: slots, tokens, cancellation

Full decision record: `docs/APP_LIFECYCLE.md`. The recipe fits on one
screen: one `TaskSlot` per owner, tagged delivery, cancel by dropping
or cancelling the slot. The runtime drops stale results *before*
`on_message`, so a late worker result can never mutate an unmounted
screen or a shut-down app — no hand-rolled token checks.

```rust
use std::time::Duration;
use zelo::prelude::*;

// Progress/error payloads are plain app types; the runtime unwraps
// the token envelope, so on_message sees exactly these.
enum ExportMsg { Progress(u8), Failed(String), Done }

struct Panel {
    slot: TaskSlot,                 // owned by the panel
    token: Option<TaskToken>,       // kept for chaining ticks
    progress: u8,
    error: Option<String>,
}

impl Panel {
    fn start(&mut self, cx: &mut Cx<'_>) {
        let token = self.slot.begin();       // supersedes any previous run
        self.token = Some(token.clone());
        cx.after_tagged(&token, Duration::from_millis(120), ExportMsg::Progress(20));
    }
    fn cancel(&mut self) { self.slot.cancel(); }  // idempotent; double-cancel is safe
    fn tick(&mut self, cx: &mut Cx<'_>, next: ExportMsg) {
        // Chain the next step with the same live token. If the panel
        // was cancelled meanwhile, after_tagged is inert and nothing
        // is queued — and any already-queued message is dropped at
        // delivery instead.
        if let Some(token) = &self.token {
            cx.after_tagged(token, Duration::from_millis(120), next);
        }
    }
}

// In the app:
// - on_message: downcast ExportMsg, update progress/error, chain tick.
// - leaving the screen: `self.panel = None` — dropping the slot
//   cancels it. *That* is cancel-on-unmount; there is no teardown
//   hook to remember.
// - AppEvent::Shutdown: `self.panel.slot.cancel()` to flush before
//   the runtime gate closes (the platform closes it right after
//   dispatching Shutdown; queued results never deliver afterwards).
// - Worker threads: clone the WakeupSender + token, then
//   `sender.send_tagged(&token, msg)`; poll token.is_current() in the
//   worker only as an optimisation — delivery is rechecked anyway.
```

Key discipline that makes identity routing work in forms (also see
`docs/COMPONENT_CONTRACTS.md`): `field_with` wraps its control in a
column it owns, so a control's `NodeKey` path runs through that
wrapper. Key **every** ancestor — root, screen, the wrapper
(`field_with(...).key("name-field")`), and the control
(`.key("name")`) — then route with
`cx.focused_key() == Some(NodeKey::path(&["app", "settings", "name-field", "name"]))`.
An unkeyed ancestor inserts a positional segment and the path stops
matching.

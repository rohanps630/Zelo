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

Both shapes are valid; pick by what the crate is. The two-line form
above keeps the harness bridge (and its PNG/arboard-adjacent stack)
out of release binaries — use it for a shipped app whose tests drive
the runtime headlessly. A single dependency with the feature on,
`zelo = { path = "../zelo/crates/zelo", features = ["harness"] }`, is
the simpler skeleton for a binary or test-harness crate that *is* the
verification driver (it is what the Phase 10 build-off scratch app
used): one line, `zelo::harness` always available, at the cost of
linking the harness into that binary. Do not enable `catalog` the
same way unless you actually want the 32-page demo app linked.

Fastest start: `zelo new <name>` (in `zelo-cli`) scaffolds exactly this
skeleton — lean `default-features = false` app, `harness` in
dev-dependencies, an empty `[workspace]` table so it builds anywhere,
plus smoke/verify/inspect test suites and a starter `AGENTS.md`. Use
`--dep path` (default) against a local checkout, or `--dep git` to pin
the framework repository at the current `HEAD` for CI. The generated
`AGENTS.md` carries the loop (edit → `cargo test` → run
`cargo test --test verify -- --nocapture` and read the report at
`VerifyReport::output_dir` (`target/zelo-verify/<sanitized-name>-<hash>/report.json`,
printed by the test) → look at the PNGs beside it), the five
rules below, and where the API brief and error codes live.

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
            .child(self.name.view_auto(&theme, true).w(280.0))
            .child(button_auto(&theme, "Save", ButtonVariant::Primary, true).action(SAVE))
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        // `edit_field` edits only the focused field: the `TextEdit`'s
        // instance id does the routing, so same-label fields never conflate
        // and no `.key(..)` or ancestor key path is needed. This one line
        // covers Backspace, arrows, selection, undo, clipboard, IME and
        // repeats. (`cx.focused_key()` + `cx.edit_text` still works for
        // apps that key their fields explicitly.)
        cx.edit_field(&mut self.name, &event).into()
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

- **State-free (`*_auto`, `view_auto`) is the prelude surface.** Every
  control's public form takes plain app state (`on`, `checked`,
  `enabled`) and paints hover/press/focus declaratively — hover then
  repaints one node instead of rebuilding `view()`. Since ADR 0011 the
  baked forms that take an `InteractionState` you resolve in `view()`
  (`cx.state_of(..)`) live in `zelo_kit` only, for the catalog's state
  specimens; reach for one by `zelo_kit::` path only when the tree shape
  genuinely depends on interaction state (springs, drags). Mixed views
  are fine either way: the fast path is per control, so a state-reading
  control only rebuilds itself. (`button_auto`/`checkbox_auto`/
  `toggle_auto`/`slider_auto`/`select_auto`/`table_auto`/`tree_auto`/…
  — the whole `*_auto` family is in the prelude.) The bare
  `text_input`/`textarea` helpers are
  state-free (`view_auto` underneath): focus rings and the caret paint
  declaratively when the field holds focus. And `button_auto`'s older
  3-arg form is gone, `enabled` is explicit.
- **Activation has one reducer.** A control that carries data (a row id,
  a command) gets `.on_press(Msg::Delete(id))` and you handle it in
  `on_message` — pointer, keyboard and assistive tech all deliver the
  same typed payload, and element messages always rebuild once (D2).
  Payload-less controls can use `.action(ID)` + `on_action` instead.
  Never both on one control (`ZELO-015` reports it, the message wins);
  `.key(..)` + `AppEvent::Activate` matching is the fallback for controls
  with neither.
- **`field_with(&theme, label, required, control, helper, error)`** renders
  label row + control + exactly one of error line (announced
  `"{label}: {message}"`) or helper text, and gives the control `label` as
  its accessible name (helper and error text both link as its
  description). Route editing with
  `cx.edit_field(&mut self.field, &event).into()` — the `TextEdit`
  instance id decides, so two same-label fields never conflate and no key
  is needed.
- **Ambient theme via `cx.theme()`.** Override `App::theme()` once
  (default `Theme::dark()`); every handler context carries the copy, so
  `let theme = *cx.theme();` replaces threading `&Theme` by hand.
  Widgets still take `&Theme` explicitly — pass `cx.theme()` (or the
  copy) to them. There is no automatic light/dark following yet.

### Keyboard patterns the runtime owns

Radio groups, tab strips, menus, lists, trees, and table rows get
WAI-ARIA-style arrow/Home/End movement, roving Tab stops (one stop per
group), list typeahead, and Escape-as-`AppEvent::Dismiss` for the
topmost dialog/menu scope — no per-widget key code. Held keys repeat as
`AppEvent::KeyRepeat` (activation never fires on repeats; editing and
traversal treat repeats like presses via `Cx::edit_field` — and
`Cx::edit_text` for explicitly key-routed fields).

Combobox precision (Phase 10 build-off): opening the panel is not
enough for arrow navigation — arrows act on the roving `MenuItem`
rows **once focus is inside the panel** (a row holds the roving stop),
not while focus sits on the trigger alone. Journey scripts must
therefore open the panel *and* move focus into it (click/Tab into a
row, per the runtime's roving stop) before pressing arrows;
`docs/COMPONENT_CONTRACTS.md` §Select/combobox states the same
contract.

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

Rustdoc note: `zelo::harness` is a re-export of the separate
`zelo-harness` crate, so the `Agent` page does **not** appear in a
`cargo doc -p zelo` tree alone. Build the harness docs explicitly —
`cargo doc -p zelo-harness` (or `cargo doc --workspace`) — and read
`Agent`/`ViewportSpec`/`check_invariants` there; the facade docs
cover `App`/`Cx`/widgets/prelude.

That writes `notes-home-desktop.png/.json` and `notes-home-compact.png/.json`
(1100×740 and 360×640, both @2.0). Each JSON sidecar carries the violations
plus the full semantic tree (roles, labels, bounds) — read it when a
viewport fails instead of guessing. Then review the PNGs like a user:
nothing clipped or overlapping, focus visible, text legible at compact
width. Fix, re-run, re-view until clean *and* boring.

Loop notes:

- **Pump frames first.** `Agent::new` mounts the runtime but the
  arena is not laid out until frames run, so `check_invariants()`
  (and label lookups) are meaningless on a fresh agent. Step 0 of
  every journey is `agent.frame()` — or `agent.wait_until_quiescent(n)`
  / `agent.settle(...)` where available — then assert/audit, then
  interact and re-pump after each state-changing step.
- Looping animation never goes quiescent: `agent.set_paused(true)` first.
- Script interactions on the same agent (`click_label`, `type_text`, ...)
  and audit the *resulting* state — error/empty states break layout first.
  `agent.check_invariants()` gives the same violations without files.
- **`click_label` needs an unambiguous label.** When a label row and
  its control (or two same-label controls) share a name,
  `click_label` fails as ambiguous by design. In verification
  scripts, target by identity instead: give the control `.key(..)`
  and drive it through key-based routing/focus
  (`cx.focused_key()` patterns in the app under test), or use
  `click_label_nth(label, n)` / role-aware targeting when exactly
  one visible row carries the label you mean. Do not script
  journeys that depend on label-clicking an ambiguous label.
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

Key discipline for forms: `cx.edit_field(&mut self.field, &event)` routes
by the `TextEdit` instance id stamped on the painted node, so it works
under any ancestors — keyed or not — and wrapping a control in
`field_with` changes nothing. The older `cx.focused_key()` +
`cx.edit_text` routing still works, but there `field_with`'s wrapper
column is part of the path: key **every** ancestor — root, screen, the
wrapper (`field_with(...).key("name-field")`), and the control
(`.key("name")`) — then match
`cx.focused_key() == Some(NodeKey::path(&["app", "settings", "name-field", "name"]))`.
An unkeyed ancestor inserts a positional segment and the path stops
matching.

## 5. The reference app: the patterns, assembled

`crates/zelo/examples/reference/` is a complete multi-screen app on
the public API only (no catalog imports): a validated settings form,
a 1,000-row keyed table, a confirm dialog, a command palette, a task
panel, and a toast — run it windowed, or script it headlessly:

```bash
cargo run -p zelo --example reference                              # windowed (manual smoke)
cargo run -p zelo --example reference -- --headless all            # journeys + PNGs
cargo run -p zelo --example reference -- --headless records --png-dir artifacts/reference
```

Per-pattern pointers (full contracts: `docs/COMPONENT_CONTRACTS.md`):

- **Settings form** (`screens.rs::settings_view`): `field_with`
  around `TextEdit::view_auto` controls keyed at every ancestor (the
  §4 key note), pure validators (`required`/`email_basic` via
  `first_error`) gated on a `save_attempted` flag so errors appear on
  submit and then clear live. A success writes a summary line and
  raises the toast. At ≥720px the form splits from a live summary
  pane (`split_pane_auto`, handle stepped by keyboard or dragged);
  below that the summary collapses away.
- **Validation errors are semantics, not just paint**: `field_with`
  marks the control `invalid`/`required` and links the error as its
  description; the error line is a polite live region.
- **1,000-row table** (`screens.rs::records_view`): don't feed
  `table_auto` 1,000 rows — sort your own keyed records, mount only
  `VirtualList::visible_range()` rows keyed by **data id**, keep
  selection by id, and let roving dispatch `Step` (or handle arrows
  in the reducer) when focus walks rows. Column set follows
  `cx.viewport` (Kind drops below 560px). Arena size stays
  viewport-bound: the journey asserts it.
- **VirtualList minimal shape**: `VirtualList` owns the range and
  the clamping; the app mounts only the visible rows inside a
  clipped viewport and offsets them by the lead:

  ```rust
  let mut list = VirtualList::new(total_rows, ROW_H);
  list.set_viewport_height(viewport_h);
  let range = list.visible_range();
  let lead = list.lead_offset();
  let rows: Vec<El> = range.map(|i| row_for(&records[i]).key(i)).collect();
  col().h(viewport_h).overflow(Overflow::Hidden)
      .child(col().scroll_offset(lead).children(rows))
  ```

  Wheel/keys update state with `list.scroll_by(..)` /
  `scroll_to_offset(..)` / `scroll_to_index(..)`; the trailing
  extent is `list.total_height()` — no trailing spacer element is
  mounted (the catalog's 100k-row page uses exactly this shape).
- **Confirm dialog with focus return**: dialog content in the view
  plan (`dialog(...)`, Dialog role traps Tab, Escape arrives as
  `AppEvent::Dismiss`). On every close path (Escape, Cancel,
  Confirm — one shared `close_confirm`) restore focus to the
  trigger it was opened from: locate the trigger's `NodeId` by
  scanning the public `cx.arena` for the visible, focusable,
  enabled node carrying the key you recorded at open time, then
  call `cx.focus_node(Some(id))` — the exact recipe the reference
  app's `focus_label` helper (`state.rs`) uses. (`focus_node` also
  dirties the previous holder `PAINT`, so the old ring clears.)
  Keep the trigger enabled after confirm (selection moves to the
  successor record) or focus has nowhere allowed to land.
- **Command palette** (`screens.rs::palette_view`): `init` binds
  `KeyChord::primary(Key::Character('k'))`; opening sets a
  pending-focus flag retried at the top of `on_event`/`on_tick`
  until the field mounts and takes focus (a sleeping frontend never
  pumps the mounting frame otherwise). Arrows/Enter are the app's
  (the field keeps focus; rows are non-focusable), Escape is the
  runtime's `Dismiss` — both close paths restore the trigger.
- **Toast**: `toast_auto` plus an untagged `Cx::after` expiry; the
  pill dismisses by its fixed `"Dismiss toast"` label (single-toast
  pattern — see the contract table's toast row). It never steals
  focus.
- **Theme switch**: one `dark: bool` in app state; `theme()` picks
  `Theme::dark()/light()` per frame and `background()` returns the
  same theme's `bg` (forgetting the override clears the canvas to
  the dark colour under a light UI).
- **Responsive shell**: breakpoints are pure functions of
  `cx.viewport` in `view()` (resize already rebuilds): <560px stacks
  the header, wraps its controls, drops table columns, and drops
  the summary pane; ≥720px allows the split. Verify with the §3
  loop at 320 and 1280 in both themes — the reference journeys do
  exactly this and assert zero invariant violations at each stop.
- **Clicks focus**: a primary press focuses the pressed control in
  the runtime (Phase 7a), so click-then-type and click-then-arrow
  journeys need no Tab preamble; caret placement inside a field on
  press is still the app's `TextEdit::pointer_down` recipe.

A windowed run of the reference app is a manual smoke check; the
headless journeys are the automated evidence (state/focus/semantics
assertions plus PNGs a human reviews). Screen-reader behaviour of
all of the above is NOT VERIFIED — see `docs/ACCESSIBILITY.md`.

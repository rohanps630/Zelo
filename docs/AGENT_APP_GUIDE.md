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
# (Locally: swap `version` for `path = "../zelo/crates/zelo"`.)
zelo = { version = "0.7.0", default-features = false }

[dev-dependencies]
# Dev-only: enables `zelo::harness` + the Runtime bridge. Not in releases.
zelo = { version = "0.7.0", default-features = false, features = ["harness"] }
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
            .p(20.0)
            .gap(12.0)
            .child(field_with(
                &theme,
                "Name",
                true,
                self.name.view_auto(&theme, true).w(280.0),
                Some("Shown on your card"),
                self.error.as_deref(),
            ))
            .child(button_auto(&theme, "Save", ButtonVariant::Primary, true).action(SAVE))
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        // Typed text goes nowhere unless the app routes it: the runtime
        // delivers AppEvent::Text/ImePreedit, your focused TextEdit eats.
        if cx.focused_label().as_deref() == Some("Name") {
            match event {
                AppEvent::Text(text) => {
                    self.name.insert(&text);
                    return Update::Rebuild;
                }
                AppEvent::ImePreedit { text, cursor } => {
                    self.name.set_preedit(text.as_deref(), cursor);
                    return Update::Rebuild;
                }
                _ => {}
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
  family is in the prelude.) Two traps: bare `text_input`/`textarea`
  always render unfocused — use `edit.view_auto(theme, enabled)`; and
  `button_auto`'s older 3-arg form is gone, `enabled` is explicit.
- **Activation has one reducer.** Give a control an `.action(ID)` and
  handle it in `on_action` (pointer, keyboard, and assistive tech all
  funnel there). The alternative — `.key(..)` plus matching
  `AppEvent::Activate` in `on_event` — is for controls without actions.
  Pick one per control, never both.
- **`field_with(&theme, label, required, control, helper, error)`** renders
  label row + control + exactly one of error line (announced
  `"{label}: {message}"`) or helper text, and gives the control `label` as
  its accessible name. Give the underlying `TextEdit` the same label
  (`.with_label(..)`) so typed-text routing by `cx.focused_label()`
  finds it — the sample above does exactly that.

## 3. The visual self-review loop (5 lines)

After any layout/paint/widget change, audit every viewport, assert clean,
and *look at the PNGs*. Invariants catch clipping/overlap/contrast/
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

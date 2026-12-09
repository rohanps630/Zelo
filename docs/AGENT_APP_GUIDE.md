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
zelo = { version = "0.7", default-features = false }

[dev-dependencies]
# Dev-only: enables `zelo::harness` + the Runtime bridge. Not in releases.
zelo = { version = "0.7", default-features = false, features = ["harness"] }
```

## 2. App shape: `view()` builds, `on_event()`/`on_action()` reduce

State lives in plain fields; `view()` is a pure function of state + `Theme`.

```rust
use zelo::prelude::*;

const SAVE: ActionId = ActionId::new("notes.save");

struct NotesApp {
    name: TextEdit,
    error: Option<String>,
}

impl Default for NotesApp {
    fn default() -> Self {
        Self { name: TextEdit::single_line(), error: None }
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
                text_input(&self.name, &theme).w(280.0),
                Some("Shown on your card"),
                self.error.as_deref(),
            ))
            .child(button_auto(&theme, "Save", ButtonVariant::Primary).action(SAVE))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update { Update::None }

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

Two widget habits worth copying:

- **`button_auto`** is state-free: hover/press/focus paint via declarative
  interaction styles, so hover repaints one node instead of rebuilding
  `view()`. Don't read interaction state in `view()`.
- **`field_with(&theme, label, required, control, helper, error)`** renders
  label row + control + exactly one of error line (announced
  `"{label}: {message}"`) or helper text, and gives the control `label` as
  its accessible name.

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

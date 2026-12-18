# Migrating

## 0.10.0 → next (unreleased)

The crate version has not been bumped yet — publishing decides that. Every
change below is **additive** except the D2 rebuild semantics, which is a
behaviour change you should re-check (extra rebuilds are possible, never
missing ones), and `bench_app`'s fallible return (A13, below). No existing
API was removed or renamed.

### Element messages always rebuild (D2) — behaviour change

A message delivered from a control now rebuilds exactly once after
`App::on_message`, whatever the handler returned. Worker and timer
messages keep explicit `Update` semantics.

```rust
// Before: forgetting Rebuild here silently kept the old frame.
fn on_message(&mut self, m: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
    if m.downcast_ref::<Msg>() == Some(&Msg::Bump) {
        self.count += 1;
        return Update::Rebuild;
    }
    Update::None
}

// After: same code works; the rebuild is guaranteed for element
// messages, and `Update::None` is the honest answer for handlers that
// only record state. Nothing to change unless you relied on an element
// message NOT rebuilding (then deliver it as a worker/timer message).
```

### `on_event` is now optional (D9)

Only `view()` is required. Handlers you don't override get defaults
(`on_event`/`on_action`/`on_message` return `Update::None`), and
`#[must_use]` on `Update`/`EditOutcome` warns when one is dropped.
Deleting a boilerplate `on_event` that returned `Update::None` is safe.

### Field binding: `edit_field` replaces key routing (D3)

```rust
// Before: key every field and every ancestor, route by focused_key.
if cx.focused_key() == Some(NodeKey::path(&["settings", "name-field", "name"])) {
    let outcome = cx.edit_text(&mut self.name, &event);
    if outcome.changed { return Update::Rebuild; }
}

// After: the TextEdit instance id does the routing; no keys needed.
return cx.edit_field(&mut self.name, &event).into();
```

`focused_key` + `edit_text` still work unchanged. `ZELO-006` guidance now
points at `edit_field` first. Note a `TextEdit` clone keeps its id, and
an edit constructed inside `view()` gets a fresh id per frame — keep
edits in app state.

### Ambient theme: `cx.theme()` (D4)

```rust
// Before:
let theme = Theme::dark();
self.name.view_auto(&theme, true)

// After: override once, read everywhere.
impl App for MyApp {
    fn theme(&self) -> Theme { if self.dark { Theme::dark() } else { Theme::light() } }
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        self.name.view_auto(&theme, true)
    }
}
```

The default `App::theme()` is `Theme::dark()` and `App::background()`
follows it, so existing apps are unaffected.

### Typed payloads: `on_press` replaces payload-less actions (D1/D15)

```rust
// Before: encode the row in a key string, decode it in on_event.
button("Delete").key(row_id).action(DELETE)
// ... AppEvent::Activate { key, .. } => parse key ...

// After: the payload travels with the press.
button("Delete").on_press(RowMsg::Delete(row_id))
// ... in on_message: message.downcast_ref::<RowMsg>() ...
```

Declaring both `.action(..)` and `.on_press(..)` on one control is now
reported (`ZELO-015`, once) and the message wins. `on_press` also makes
the node focusable and gives it Button semantics when it has no role, so
keyboard/assistive activation comes for free.

### Conditional builders and window setup (D5/D6)

```rust
el.when_some(maybe_error, |el, err| el.child(text(err)))
let options = WindowOptions::new("Notes").size(560.0, 420.0).min_size(480.0, 360.0);
```

### New error codes

`ZELO-014` runtime notice (fallback), `ZELO-015` action+message conflict,
`ZELO-016` positional identity shift (debug warning), `ZELO-017`…`022`
harness invariant kinds (zero-sized visible, offscreen focus, overlapping
targets, clipped by parent, low contrast, text overflow). See
`docs/ERRORS.md`. Codes are additive and never renumbered; classifying
helpers (`ErrorCode::from_runtime_message`) cover the new runtime strings.

### Diagnostics, source locations, verification (additive)

- `Runtime::diagnostics()` / `diagnostics_dropped()` and
  `App::on_diagnostic` (default no-op) expose the per-frame diagnostic
  list; debug builds attach construction sites (`Node::source()`).
- `zelo_harness::verify_app(factory, &VerifyOptions)`,
  `assert_snapshot(agent, name, dir)`, `check_invariants_located` +
  `report_json`, and `zelo::harness::inspect(agent, topic)` are new.
- `zelo new <name>` scaffolds the lean skeleton (see README Quick start);
  `zelo api` regenerates `docs/API_BRIEF.md`.
- `MotionRegistry::active_nodes()` is new in `zelo-core`.

## Phase B additions (still unreleased)

- **OS appearance:** `cx.prefers_dark()` tracks `ThemeChanged` reports
  (dark until reported); `Theme::for_dark(bool)` picks the ramp. No
  automatic switching — apps flip their own `App::theme` override.
- **`TaskSlot::spawn`:** drive a future on a worker thread (desktop) or
  `spawn_local` (wasm); results arrive through the tagged path, panics
  arrive as `SpawnPanic`, start failures report `ZELO-023`.
- **Text direction:** `Direction` (new prelude export, pin 206 → 207)
  and `El::text_direction(..)` mirror row/grid flow with inheritance;
  physical padding is unchanged.
- **Anchored overlays:** `El::anchor(key, OverlaySide)` self-sizes and
  clamps after layout (ADR 0010); caller-sized forms are unchanged.
- **Tooling:** `bench_app` harness benchmarking, `zelo bundle`
  (minimal unsigned `.app`), and `zelo new --web` (experimental web
  crate). `zelo bundle` and `zelo new --web` changed no existing shape;
  `bench_app` changed its return type (A13) — see below.

### `bench_app` is now fallible (A13) — signature change

`bench_app(factory, &options)` returns `Result<BenchReport, HarnessError>`,
so a failed or unsettled target is an error instead of a normal-looking
timing report.

```rust
// Before
let report = bench_app(factory, &options);
// After
let report = bench_app(factory, &options)?;
```

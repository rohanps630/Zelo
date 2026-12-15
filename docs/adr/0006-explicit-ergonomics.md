# ADR 0006 — Explicit ergonomics: "as easy as React", without the hidden state

**Status:** Accepted (Phase A of the ergonomics run; amends nothing,
adds `El::on_press`, `Cx::edit_field`, `App::theme`, `Diagnostic`).

## Context

The explicit, app-owned model is the reason Zelo is predictable: one app
struct, one `view`, reducers that return `Update`, and every piece of
state visible in a field. That model stays. What was hard was the
ceremony around it, and the ceremony hurt humans and agents in the same
places:

1. `ActionId` is a `&'static str` with no payload. A delete button per
   list row forced the app to encode the row into the key string and
   match on `AppEvent::Activate` keys, which is stringly typed routing by
   another name.
2. Text fields required `cx.focused_key() == Some(NodeKey::path(&[..every
   ancestor..]))`. Renaming or re-parenting any ancestor broke the field
   silently: no compile error, no runtime error, just a field that stops
   editing.
3. Forgetting `Update::Rebuild` in a handler silently did nothing. The
   bug produced no diagnostic, so the first symptom was a dead button.
4. `Theme` was rebuilt inside every `view()` and again in `background()`,
   so the app carried a policy (which theme) inside its render code.
5. There was no conditional builder, no project template, and no guide
   for people arriving from React — the largest pool of new users.

The same five gaps cost an AI agent context and rework: it has to read
80 KB of prose to learn the surface, and the two most common mistakes
(3, and a wrong field key) are silent.

## Decision

Implement D1–D16 from `prompts/claude-ergonomics-react-ease.md`:

### D1 — typed element messages

`El::on_press<M: Clone + Send + Sync + 'static>(msg: M)`. On activation
the runtime delivers a fresh clone to `App::on_message` as the existing
`WorkerMessage`; apps downcast. Storage is a type-erased cloneable
factory on `zelo_core::Node` (`Arc<dyn Fn() -> Box<dyn Any + Send> + Send
+ Sync>` newtype, std only). Reconcile replaces it every rebuild and
never counts it as a change. Disabled or invisible controls never
deliver. `.action(..)` and `.on_press(..)` are mutually exclusive; both
set means the message wins and `ZELO-014` is reported once.

### D2 — element messages rebuild once

After `on_message` handles an element message the runtime schedules
exactly one rebuild, regardless of the returned `Update`. Worker and
timer messages keep explicit `Update` semantics; the runtime tracks the
message source internally. This is the one behaviour change that
contradicts "you always return `Rebuild`", and it is scoped: only
messages that came from an element in this frame's tree.

### D3 — field binding without key paths

Each `TextEdit` carries a process-wide instance id, assigned at
construction, preserved by `Clone`. `view_auto` stamps it on the node
that takes focus. `Cx::edit_field(&mut TextEdit, &AppEvent)` edits only
when the focused node carries that id, so a field is wired with one line
and cannot break when an ancestor key changes. `Cx::edit_text` and
`focused_key` stay for the old path; `ZELO-006` documents the
migration.

### D4 — ambient theme

`App::theme(&self) -> Theme` defaults to `Theme::dark()`. The runtime
copies it into `Cx` when building a context for `view` and every
handler; `cx.theme()` returns it. `App::background()` defaults to
`self.theme().bg`. Widgets keep their explicit `&Theme` parameter
because `zelo-kit` cannot see `Cx`.

### D5–D6 — conditional builders and window setup

`El::when` / `El::when_some`, and `WindowOptions::new(title).size(..)`,
so a `main` is one expression.

### D7 — composition is a pattern, not a trait

Rule of three: no `Component` trait until three independent child
widgets need one. A child is a plain struct with `view(&self, &Theme) ->
El` and `update(&mut self, Msg)`, communicating with the parent only
through `on_press` messages. Two instances carry an instance id in the
message.

### D8 — scope fence

No hooks, no signals, no global store, no hot reload, no multi-window,
no web-specific API changes. `zelo-web` keeps compiling.

### D9–D16 — agent ergonomics

`view` is the only required method; `Update` and `EditOutcome` are
`#[must_use]`; `App` carries a `#[diagnostic::on_unimplemented]` note
naming the fix.

Elements remember where they were constructed (`#[track_caller]` on the
constructors, `&'static Location` in a debug-only `Node` field) so
diagnostics can say `file:line:col`. A `Diagnostic { code, message, node,
at, fix }` lives in `zelo-core` and is shared by the runtime
(`note_once` now appends to a capped, deduplicated list), the harness
(`check_invariants_located`, `report_json`) and the CLI (`zelo inspect`
adds `at`). `App::on_diagnostic` hands new entries to the app after the
frame, never during `view` or paint.

`zelo_harness::verify_app` sweeps widths × themes × DPRs and asserts
invariants, accessible names and Tab reachability in one call.
`zelo api` generates `docs/API_BRIEF.md` (hard budget 24 KB) from the
real surface, drift-tested like the component manifest; `docs/llms.txt`
is a 15–30 line index for agents.

**Why this is agent ergonomics and not an agent subsystem.** Vision
§3.5 and §19 ask for clear APIs, diagnostics, generated references and
inspection — facts an agent can read, not a runtime that guesses. There
is no agent module, no prompt injection, and no new instruction file
beyond a generated brief and an index; a human reads the same two files.

## Why this is not hooks

Vision §5 and §20 keep hooks and hidden reactive stores rejected. D1–D16
change nothing about where state lives: it is still a field on the app
struct, messages are plain owned values, and every rebuild is still
explicit in the reducer's return type. `on_press` is a typed
`ActionId`, not a subscription; `edit_field` reads a focus id the app
already owns; the ambient theme is a `Copy` value the app returns, not
a provider tree. There is no effect graph and nothing runs during
`view`.

## Consequences

- D2's auto-rebuild is a deliberate exception to "return `Rebuild`".
  It costs one rebuild per element message, which
  `docs/PERFORMANCE.md` already accepts as cheap; it buys the removal of
  the most common silent bug.
- `Node` grows two fields (message factory, edit id) plus a debug-only
  location. Sizes are recorded in the progress file; the manifest stays
  pinned and none of the three appear in semantic JSON or goldens.
- The prelude gains `Diagnostic` and `WindowOptions::new`; the prelude
  pins are updated deliberately in the same commits.
- `TextEdit` ids are process-wide and stable per instance, so cloning a
  `TextEdit` gives two handles on one field. This is documented and is
  the intended way to build a reusable field wrapper.

## Rejected alternatives

- **Hooks / `use_state` / signals.** Rejected direction (vision §5,
  §20); they make state lifetime implicit exactly where Zelo's value is
  that it is explicit.
- **`El<Msg>` generics.** Type-safe in theory, but the message type
  would ripple through all constructors, the widget suite, the catalog
  and the frozen component manifest for no benefit over a `downcast` at
  one handler site.
- **Auto-rebuild on every event.** It would hide the worker/timer
  contract and make "no rebuild" impossible to express; D2 is limited to
  element-originated messages.
- **A `Component` trait now.** Rule of three: one composition example
  does not justify a trait, and a premature trait would freeze the wrong
  shape into the public surface.

# Structured error codes

Common framework mistakes map to stable `ZELO-NNN` codes
(`zelo::app::ErrorCode`) so humans, CI, and agents match on the code
instead of scraping prose. Codes are **additive**: existing error
types and message strings are unchanged. `Runtime::last_error_code()`
derives the code for the current frame's `last_error()`; the CLI
prints `[ZELO-NNN]` prefixes on the errors it owns (e.g. an invalid
manifest). `Runtime::diagnostics()` returns every entry for the frame
(each with code, message, node, `at` and fix), and `App::on_diagnostic`
receives them after the frame; `last_error()` is the most recent entry. Codes are never reused or renumbered; new mistakes get
the next number.

## Code table

| Code | Variant | Raised from | Meaning & fix |
|---|---|---|---|
| ZELO-001 | `DuplicateSiblingKey` | reconcile/plan duplicate detection; `Runtime::last_error` | Two siblings share a `.key(..)`. Keys must be unique under one parent; later occurrences are re-keyed positionally (identity stays stable). Give dynamic rows distinct keys. |
| ZELO-002 | `ViewMutation` | `PhaseError::MutationDuringPaint`; impure-`view()` guard | Arena mutated during paint, or `view()` mutated through `Cx`. Build/mutate in `view()` planning and input handlers only. |
| ZELO-003 | `InvalidPhaseTransition` | `PhaseError::InvalidPhaseTransition` | Illegal `FramePhase` jump. Legal cycle: InputMutation → LayoutFlush → PaintReadOnly → InputMutation. |
| ZELO-004 | `CycleOrDepthLimit` | `PhaseError::CycleOrDepthLimit` (append/reorder) | Attach would form a cycle or exceed the depth cap. Check parent/child wiring. |
| ZELO-005 | `MissingFeature` | `PlatformError::Unsupported` / `DialogUnavailable` / `ClipboardUnavailable`; surface-clamp notice | Operation unavailable in this build/backend (feature off, web/headless stub, no desktop session). Enable the feature or use the documented fallback. |
| ZELO-006 | `WrongFieldKey` | `ErrorCode::wrong_field_key(focused, expected)` routing check | Text routed to a field that does not own focus. Prefer `cx.edit_field(&mut field, &event)` (instance-id routing, no keys); the older `cx.focused_key()` vs `.key(..)` check still works. Never route by label. |
| ZELO-007 | `BadScaleFactor` | `HarnessError::InvalidScale` (`Agent::try_new`, `Agent::resize`) | Scale/DPR not finite or ≤ 0. Sub-1.0 is clamped to 1.0 by the harness; zero/NaN is rejected. |
| ZELO-008 | `MissingGpuAdapter` | `ErrorCode::from_gpu_probe(false)` | No GPU adapter found at startup. `run_gpu` falls back to CPU once, at startup; there is no later auto-switching. |
| ZELO-009 | `InvalidManifest` | `zelo manifest` validation; `ManifestError` | Manifest document failed schema-v1 validation. Regenerate with `zelo manifest`. |
| ZELO-010 | `LayoutFailed` | runtime `layout: …` last-error | Layout failed this frame; bounds are stale and the next frame recomputes. |
| ZELO-011 | `RenderFailed` | runtime `render: …` last-error; `PlatformError::PresentFailed` | Frame render/present failed; surface not marked valid, frame retries. |
| ZELO-012 | `ViewDepthTruncated` | runtime `MAX_EL_DEPTH` notice | View deeper than 512 levels; deepest content truncated. Flatten the tree. |
| ZELO-013 | `WindowCreateFailed` | `PlatformError::WindowCreateFailed` | Native window creation failed (display server/session). See `docs/PLATFORMS.md`. |
| ZELO-014 | `RuntimeNotice` | any runtime note with no more specific code (timer/wakeup queue pressure, a swallowed pipeline detail) | A runtime condition dropped or deferred work. Read the message: it names the queue or pipeline. Other entries from the same frame stay in `Runtime::diagnostics()`. |
| ZELO-015 | `ActionMessageConflict` | runtime activation when a node carries both `.action(..)` and `.on_press(..)` | One control declared two reducers. The element message (`App::on_message`) is delivered, the typed action (`App::on_action`) is ignored. Keep exactly one. |
| ZELO-016 | `PositionalIdentityShift` | debug-build reconcile warning (`positional identity shift …`), reported once per frame via `note_once` | An unkeyed parent's child count changed while the focused (or motion/interaction-live) node sat among its unkeyed siblings, so identity shifted by slot. Give dynamic rows a stable `.key(..)`. Keyed lists and unchanged counts never report; release builds pay nothing. |
| ZELO-017 | `ZeroSizedVisible` | harness located invariants (`check_invariants_located`) | A visible node has zero size. Give it a size (`.w(..)`/`.h(..)` or layout) or hide it (`.visible(false)`). |
| ZELO-018 | `OffscreenFocus` | harness located invariants | The focused node lies outside the viewport. Scroll/resize so the focused control stays visible; check focus restore. |
| ZELO-019 | `OverlappingInteractiveTargets` | harness located invariants | Two interactive targets overlap by more than half the smaller bounds. Separate them (layout gap/stack). |
| ZELO-020 | `ClippedByParent` | harness located invariants | A child extends past its parent (visible overflow). Give the parent `.overflow(Overflow::Scroll)` or reduce the child's `.w(..)`. |
| ZELO-021 | `LowContrast` | harness located invariants | Text/background contrast is below the WCAG floor (4.5:1, 3:1 large). Adjust text/background theme tokens. |
| ZELO-022 | `TextOverflow` | harness located invariants | Measured text overflows its node's bounds. Shorten the text, widen the node, or clip deliberately (`.overflow(Overflow::Hidden)`). |
| ZELO-023 | `SpawnFailed` | `TaskSlot::spawn` worker start failure | The future never started. Check thread limits and retry, or fall back to a tagged timer/worker message. |

## API

```rust
use zelo::app::ErrorCode;

let code = ErrorCode::from_phase_error(&phase_error);       // core arena errors
let code = ErrorCode::from_platform_error(&platform_error); // windowing backend
let msg_code = runtime.last_error_code();                   // per-frame runtime errors
assert_eq!(code.code(), "ZELO-001");
println!("{code}"); // "ZELO-001: duplicate sibling key: …" (code + actionable text)
```

Harness scale errors map through
`ErrorCode::from_harness_error` (feature `harness`). Tests pin every
row in `crates/zelo/tests/error_codes.rs`, including a live
duplicate-key runtime frame and the harness `try_new` rejection.

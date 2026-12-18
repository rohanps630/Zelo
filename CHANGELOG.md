# Changelog

Versioning: 0.x — minor releases may break API, always announced here
under Unreleased before they ship; deprecated items carry a removal
note and are removed by the next minor. MSRV is pinned in the root
`Cargo.toml` (`rust-version`) and checked in CI.

## Unreleased

- Generated web apps named `core` now build for WASM. The web entry point
  imports the application as `app_core` so macros can use Rust's `core`.
- Catalog worker journeys wait for background work to finish before checking
  that the final button transition has settled.

- Holding Enter or Space on a focused web button activates it once per press.
  Text fields accept Ctrl+Alt characters without running editing shortcuts.
- `zelo new` rejects reserved Rust identifiers before creating a project.
  Generated web apps report startup failures on the page and in the console.

- **Breaking in 0.11.0** — `bench_app` now returns `Result<BenchReport, HarnessError>`.
  Change `let report = bench_app(factory, &options);` to
  `let report = bench_app(factory, &options)?;` in fallible callers.
  A failed measurement or an unsettled target now returns an error.

- Native windows now skip failed frames through the default-compatible
  `PlatformApp::render_with_status` hook. A new layout epoch or viewport
  re-arms a stalled layout. Late worker messages cannot refill a closed
  queue. The macOS display settings probe backs off from 500 ms to 4 s
  while idle and returns to 500 ms on input.
- Reconciliation uses `Arena::reuse_node` to keep dirty accounting exact,
  skips leaf traversal frames and reuses validated stable sibling order.
- Clean frames skip arena commit and clear walks. Anchored overlays index
  only the keys they reference. The web catalog uses size optimization
  and the browser check reads only the host result element.

- Audit remediation (2026-12-12): pointer cancellation (`PlatformEvent`/
  `AppEvent::PointerCancel`, native touch cancel, web `pointercancel`,
  catalog drags end without activating); explicit frame presentation
  (`Runtime::last_present() -> PresentScope`, `Runtime::surface_valid()`,
  bounded layout retry `MAX_LAYOUT_RETRIES`, failed layout frames never
  paint, commit or present); committed visual state for shadows
  (`Node::prev_shadow`/`prev_shadow_secondary`, multi-layer damage),
  background-change invalidation, font-registration layout invalidation
  (`LayoutEngine::invalidate_text_layout`); timer clocks split
  (wall `fire_due_timers` vs virtual `advance_timers`, no double
  counting), bounded timer deadlines, closed worker channel on shutdown;
  shared outward-rounded web damage (`zelo_paint::physical_damage_dims`,
  corrected final row); whole-surface canvas upload after a backing-store
  resize with bounded retry; root identity replacement on a changed
  scoped root key; inherited disabled state in the accessibility tree
  and in `SetTextSelection`; directional selection (`Node::selection_backward`,
  `El::selection_backward`, AccessKit anchor/focus, IME active caret);
  overlay positioning in the offset-carrying coordinate space; slider
  stepping anchored to `min`; verification diagnostic capture across
  frames, `verify.no_cells`, unique artifact names, `strict_artifacts`;
  borrowed text-layout cache lookup and shared FIFO key storage with
  oversized-entry bypass; incremental dirty-node counting; anchor index
  caching; boundary script workspace membership + fixture tests; web
  host-check gate (non-zero exits, required markers); XML-escaped
  plist values.

- Explicit ergonomics (ADR 0006, React-ease): typed element messages
  (`.on_press(msg)` → `App::on_message`, always exactly one rebuild for
  element-originated messages; `ZELO-015` on action+message conflicts),
  field binding by instance id (`cx.edit_field(..).into()`, no key paths;
  `focused_key`/`edit_text` unchanged), ambient theme (`App::theme()` +
  `cx.theme()`), conditional builders (`.when`/`.when_some`), one-line
  window setup (`WindowOptions::new(..).size(..).min_size(..)`), and a
  minimal required surface (`on_event` defaulted, `#[must_use]` on
  `Update`/`EditOutcome`). Debug agent diagnostics: per-frame
  `Diagnostic` list (`Runtime::diagnostics()`, `App::on_diagnostic`),
  source-located elements (`Node::source()`), a positional-identity
  warning (`ZELO-016`), located harness violations (`ZELO-017`…`022`,
  `check_invariants_located` + `report_json`), one-call `verify_app`,
  user-app snapshot assertions (`assert_snapshot`), any-app inspection
  (`zelo::harness::inspect`, `zelo inspect diagnostics`), a `zelo new`
  project generator, eight production recipes (`docs/RECIPES.md`), and a
  generated API brief + agent index (`zelo api` → `docs/API_BRIEF.md`,
  `docs/llms.txt`). Behaviour change to re-check: element messages now
  always rebuild once (D2); everything else is additive. Migration
  notes: `docs/MIGRATING.md`. React-shaped mapping: `docs/FROM_REACT.md`.
- Phase B (larger gaps, ADR-gated): OS light/dark preference
  (`cx.prefers_dark()`, `Theme::for_dark`), `TaskSlot::spawn` async
  bridge with `SpawnPanic` reporting (`ZELO-023`, ADR 0009), text
  direction mirroring (`Direction`, `El::text_direction`, ADR 0008;
  prelude pin 206 → 207), self-sizing anchored overlays resolved after
  layout (ADR 0010), `bench_app` harness benchmarking, `zelo bundle`
  minimal `.app` assembly (ADR 0007; signing stays the author's), and
  `zelo new --web` scaffolding. `docs/PACKAGING.md` documents signing
  and the NOT VERIFIED Windows/Linux options. A widget-form
  unification study is recorded Proposed (ADR 0011) with no code change.

- Agent-native DX & stabilization (Phase 10, final phase): the public
  surface is frozen and machine-checkable. A generated
  component/contract manifest (`zelo manifest` →
  `docs/component-manifest.json`, schema v1) covers 36 widget
  families (79 constructor names) and all 32 catalog pages, with a
  drift test pinning coverage, emitted semantic roles/states, and
  byte equality (`docs/MANIFEST.md`). Structured error codes
  `ZELO-001`…`013` (`zelo::app::ErrorCode`, additive — existing
  error types/messages unchanged) classify duplicate keys, view
  mutation, phase violations, missing features, wrong field keys,
  bad scale factors, missing GPU adapters, and invalid manifests
  (`docs/ERRORS.md`). A missing-doc ratchet baselines
  core 301 / paint 83 / kit 187 / facade 91 warnings and fails CI
  on growth (`scripts/check_docs_ratchet.py`). The prelude is
  frozen at 205 names (`prelude_freeze` test) with a doctest and a
  compiled `prelude_tour` example exercising every constructor;
  short ADRs index the accepted decisions (`docs/adr/`). Workspace
  publish metadata is inherited by all crates and the recorded
  decision is **not published for 1.0** (`docs/PUBLISH.md`:
  `zelo-core` dry-run passes, downstream crates fail dry-run on
  unpublished workspace deps — nothing was published). New
  read-only inspection tools (`zelo inspect
  tree/layout/paint/focus/a11y/theme/frame/cache/manifest`) and
  honest release/1.0 checklists (`docs/RELEASE.md`,
  `docs/1.0-READINESS.md`) keep the Phase 4 AT, Phase 5 IME,
  Phase 8 device-loss, and Phase 9 native Windows/Linux cells
  NOT VERIFIED; the agent build-off with zero source reads
  **PASSED** on 2026-12-12 (fresh agent, zero source reads, app
  compiled + headless journey passed — see `docs/BUILD-OFF.md`).
  No visual changes; goldens unchanged.
- Desktop platform maturity (Phase 9, `docs/PLATFORMS.md`): an honest
  per-OS matrix replaces any broad "Windows/Linux supported" claim.
  macOS is developed and tested locally (build, headless suite,
  reference `--headless` journeys, and native launch/first render
  PASS on Apple M4, 2026-12-11; everything past first render stays
  NOT VERIFIED natively). Windows 11 and Linux (X11/Wayland) are
  BUILD/CI CONFIG only — builds and headless-tests in CI, native
  window behavior not verified here (no such host was available).
  CI's 3-OS matrix now also runs the reference headless journeys
  (PNGs on failure only). The menu bar is macOS-only by decision
  (the Windows `muda` attach needs a denied `unsafe` call; Linux
  attach is not implemented). Multi-monitor/DPI mapping is pinned
  headlessly and fixed: a pure scale-factor change preserves the
  logical size and replaces the scale (the old mapping divided the
  not-yet-resized `inner_size()` by the new scale, transiently
  resizing the surface on Windows/X11/Wayland); actual hot-plug
  remains NOT VERIFIED everywhere. Phase 5 native IME/AltGr/dead-key
  rows remain NOT VERIFIED.
- GPU usefulness & lifecycle (Phase 8, `docs/GPU.md`): a measured
  CPU/GPU table on Apple M4/Metal (3-run medians, headless incl.
  readback; bench in `crates/zelo/examples/gpu_bench/`) decides the
  scope — GPU accelerates shaded full repaints (gradients ~6×,
  shadows ~6×, large windows ~1.5×) while text shaping/masks, path
  masks, and image decode stay CPU-owned and text-heavy/incremental
  frames stay faster on CPU; the backend remains a startup choice
  (`run_gpu`), never auto-switched. The page parity matrix now covers
  all 32 catalog pages × light/dark × DPR 1.0/1.5/2.0 against the CPU
  reference (worst full-block diff 5/6; PNGs on mismatch; macOS CI
  step), keeping the existing `gpu_cpu_parity` tolerances. Present
  ordering fixed (V6-13): a suboptimal frame presents before the
  surface reconfigures for the next frame. Device loss (V6-14) gets
  one rebuild+retry (`LossRecovery` in renderer and presenter;
  shared-generation re-adoption in direct mode), then a latched CPU
  fallback or a clear present error — tested via sink-injected
  faults; a real forced windowed device loss is NOT VERIFIED.
  Software adapters (lavapipe/WARP) were evaluated and deferred from
  PR CI with a documented weekly smoke suggestion.

- Application foundations (Phase 7): a small explicit task/lifecycle
  model (`docs/APP_LIFECYCLE.md`) — `TaskSlot`/`TaskToken` ownership
  with `Cx::after_tagged` / `WakeupSender::send_tagged` delivery,
  cancel-on-drop (unmount), supersede, double-cancel safety, and a
  terminal `Runtime::shutdown()` gate (platform `Shutdown` closes it
  after the app's final event); no task runtime was added. A primary
  pointer press now focuses the pressed control in the runtime
  (ARCHITECTURE's documented model; previously app-side only).
  `docs/COMPONENT_CONTRACTS.md` records one contract per component
  family (states, input, keyboard, focus, a11y, theme, responsive,
  errors, lifecycle, controlled state, owning tests); gap fixes from
  it: `table`/`table_auto` now emit Table/Cell/ColumnHeader roles and
  announce the active sort direction, select triggers default to
  `expanded(false)`, and disabled `toggle_auto`/`switch_auto` paint
  no interaction fills. The reference application
  (`crates/zelo/examples/reference/`, public API only) exercises a
  validated settings form, a 1,000-row keyed virtualized table with
  sort/selection, a focus-restoring confirm dialog, a keyboard
  command palette, toast, a cancellable background task, light/dark
  themes, and 320/1280 responsive layouts, with scripted headless
  journeys (`--headless <journey>`, `reference_journeys` tests) and
  PNG evidence. Suspend/resume platform seams remain missing
  (documented, not faked).

- Scale & performance (Phase 6): the 10k-node rebuild ceiling is fixed
  at its root — `Arena::reorder_children` validated wide child orders
  with a quadratic linear scan on every rebuild (~15 ms at 10k children,
  ~71% of a sampled rebuild loop); wide orders now use a hash set with
  identical error/no-op semantics. Measured 10k rebuild-path hover
  falls from ~20 ms to ~6.7 ms (M4, release, median of 5 runs; full
  curve, options and budgets in `docs/PERFORMANCE.md`), meeting the
  16.6 ms 60 fps target with no memoization API and no public API
  change. `zelo bench` now reports the 1k/10k grid scaling rows it
  claims, and a 10k rebuild budget (12 ms) guards the path.
  Phase 6b: dirty-rect coalescing is linear at 10k disjoint rects
  (38 ms → 0.55 ms, spatial-grid merge for large sets; small sets
  unchanged); gradients with >32 stops resample preserving both end
  colours (V6-27); allocations and RSS measured (idle 0 allocs,
  rebuild ~19.5k allocs/37.8 MB per 10k frame, RSS flat over 60 s);
  a headless stress example and large-scene tests (100k virtual
  list, nested scrolling, split panes, 20k-row table) pin bounded
  mounting. Full evidence in `docs/PERFORMANCE.md`.

- Typography & international text (Phase 5): fractional-DPR text
  placement decided with measurements (quarter-pixel remains 1.0-DPR
  only; integer placement at fractional DPR is pinned by test — see
  `docs/TYPOGRAPHY.md`). Bundled builds now shape real Inter Bold
  and Italic faces (Latin-subset OTFs from the Inter 3.19 release,
  SIL OFL; monospace stays Regular-only) instead of synthesizing
  bold/italic for in-subset glyphs; pixel goldens regenerated for
  that named cause. RTL hit-testing now maps cluster sides by
  direction (clicks on the left half of an RTL glyph land after it,
  not before). Script/bidi/emoji shaping, selection geometry,
  1 MiB/undo/IME-preedit stress, and shaping-cache bound tests
  added; `docs/TYPOGRAPHY_CHECKLIST.md` marks every native
  IME/dead-key row NOT VERIFIED.
- Accessibility contract (Phase 4): the semantic JSON
  (`dump_semantic_json`) now carries checked, numeric
  value/min/max, expanded, disabled, invalid, required,
  description, live politeness, level, string value, and the
  advertised action names per node (additive). Labelled
  checkbox/radio rows (and any control whose name synthesises from
  a caption) expose exactly one accessible name — the duplicate
  text child is no longer published in the AccessKit tree (it
  stays in the arena and still paints). Every catalog page's key
  control has role/name/state assertions in `catalog_coverage`,
  and `docs/ACCESSIBILITY.md` carries the desktop AT checklist
  (all rows NOT VERIFIED — no screen-reader session has been run)
  plus the per-component contract table. On web, a hidden semantic
  mirror (`#zelo-a11y`) now mirrors the visible tree per frame;
  Click/Focus are forwarded by synthesised pointer/tab paths and
  the other advertised actions are not forwarded yet. Browser
  mirror steps are NOT VERIFIED (see `docs/WEB_CHECKLIST.md`).
- Web platform parity (Phase 3): `zelo-web` now dispatches
  `AppEvent::ContextMenu` on right-click (keyed interactive target
  under the pointer, as on native), clears hover/press on
  `pointerleave` and on canvas/window focus loss
  (`AppEvent::FocusChanged`, deduped across the two sources so the
  window handlers act only as a backstop), lowercases ASCII
  character chords like native (text events keep the original
  key's case), and matches the native fixed 24px wheel line plus
  page-mode wheel deltas. `scripts/build_web.sh` enforces a
  1.5 MiB gzipped-bundle budget (measured 1.29 MiB gz on
  2026-12-11), and `docs/WEB_CHECKLIST.md` records the browser
  checklist with an honest run record. Web remains experimental
  and has no DOM/AccessKit mirror.
- `AppEvent::AccessClick` is deprecated: it is never emitted (AccessKit
  clicks arrive as `AppEvent::Activate`, or route to `on_action` via a
  node's `.action(..)`). The variant is kept for source compatibility.
- Interaction & focus correctness (Phase 2): programmatic focus
  (`Cx::focus_node`) repaints the old and new focus holders; invisible
  subtrees own no focus/dismiss scope, so a dialog under a
  `visible(false)` wrapper no longer traps Tab or swallows Escape;
  popovers dismiss on Escape without trapping Tab;
  `Arena::reorder_children` reports cycle-forming and duplicate orders
  as `PhaseError::CycleOrDepthLimit`; caret/selection colour changes
  mark paint dirty; the harness clamps sub-1.0 DPRs to 1.0.
- Verification truth (Phase 1): CI now gates the `audit_gpu` integration
  suite on macOS (`ZELO_REQUIRE_GPU_TESTS=1`); the span-measurement oracle
  is falsifiable in `zelo-cpu` and the timer regression runs on the
  virtual clock; release perf budgets tightened (idle 5 µs, hover 100 µs,
  4k 12 ms, scroll 5 ms, scaling 1/2/3 ms) with a new reproducible
  `perf_scaling` measurement; README numbers replaced
  with measured medians (2026-12-11); MSRV 1.88 tests run in CI and the
  stable toolchain is pinned; pixel goldens cover all 32 catalog pages
  (light + dark) at 1.0 DPR; `sweep` applies the viewport spec; `zelo
  doctor` lists only crates linked into the CLI without hard-coded
  dependency versions; dependency recipes are path-first until published.

## 0.10.0

- GPU text selection (T21): glyph masks now contain white glyph ink
  only — selection, caret and their colours are emitted as separate
  shaded rect draws from a new `TextEngine::selection_rects` geometry
  API (shared with the CPU painter's shaping). Changing a selection or
  blinking a caret no longer re-rasterizes or re-uploads the text
  mask. The GPU cache key no longer includes selection/caret state.
- Sub-pixel glyph positioning (T35c): at 1.0 DPR, glyph advances
  keep their fractional offset (quarter-pixel phases, keyed
  separately in the atlas) instead of rounding every glyph to a
  whole pixel, with coverage redistributed by deterministic integer
  quarter weights. Fractional-DPR runs keep integer placement:
  shaped advances differ slightly across compilers there and used
  to flip phases, breaking the cross-OS golden checksums. Only the
  1.0x catalog goldens changed. No API change.
- Measured text editing through the facade (T27d/T35b): `Cx::edit_text`
  now supplies the runtime text engine's shaped widths and the
  focused field's laid-out inner width, so single-line caret
  scrolling follows real glyph advances (not the 0.55em
  approximation) and ArrowUp/Down move by wrapped visual line
  preserving measured x. New kit API `TextEdit::handle_key_measured`;
  new defaulted `TextHitTest::text_width` for shaping backends
  (the CPU engine implements it). The kit `_with` measure seams now
  take `&mut dyn FnMut` (a shaping engine is `&mut`); engine-less
  `handle_key` behaviour is unchanged.
- Tree row level (T28e): `El::level(u32)` sets a node's zero-based
  hierarchical level, published to AccessKit as the `level` property
  (`aria-level`). Both kit tree widgets (`tree`/`tree_auto`) now
  announce each row's depth; other roles may set a level explicitly.
  Additive only.
- Faux bold (T33e): when the shaped face is static and lighter than
  the requested weight (the bundled Regular-only faces), bold and
  semibold runs are now synthesized by thickening the coverage mask
  with an integer-pixel max-filter in the CPU atlas
  (`synthesis.embolden()`), instead of painting the Regular face
  unchanged. A real bold face or a `wght` variable axis still wins
  when present. No API change; advances always come from the shaped
  face, so synthesized weight never changes line breaks.

## 0.9.0

- Italic text (T33d): `El::font_style(FontStyle::Italic)` (plus
  `TextStyle`/`TextRole` support and `TextSpan::italic`) flows through
  layout measure, paint, hit-testing, and the GPU mask path. Native
  builds shape with a real italic face when the platform provides one;
  bundled-font builds synthesize the slant with a 14° oblique skew in
  the glyph rasterizer (parley's synthesis), with `ital`/`slnt`
  variable-font axes applied when present. Additive only.
- Viewport-aware overlays (T28g): `context_menu_in_viewport` /
  `context_menu_auto_in_viewport` clamp the panel inside the window by
  its exact size (`menu_size`); `popover_in_viewport` /
  `popover_with_label_in_viewport` flip above the anchor and clamp from
  a caller-supplied size; `tooltip_in_viewport` does the same from a
  caller-supplied width. Pure helpers `place_overlay_with_gap` and
  `clamp_overlay_position` join `place_overlay`. The plain forms keep
  anchor-relative placement. Additive only.

## 0.8.0

- Breaking: `button_auto(theme, label, variant)` gains an explicit
  `enabled: bool` parameter, matching every other `*_auto` widget; the
  disabled form now paints the styled disabled palette instead of
  chaining `.disabled(true)` over enabled colors.
- `zelo::prelude` now re-exports the full `*_auto` widget family (plus
  `menu`, `scrollbar`, and `PhaseError`); previously only `button_auto`
  was reachable through the documented one-line import.
- Breaking (removals of zero-caller public API, brutal-audit cleanup):
  `Gallery` alias, `TextEdit::view` (deprecated), `centered_row`,
  `invalidate_layout`, `Runtime::last_command_count`, `Cx::hover_label`,
  `Cx::advance_focus`, `Agent::label_at`, `MotionRegistry::remap`,
  `Rect::inflate`, `WebHandle::is_alive`, `OverlayHost::close_all_restoring`.
  `PaintCommand::ExternalSurface` is now `#[doc(hidden)]`.
- Accessibility text selection (T24e): text nodes publish their byte
  selection as AccessKit character indices, enabled text inputs
  advertise `SetTextSelection`, and requests dispatch the new
  `AppEvent::SetTextSelection` with byte offsets (apply via the new
  `TextEdit::select_range`; harness scripts get
  `AccessActionKind::SetTextSelection`). Single-run model: selection
  positions must address the text node itself. Breaking: `AppEvent`
  and `AccessActionKind` gain variants.

- Hover/press/focus transitions no longer rebuild the view for apps that
  never read interaction state: declarative `El::hover_bg`/`active_bg`/
  `focus_border_*` styles (boxed `InteractionStyles` on `Node`) resolve at
  paint emission, `Cx` tracks whether the last `view()` read dynamic state,
  and the runtime repaints only affected nodes (`PAINT` dirty) — 0.25 ms at
  4,000 nodes vs 1.6 ms on the rebuild path. Phase 2 layout is also skipped when
  viewport/scale/layout-epoch are unchanged. `button_auto` is the state-free
  button built on this; the tracked `Cx` snapshots are now methods
  (`focused_label()`, `hovered_key()`, `clicks()`, …).
- Fixed: the CPU renderer reshaped every text run whose content box had zero
  height (e.g. a 16 px button with 8 px padding) on every dirty repaint,
  because its clip cull only handled non-empty frames — a 4,000-row hover
  frame took 24 ms instead of 0.25 ms. The cull now bounds a run by its own
  line boxes when the text overflows its frame, and by its text width when
  it spills past a narrow frame unwrapped (which also fixes those overflow
  pixels being skipped by a repaint that only touched the overflow).
- Removed the unused reactive layer (`Entity`, `EntityId`, `EntityStore`,
  `SubscriptionId`, arena scoped subscriptions, `Cx::entities`): Zelo is a
  retained-tree Elm-style engine and now says so everywhere; app state lives
  solely in the `App` struct. Breaking for the removed pub items.
- Accessibility semantics for forms and status text: nodes now carry
  `invalid`, `required`, `description`, and `live` (`Live::Polite|Assertive`)
  state through `El` builders and reconciliation into the AccessKit tree.
  `field_with` wires error → invalid+description, required marker → required,
  and polite live regions on error text and toasts (WCAG 3.3.1/4.1.2/4.1.3).
- Deterministic headless text: the bundled Inter font (SIL OFL 1.1, now in
  `zelo-cpu/assets` behind its opt-in `bundled-font` feature) is registered by
  default in `zelo-harness` (`Agent`, `HeadlessSession`) before the first
  frame, with `with_system_fonts` opt-outs. `zelo-web` consumes the same
  `zelo_cpu::BUNDLED_SANS`. Golden pixel checksums now run on every OS.

- Audit fixes (2026-12-10 round; see docs/LIMITATIONS.md for the honest
  remainder). Highlights by area — full per-finding status is in the audit
  run log:
  - Fixed (P0): GPU readback buffer is unmapped before pooling (second
    headless frame no longer panics); textured bind groups key on stable
    texture identity, not pooled slot addresses; a failed frame stays
    invalid and uncommitted and retries; an invalid surface always
    repaints fully.
  - Fixed (P1): font-family/spans layout invalidation, measured spans,
    gained-text measurement, DPR re-measure; overflow-visible hit testing;
    primary-button-only activation; virtual click clock; topmost-dialog
    focus scope; duplicate-key detection with stable fallback keys;
    depth-truncation and arena-refusal reporting; iterative deep-tree
    walks (emit/reconcile/hit-test) plus a large-stack layout worker for
    deep trees (taffy recursion); GPU ImageFit parity, monospace masks,
    32-stop gradients, clip intersection, linear image sampler;
    byte-budgeted LRU GPU texture cache (no 256-entry cliff); present
    policy (reconfigure/skip/fatal) with device-error sinks instead of
    panics; adapter-only GPU probe with one-time CPU presenter fallback;
    lazy GPU mirror/fallback allocation; shared shader module.
  - Lifecycle: `AppEvent::CloseRequested` + `Cx::cancel_close()` veto,
    `AppEvent::PointerLeft`, `AppEvent::KeyRepeat` (repeats never
    activate), `AppEvent::Dismiss` for Escape in the topmost
    dialog/menu scope, `AppEvent::Shutdown`; focus loss clears
    press/hover/click state.
  - Timers: absolute deadlines on one synced clock (no early firing),
    `(deadline, insertion)` firing order, `TimerId` +
    `Cx::cancel(TimerId)` from `Cx::after`, cap/wakeup drop reporting
    via `last_error`. Breaking: `Cx::after` now returns `TimerId`
    (source-compatible for statement use; `TimerId::INERT` when dropped).
  - Accessibility: Dialog announces modal; Slider advertises
    Increment/Decrement (dispatching the same `AppEvent::Step`);
    expanded nodes advertise Expand/Collapse (activated only on a state
    change); per-role action sets are pinned by tests.
  - Text editing: reusable `TextEdit::handle_key` +
    `ClipboardText`/`EditOutcome` in the kit and `Cx::edit_text` in the
    facade (the guide recipe is now key-based: `.key(..)` +
    `cx.focused_key()` + `edit_text`); selection collapse on plain
    arrows; CRLF as one grapheme; single-line paste turns newline
    sequences into one space; running undo byte accounting; measured
    caret scrolling (`caret_offset_x_with`/`scroll_caret_into_view_with`);
    IME preedit composes into the buffer at the caret with a real
    caret rect for the IME anchor. Undo snapshot cost measured at
    0.09 ms/keystroke on a 1 MiB buffer — no coalescing (see audit log).
  - Keyboard/widgets: role-driven navigation (radio/tab roving Tab
    stops, menu/list/tree/table arrows, typeahead, tree expand/collapse
    keys); new roles `RadioGroup`, `List`, `ListItem`, `Table`, `Cell`,
    `ColumnHeader`, `Group`, `Popover` (popovers no longer trap Tab or
    announce modal); `button_auto` hover ring differs from focus ring
    for non-primary variants; scrollbars are no longer Tab stops;
    `text_input`/`textarea` helpers are state-aware; card/dialog titles
    are headings; `progress_labeled` names the bar; table rows are
    labelled from their first cell; helper text links as a field
    description; colour picker gains Saturation/Value sliders;
    `place_overlay` pure placement helper.
  - Textarea: vertical scrolling (`scroll_y`, caret-follow, wheel via
    `Cx::edit_text`); `VirtualList::mount_into` keys rows by index,
    honours row padding, adds the trailing spacer, and stamps
    List/ListItem roles; catalog virtual rows are keyed by index.
  - Harness/CLI: per-state contrast checks, left/top clipping, nested
    overlap rule; new Agent seams (key down/up/repeat, IME, window
    focus, theme, close request, access actions by label kinds);
    ambiguous `click_label` is an error (`click_label_nth` added);
    scale validation (`Agent::try_new`, sub-1.0 accepted on resize);
    quiescence errors report real frame counts; `zelo_harness::sweep`
    for user apps (the catalog sweep runs on it); `zelo doctor` derives
    facts from its probe and exits non-zero when the probe fails.
  - Breaking (minor): `TextMeasure` now requires `Send` (deep-tree
    layout worker); `Arena::append_child` returns
    `PhaseError::CycleOrDepthLimit` instead of silently no-oping;
    `PlatformApp::ime_cursor_area` takes `&mut self`;
    `HarnessError::QuiescenceTimeout` fields changed to
    `{frames, virtual_ms}`; `button_auto` non-primary hover ring now
    matches styled (`border_strong`); single-line paste replaces (not
    drops) newline sequences.
  - Capability/hardening round (Phase 6): layout API gains margin
    (`.m`/`.mx`/`.my`), percent sizes (`.w_pct`/`.h_pct`), aspect ratio,
    separate row/column gaps, and `align_content` (border width stays
    paint-only by documented decision); typography gains per-node line
    height, letter spacing, and single-line ellipsis in measure + paint,
    semantic roles (`TextRole`/`TextStyle`, `El::text_role`), and theme
    tokens for disabled/warning/info/selection/caret/`danger_hover`
    with `border_strong` at >= 3:1 in both themes (pixels change;
    goldens regenerated deliberately); selection/caret colours flow
    through `TextRunSpec` (`selection_color`/`caret_color` on nodes and
    `El` builders) and respect group opacity; the initial OS theme is
    delivered once at startup; gradients interpolate premultiplied with
    end-stop retention at the 32-stop cap; nested rounded clips compose
    over the two innermost boxes on both backends; path masks are
    byte-bounded before allocation and freed when their node is removed;
    "circle" icons are 16-gons with cached masks; first-touch pointer
    ownership; clipboard init retries after a cooldown; NaN is sanitised
    in widget builders; motion ticks visit only active tracks; surface
    allocation is fallible with clamp reporting; a shaping-layout cache
    (15 ms -> 0.4 ms re-measuring 2,000 labels, release) and a 64 MiB
    glyph-atlas byte budget with shared font blobs land; caret/selection
    geometry is bidi- and alignment-correct via parley, with measured
    wrapped-line Up/Down in the kit (`move_line_by_with`); web listeners
    are canvas-scoped with `WebHandle::unmount` and drop teardown.
    Breaking (minor): `Theme` gains token fields and
    `PaintCommand::TextRun`/`TextRunSpec` gain fields — exhaustive
    downstream matches/struct literals must add the new fields.
- Docs: tracked `AGENTS.md` rewritten to the current architecture,
  new `docs/LIMITATIONS.md`, `CONTRIBUTING.md`, `SECURITY.md`;
  ROADMAP/README/guide corrected to CI-gate reality (10 crates,
  32 pages, measured-not-enforced claims qualified).

## 0.7.0

- `zelo-gpu`: direct swapchain present for `run_gpu` — one shared
  surface-compatible device, GPU-side blit to the swapchain, zero per-frame
  CPU readback/staging. Swapchain formats negotiated RGBA-first then BGRA
  (non-sRGB preferred; sRGB via in-shader decode). Headless mirror readback
  unchanged for `RenderBackend::surface()`/parity tests.
- `zelo-kit`: composable form fields — `field`/`field_with` (label + control
  + helper/error) with pure validators (`required`, `min_len`, `max_len`,
  `email_basic`, `first_error`); catalog gains the demo on the TextFields page.
- Post-release brutal-audit fixes across the 0.3.x–0.6.0 work:

- Activation now runs exactly one reducer (`on_action` for `.action(..)`
  nodes, `Activate` otherwise) instead of double-dispatching; the runtime's
  Tab scroll hack (silently overwritten by rebuilds) was replaced by
  `Cx::scroll_focused_into_view` over app-owned `ScrollState`.
- Timers keep a single clock (`remaining`), fixing divergence between
  virtual `advance_timers` and wall-clock deadlines; the queue partitions in
  place and caps at 1024 entries. `SpringTrack` rejects NaN steps.
- `RenderBackend` no longer keeps a second empty resource store alive in the
  GPU fallback (resources are swapped between faces); the GPU renderer reuses
  one scratch renderer, caches fallback mask textures, pools uniform and
  readback buffers, shades rect-sized quads instead of fullscreen triangles,
  and blends premultiplied masks correctly. `WgpuPresenter` pools its staging
  buffer and validates frame lengths; `run_gpu` presents through it via a new
  presenter-injection seam in `zelo-platform`.
- `zelo-web` presents only cropped dirty rows, clamps canvas dimensions,
  handles window resize, logs present/schedule failures, and no longer forces
  the catalog on consumers (`default = []`; the browser demo opts in with
  `--features catalog`).
- The `menu-bar` feature is forwarded by the facade; the Windows `unsafe`
  menu init was removed (workspace denies `unsafe_code`); overlay closing
  restores focus on every catalog path.
- Hardening: capped gradient stops (sorted/clamped at emission), saturated
  placement arithmetic, NaN-safe numeric widget bounds, parent-cycle
  rejection in `Arena::append_child`, WASM-safe clock aliases in interaction
  and runtime frame timing, and hit-testing that honors paint offsets.
- Tests: icon/path/text-span asserts can now fail (dark-ink geometry, exact
  scroll amounts, easing exact values, edge-masked GPU parity), the golden
  hash is macOS-gated, and CI now checks the `gpu`/`menu-bar`/WASM targets.

## 0.6.0

The opt-in GPU backend: `crates/zelo-gpu` shades Zelo's `PaintIR` with
`wgpu`. The workspace version moves from `0.5.0` to `0.6.0`.

### Added

- New workspace member `zelo-gpu`, gated behind the `gpu` feature on `zelo`
  (`default = []` unchanged, so default builds link no GPU stack).
- `GpuRenderer`: WGSL instanced-SDF shaders for `RoundedRect`,
  `LinearGradient`, and analytic `BoxShadow`, with the same rounded-box
  distance math as the CPU rasterizer; `TextRun`/`Path`/`Icon` paint from
  CPU-rasterized cached masks and `Image` from uploaded textures, all under
  `PushClip`/`PushTransform`. Frames mirror to a CPU surface via readback;
  with no adapter the renderer degrades to the CPU rasterizer outright.
- `WgpuPresenter` (`zelo_platform::Presenter`): presents RGBA frames on a
  `wgpu` surface created from the native window.
- `zelo::run_gpu(options, app)` (feature `gpu`): uses the GPU backend when
  an adapter is present and falls back to `zelo::run` automatically.
- Headless parity test renders a bordered rounded rect plus gradient through
  both backends and asserts the worst channel delta stays within tolerance
  (skips the GPU half cleanly when no adapter exists).
- Opt-in native OS menu bar: `muda` behind `zelo-platform`'s `menu-bar`
  feature, with a declarative `MenuBarSpec` on `WindowOptions`. Native clicks
  route to `App::on_action(ActionId, cx)` through
  `PlatformApp::on_menu_action`; the spec types resolve menu ids without
  linking `muda`.
- `deny.toml` verified locally with `cargo deny` 0.22.3 (advisories, bans,
  licenses, sources all pass); the allow-list gains `BSL-1.0` (via `arboard`)
  and `CC0-1.0` (via `naga`) and drops the invalid `[bans] version` key.

## 0.5.0

The opt-in web target: `crates/zelo-web` presents the CPU rasterizer on a 2D
`<canvas>` under `wasm32-unknown-unknown`. The workspace version moves from
`0.4.0` to `0.5.0`; MSRV stays Rust 1.88.

### Added

- New workspace member `zelo-web` (`wasm-bindgen`, `web-sys`, `js-sys`,
  `web-time`) — a leaf crate: no desktop dependency is touched, and desktop
  builds never compile it.
- `CanvasPresenter`: `putImageData` presentation restricted to the frame's
  dirty rectangle over `CpuRenderer::surface()`.
- DOM bridging for pointer move/down/up (including secondary-button context
  presses), wheel scrolling, and keyboard input (named keys, chords, and
  committed text) onto `Runtime::handle_app_event`.
- Bundled SIL-OFL font (Inter; see `crates/zelo-web/assets/Inter-OFL.txt`)
  registered through `TextEngine::register_font_data`, so text renders on
  fontless web workers exactly as `parley` shapes it.
- `requestAnimationFrame` loop that only runs while
  `Runtime::wants_frame()` (animations, timers, dirty nodes); timers use
  `web_time`; minimal `crates/zelo-web/www/index.html` harness serving the
  component catalog.
- `zelo-platform` desktop stacks (`winit`/`arboard`/`rfd`/`softbuffer`) are
  now target-gated off WASM, with an in-memory clipboard stub and unsupported
  dialog/window results there.

## 0.4.0

Rich visual primitives: linear gradients, uploaded vector paths, inline rich
text, and nine new built-in icons. The workspace version moves from `0.3.1` to
`0.4.0`; the MSRV stays Rust 1.88.

### Added

- `LinearGradient` (`GradientStop`, angle in degrees, `SmallVec<[GradientStop; 4]>`)
  with `PaintCommand::LinearGradient` and a rounded-SDF CPU rasterizer
  (`zelo-cpu/src/gradient.rs`). Nodes carry it via `El::gradient(..)`.
- `PaintCommand::Path` with `PathSegment` / `PathStyle` / `PathId` / `PathData` /
  `PathStore` in `zelo-core`, rasterized through `zeno` masks cached per path and
  device scale (`zelo-cpu/src/path.rs`) — the cached-mask contract a GPU backend
  uploads against. Upload with `Cx::insert_path(..)`, paint with `El::path(..)`.
- `IconKind` grows to twelve glyphs in `Default` + `ALL`: `Search`, `Plus`,
  `Minus`, `ChevronRight`, `ChevronUp`, `Info`, `Warning`, `Copy`, and `Trash`
  join `Check`, `ChevronDown`, and `Close`.
- Inline rich text `TextSpan` (`color`, `weight`, `underline` over byte ranges)
  applied through Parley ranged styles in `zelo-cpu/src/text.rs`, declared with
  `El::span(..)`; underlines paint as blended runs under the styled glyphs.
- `zelo-paint` emission moved to its own module (`emit.rs`) to hold the LOC
  ratchet as the command set grows.
- Lean stateful widgets in `zelo-kit`: `Accordion`/`Collapsible`, `NumberInput`,
  `Drawer` (sheet), `Popover`, `ContextMenu`, `Tree`, `Combobox`, `RangeSlider`,
  and an HSV `ColorPicker` — each a small app-owned state struct plus a view
  function, announcing expanded/numeric/checked state to assistive technology.
- Swappable renderer seam: `RenderResources { text, images, paths }` extracted
  out of `CpuRenderer`, and `Runtime<A, R: RenderBackend = CpuRenderer>` is
  generic over the backend with zero breaking changes for existing apps.
- `Presenter` trait in `zelo-platform` (`SoftbufferPresenter` default) owns
  window presentation behind a narrow resize/present surface.

## 0.3.1

Desktop ergonomics: declarative typed actions, deterministic timers, overlay
focus restoration, scroll-into-view on Tab, and OS theme/drop/context events.
The workspace version moves from `0.3.0` to `0.3.1`; the MSRV stays Rust 1.88.

### Added

- `El::action(ActionId)`: activating a control also routes its typed action to
  `App::on_action(action, cx)` — the same reducer the keymap uses — so a view
  declares commands next to the widget instead of matching on label strings.
- `Cx::after(duration, message)`: a zero-idle-CPU timer queue. The native loop
  sleeps until `PlatformApp::next_timer_deadline()` (`ControlFlow::WaitUntil`)
  and delivers fired messages through `App::on_message`; headless runs advance
  time deterministically with `Runtime::advance_timers(Duration)`.
- `PlatformEvent::ThemeChanged(bool)` → `AppEvent::ThemeChanged(bool)` and
  `PlatformEvent::FileDropped(PathBuf)` → `AppEvent::FileDropped(PathBuf)` from
  the `winit` adapter, plus right-click `AppEvent::ContextMenu { position, key, node }`.
- `ScrollState::scroll_into_view(top, bottom)` and
  `VirtualList::scroll_into_view(index)`: minimal scroll adjustments, applied
  automatically on keyboard `Tab` so the focused control stays visible.
- Overlay focus restoration: `OverlayHost::open_dialog_for` / `open_menu_for`
  record the trigger `NodeKey`; closing on Escape, click-outside, or a command
  returns focus to it. The catalog wires every trigger through.
- Single-line `TextEdit` horizontal scrolling (`scroll_caret_into_view`): a long
  value shifts the well so the caret never leaves the visible box.
- Transform-only animation: `Node::offset` / `Node::opacity` (via `El::offset` /
  `El::opacity`) dirty `TRANSFORM` alone, and `emit_arena` wraps the subtree in
  `PaintCommand::PushTransform` / `PopTransform`, translating dirty rects by the
  offset — motion with zero layout cost.
- `Easing` (`Linear`, `EaseIn`, `EaseOut`, `EaseInOut`) and `TweenTrack` (one-shot
  or ping-pong looping, each step capped at 1/30 s), plus
  `MotionRegistry::set_reduced_motion` snapping tracks to their targets, and a
  harness pause hook (`Agent::set_paused`) so looping tweens cannot hang
  `wait_until_quiescent`.

## 0.3.0

The window-wide demo gallery becomes a CPUI-style component catalog: a resizable
sidebar, a scrollable stage, one dedicated interactive page per widget, and a
`⌘K` / `Ctrl+K` filter over the whole set. The catalog is still opt-in, so a default
`zelo` build links no demo code. This release also hardens the CPU fast paths and
the dirty-rect bookkeeping they depend on.

### Added

- `zelo::catalog::Catalog` behind the opt-in `catalog` feature: 22 component pages,
  a sidebar filter, per-page live state, and 320px overlay handling. The example
  moved to `crates/zelo/examples/catalog.rs`; the gallery examples and tests are gone.
- `crates/zelo/tests/golden/`: deterministic RGBA checksums of the catalog surface at
  1.0/1.5/2.0 DPR, so a one-pixel text shift or a dropped glyph is caught.
- `zelo check` sweeps every catalog page at 320/800/1280 px × dark/light × 1.0/1.5/2.0
  DPR, audits the AccessKit tree it builds, and probes the Dialog, Menu, and Select
  overlays in a 320px window. `zelo doctor` probes the catalog, and `zelo bench`
  reports `catalog_*` JSON keys.

### Changed

- `zelo-cpu` is split into focused modules (`surface`, `shapes`, `shadow`, `image`,
  `text`) so every source file stays under the 550-line ratchet.
- `zelo-paint` shares one dirty-bounds path between visible and hidden nodes, and
  `TextRunSpec` moved to its own module.
- The workspace version moves from `0.2.0` to `0.3.0`; the MSRV stays Rust 1.88.

### Fixed

- Opaque rounded-rect fills no longer overwrite the corner arcs of pills, switches,
  thumbs, and cards with square runs.
- A rounded clip that inverts the safe horizontal span no longer shades the same
  pixels twice.
- Analytic shadows clamp their fast interior run to the clip's right edge.
- Hiding a node (`visible: true -> false`) now dirties its previous bounds, so no
  ghost pixels remain when a `LAYOUT`-only ancestor skips repainting.
- Run blending now blends the alpha channel instead of forcing it opaque, and the
  fill/blend loops use `as_chunks_mut::<4>()` as Clippy's perf lint requires.

### Measured

- Release `zelo bench --json` at 1280×800 @2.0 DPR: cold 16.6 ms, hover 0.42 ms at
  0.25% dirty, 100k-row scroll 0.39 ms (41 mounted nodes), idle 2.0 µs.
- `zelo check`: 22 pages × 3 widths × 2 themes × 3 DPRs = 1188 frames, 0 violations.

## 0.2.0

The first release that stands on its own: the frame loop measures real time, rebuilds
retained nodes in place, dispatches interaction by stable identity, owns keyboard
navigation, and announces complete accessibility state. Every number below was measured
on the development machine; the commands that produce them are named next to them.

### Added

- `NodeKey`: a stable element identity that survives a rebuild (`El::key(..)`, or the
  position under its parent), plus `NodeKey::path(..)` for addressing an element by the
  key chain a view declares. Reconciliation folds the new view into the live arena and
  keeps every `NodeId` that still exists.
- Key-based interaction: `Runtime` tracks hover, press, and focus by `NodeKey`, and `Cx`
  exposes `state_of_key`, `is_hovered`, `is_pressed`, `is_focused`, `hit_key`, and the
  label helpers beside them. Two steppers whose buttons both read `"+"` no longer share
  state.
- `Node::disabled` / `El::disabled(..)`: a disabled control never takes hover, press,
  focus, a pointer click, a key activation, or an `AccessClick`.
- Runtime keyboard navigation: `Tab`/`Shift+Tab` traverse focus inside an open `Dialog`,
  skipping invisible and disabled nodes, and `Enter`/`Space` activate the focused control.
- `AppEvent::Activate { node, key, label }`: one activation path for the keyboard and
  assistive technology, so an app keeps a single reducer next to its pointer handling.
- `App::init(&mut self, cx)`: startup work (keybindings, entities) runs once, after the
  first view is mounted, instead of on every rebuild.
- `KeyChord::primary(key)`: Command on macOS, Control elsewhere.
- Full `AccessKit` semantics: roles (`CheckBox`, `RadioButton`, `Switch`, `Slider`, `Tab`,
  `Menu`, `MenuItem`) plus `toggled`, `numeric_value` with min/max, `expanded`, and
  `disabled`; `zelo_paint::access::summarize` reports what a tree announces.
- Design tokens in `Theme`: a spacing scale (`space_xs` 4 → `space_2xl` 24), a type scale
  (`font_xs` 11.5 → `font_heading` 22), `radius_full`, and control borders
  (`border_hairline` 1px, `border_thick` 2px). Widgets and the gallery style from them.
- Responsive layout: the gallery header and its card rows wrap, and the slider track
  scales with the window, so a 320px window is layout-clean.
- `Gallery::with_theme(dark)`, and `zelo check` now sweeps the real gallery at 320, 800,
  and 1280 px wide in both themes at 1.0/1.5/2.0 DPR, reporting geometry violations and
  the accessibility state it built.
- `deny.toml` for `cargo-deny` (licenses, advisories, bans, sources), grounded in the
  license expressions the resolved graph actually declares.

### Changed

- `zelo` no longer ships demo or verification code by default: `gallery` and `harness` are
  opt-in features (`default = []`). `zelo-cli` enables both, and this crate's own tests
  and examples enable them through a self dev-dependency.
- `zelo check` and `zelo doctor` no longer render a separate synthetic page: they mount
  `zelo::gallery::Gallery` through the real runtime.
- `zelo bench` keeps its four headline frames (cold, hover, 100k scroll, idle) and its
  JSON schema.
- The workspace version moves from `0.1.0` to `0.2.0`; the MSRV stays Rust 1.88.

### Fixed

- A stalled or sleeping window no longer teleports its springs: `Runtime::frame` uses real
  elapsed time clamped to `[0, 1/30] s`, and a frame after idle starts from a fixed step.
- Hover, press, and focus no longer collide on identical labels.
- Disabled controls no longer dispatch clicks or take focus.
- The 320px gallery no longer clips the theme toggle, the slider, or the scrolled rows.

### Measured

- Cold gallery frame at 1280×800 @2.0 DPR: 18–20 ms across runs.
- Hover frame: 0.50 ms, 0.25% of the viewport dirtied.
- 100k-row virtual list scroll frame: 3.9 ms, 41 mounted nodes.
- Idle frame: 0.68 µs, 0 dirty regions, 0 paint commands.
- Gallery geometry violations at 320/800/1280 px × both themes × 1.0/1.5/2.0 DPR: 0.
- Peak RSS of a headless 1280×800 @2.0 DPR gallery: 49.8 MiB after mount, 49.9 MiB
  after 200 idle frames (`getrusage(RUSAGE_SELF).ru_maxrss`).

### Known limitations

- No GPU backend ships yet; only the CPU rasterizer implements `Renderer`.
- Per-frame allocation counts are not measured (a counting global allocator needs
  `unsafe impl`, which the workspace denies); steady state is asserted instead.
- `parley` 0.9 pins `skrifa` 0.42 while the rasterizer draws through `skrifa` 0.49, so both
  versions resolve. The split is upstream and recorded in `deny.toml`.
- `cargo-deny` is not installed in this checkout, so `deny.toml` is policy, not a local
  gate; `cargo audit` needs the advisory database that this environment cannot fetch.

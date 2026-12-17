# Known Limitations

What Zelo does not (yet) do, honestly. Every row here is either a
deliberate product decision, a deferred item with a reason, or a
measured non-issue. Fixes land with regression tests; this file is
updated in the same change.

## Platform support matrix

| Surface | Status |
|---|---|
| macOS native window (CPU `run` and GPU `run_gpu`) | Developed and tested locally (Apple M4 / Metal): build, headless suite, reference headless journeys, and native launch/first render PASS (2026-12-11 — full evidence matrix in [PLATFORMS.md](PLATFORMS.md)). Native beyond first render: scripted PASS 2026-12-17 (AX resize 1100×792→700×500 with clean reflow, OS close button → clean exit, dead-key IME `é` once — M1; region screenshots in the verification notes), and menu/window commands/edit clipboard round-trips verified live in fix-batch Phase 7 (2026-12-12). Still NOT VERIFIED: corner-drag resize itself, DPI/monitor hot-change, focus loss, dirty-form close veto, dialogs, IME M2–M6, touch. GPU parity tests require an adapter there. |
| Linux / Windows native | Builds and headless-tests in CI (remote-observed Dec 2026: ubuntu-latest Gates green 2026-12-15/17 = Linux build/headless/journeys PASS; windows-latest gate failed 2026-12-17 pre-fix on a test path-separator bug; green rerun observed on main the same day); native window behavior not verified here on either. No Windows/Linux desktop was available to drive launch, resize, DPR, monitor change, focus, clipboard, dialog, menu, IME or touch — every such cell is NOT VERIFIED in [PLATFORMS.md](PLATFORMS.md). The menu bar is macOS-only by decision (built but not attached elsewhere; Windows attach would need a denied `unsafe` muda call). |
| Web (`zelo-web`, wasm32 Canvas 2D) | Experimental — not production-ready. Phase 4b added a hidden semantic mirror (`#zelo-a11y`, synced per frame from the arena with roles/names/states and focus marking; Click/Focus forwarded by synthesised pointer/tab paths, other advertised actions not forwarded) with the pure mapping host-tested (`cargo test -p zelo-web`); browser mirror steps 13–15 pass in Chromium (2026-12-11) and step 16 (unmount removes the mirror) passes in the scripted host-check run (2026-12-17). The canvas keeps a generic label and remains the keyboard/IME host. Compile-checked in CI (native + wasm32). Phase 3 brought input to native parity in the bridge code (context-menu dispatch, pointer-leave and window/canvas blur clearing hover/press, lowercase ASCII chords, native 24px wheel lines + page deltas) with the pure mapping logic host-tested (`cargo test -p zelo-web`), the demo bundle budget-gated (≤1.5 MiB gz in `scripts/build_web.sh`; measured 1.29 MiB gz on 2026-12-11), and a browser checklist in [WEB_CHECKLIST.md](WEB_CHECKLIST.md). Checklist steps 1–9, 3b (command-palette chord) and 12 were **run in the in-app Chromium (macOS, 1056×971, dpr 1, 2026-12-11) and pass** — load, navigation, caret typing with case preserved, IME `é` committed once, context menu + Escape/focus restore, pointer-leave hover clearing, blur press-clearing, virtual-list wheel at 24 px/line, CSS resize, and the bundle budget (run record in the checklist). Steps 10 (DPR 1.5/2.0), 11 (host-app unmount teardown) and 16 now **pass** scripted in headless Chrome (2026-12-17; run record in the checklist): the minimal host page was built (`scripts/build_web_host.sh`, `host-check` feature keeping its `WebHandle`), DPR was forced via `--force-device-scale-factor` (backing store exactly client×DPR at 1.5/2, centre canvas-coordinate click landing at both), and after unmount the canvas is inert (input + CSS resize change nothing) — so browser teardown, not only the native `MountListeners` registry tests, is covered. Keyboard/IME listeners are canvas-scoped and `WebHandle::unmount`/drop removes listeners and disconnects the resize observer. |
| GPU backend (`zelo-gpu`) | Optional facade feature, chosen once at startup (`run_gpu`); never auto-switched. Measured scope (Phase 8a, Apple M4/Metal, headless incl. readback): full-repaint gradients/shadows/large windows are faster on GPU; text-heavy and dirty-rect incremental frames are faster on CPU — see [GPU.md](GPU.md) for the table and the accelerated/CPU-owned subset decision. Parity exercised on Metal only: the `audit_gpu` suite (incl. the all-32-pages × DPR × theme matrix, worst full-block diff 5/6 measured) runs on macOS CI with an adapter (`ZELO_REQUIRE_GPU_TESTS=1`) and skips elsewhere; Linux/Windows software adapters (lavapipe/WARP) were evaluated and not added to PR CI (see GPU.md). |
| Native IME / dead keys / AltGr | Text-commit policy is pureLogic-tested (`input_map::should_commit_text`); native dead-key composition was exercised scripted on macOS 2026-12-17 (Option+e → `é` once in the reference field, TYPOGRAPHY_CHECKLIST M1 PASS); remaining manual checks: CJK composition/cancel (M2–M5), AltGr+Q on a German Windows layout. |
| Screen readers | AccessKit trees are machine-checked (roles/names/states/actions per component and per catalog page, semantic JSON state, one-name rule for labelled controls — see [ACCESSIBILITY.md](ACCESSIBILITY.md)); on macOS a newly connecting accessibility client now receives the full initial tree without input (the idle loop is woken to publish; Phase 6), and the catalog sidebar announces as a named list with a selected page. **No screen-reader session was driven**, so the VoiceOver/NVDA/Orca checklist there is entirely NOT VERIFIED. Device/surface loss gets **one rebuild attempt, then a latched CPU fallback or a clear present error** (Phase 8: renderer rebuild+retry, presenter surface/device rebuild, shared generation re-adoption; policy and sink-injected forcing tests pass). A *real* forced device loss on a windowed Metal surface is **NOT VERIFIED** — no safe in-process forcing exists; see [GPU.md](GPU.md). |
| Window close/resize/monitor change, menu bar | Close veto and pointer-leave are implemented and headless-tested; resize and scale-factor mapping are headless-pinned too (Phase 9: pure `geometry` tests + `platform_events` runtime pins — a pure scale change preserves the logical size and replaces the scale, never combining it with the not-yet-resized physical size). Native window behaviour itself is not exercised in CI, and actual monitor hot-plug is NOT VERIFIED on every OS. The menu bar attaches on macOS only (decision). See [PLATFORMS.md](PLATFORMS.md). |

## Capability limits

- **Text:** bundled-font builds ship Inter Regular (full) plus
  Latin-subset real Medium/SemiBold/Bold/Italic faces (Phase 5b +
  fix-batch P1; subset ranges and fallback in
  [TYPOGRAPHY.md](TYPOGRAPHY.md)) and Plex Mono Regular. The
  Medium/SemiBold subsets are narrower than Bold (no
  Greek/Cyrillic/Latin-Extended-Additional/arrows): those glyphs
  in 500/600 runs fall back to the Regular face. Synthetic
  embolden (integer mask dilation, T33e) is gated to display
  sizes (dilation ≥ 2px); at UI sizes a missing-weight glyph
  paints at the face's real weight instead of a 1px dilation.
  Synthesized weight never changes advances or line breaks.
  There is no bundled BoldItalic face (one axis synthesizes).
  Colour emoji / bitmap glyphs (`sbix`/`CBDT`/`COLR`) draw blank in
  the CPU atlas. Default builds (fix-batch P2: bundled primaries +
  system fallback on desktop; bundled primaries + lazily fetched
  per-script Noto subsets on web — see
  `crates/zelo-web/assets/fonts/manifest.json`) shape
  CJK/Arabic/Hebrew/Devanagari/Thai for real, and emoji through a
  monochrome subset (bundled on non-wasm desktop builds, lazy on
  web). A `BundledOnly` engine shapes those scripts to `.notdef`
  advances (geometry, carets and hit testing stay correct; the web
  loader registers the fetched asset and re-lays out once). In a
  `SystemOnly` build, host colour emoji still shapes but paints
  blank. Han ideographs render from the Chinese asset in
  Japanese/Korean text runs (main block); kana and Hangul have
  their own assets. Thai/CJK line segmentation falls back with
  parley-data `ICU4X` model errors printed. Script/IME coverage details
  and the manual session steps are in [TYPOGRAPHY.md](TYPOGRAPHY.md) and
  [TYPOGRAPHY_CHECKLIST.md](TYPOGRAPHY_CHECKLIST.md) (native IME/dead-key
  rows NOT VERIFIED). No OpenType feature
  settings. Per-node line height, letter spacing, single-line ellipsis
  (`text_overflow`), and italic (`font_style`, T33d) are supported in
  measure and paint: italic uses a real italic face when the font
  database has one (native builds, and bundled builds for glyphs in
  the subset ranges) and a synthetic oblique skew otherwise.
- **Bidi text (works):** parley-shaped runs reorder visually, and
  caret/selection/hit geometry is bidi-aware (an RTL cluster's downstream
  edge is its visual left edge; Phase 5a fix) — proven by
  `crates/zelo-cpu/src/text/tests_scripts.rs` (Arabic/Hebrew carets
  reversed, mixed-script selection, system-font scripts). Paragraph
  direction is inferred from content by the shaper; there is no API to
  force a paragraph direction.
- **Layout direction (mirrors when set):** `El::text_direction(Rtl)`
  mirrors row/grid flow via taffy's `direction` (ADR 0008), including
  inheritance to nested rows; the default is LTR. Padding/margin
  `Edges` stay physical (left/right stay left/right — there are no
  logical padding properties), and `TextAlign::Start` is physical left
  regardless of script direction. Paragraph direction for shaping is
  inferred from content by the shaper (no force-direction API).
- **Sub-pixel text:** glyph baselines always snap to whole pixels.
  X advances are placed at quarter-pixel phases at 1.0 DPR by
  rasterizing the hinted outline at the exact phase (fix-batch
  P1; no post-hint mask resampling), deterministic across OSes.
  Stored mask coverage carries a fixed contrast curve
  (`c^(1/2)`, tuned to the Chrome twin). At fractional DPRs
  glyphs are integer-placed (unchanged, explicit H3 decision), because
  shaped advances differ by tiny amounts across compilers there and
  flipped quarter phases, breaking the cross-OS pixel goldens. Only
  the bundled deterministic fonts are covered by this guarantee.
  Phase 5a re-measured this (V6-16): aarch64/x86_64 macOS advances
  are bit-identical at 1.5/2.0, but ~4–9% of glyph positions sit
  within 0.01 px of a quarter boundary, so the integer decision
  stands until Linux/Windows CI proves phase stability — see the
  ADR in [TYPOGRAPHY.md](TYPOGRAPHY.md), pinned by
  `fractional_dpr_paints_integer_phases_only`. Line *breaking* at
  fractional scales gets 0.05 physical px of slack (exact-boundary
  text, Phase 5 review fix). A scale-only change also regrows
  nested auto-height flex columns around a leaf that re-wraps at
  the new scale (pinned by
  `scale_change_regrows_nested_flex_columns` in
  `crates/zelo-core/tests/layout_measure.rs`); the earlier
  stale-parent-height symptom traced to the boundary wrap the
  slack now absorbs. See
  [TYPOGRAPHY.md](TYPOGRAPHY.md#review-addendum-fractional-dpr-line-break-slack-2026-12-11).
- **Layout:** margin, percent sizes, aspect ratio, row/column gaps, and
  `align_content` are supported (T32). Borders are paint-only by decision:
  border width never affects layout (the Phase 3 outer focus ring paints
  past the box with a clear gap — `docs/INTERACTION.md` — no layout space
  is reserved for it; use padding if a ring must never overlap neighbours). Scrolling a container whose children are
  re-laid out per scroll step is a layout pass per step (measured: ~0.6 ms
  at 1,000 rows, ~19 ms at 10,000 unvirtualized rows, release) —
  `VirtualList` bounds mounted children and is the intended answer for
  long lists.
- **Clips:** nested rounded clips compose by minimum coverage over the
  two innermost rounded boxes on both backends; deeper nesting uses the
  two innermost (title T37a rule).
- **Identity:** unkeyed children inherit positional identity (documented):
  inserting/removing unkeyed siblings shifts focus/state by slot. Key dynamic
  lists. Duplicate sibling keys are reported and deterministically re-keyed.
  Debug builds report `ZELO-016` once when an unkeyed sibling count
  changes around the focused (or motion/interaction-live) node.
  `table`/`table_auto` rows are positional by construction (rows carry no
  ids): for data-keyed identity at scale use the `VirtualList` composition
  (rows keyed by data id) shown by the reference app. Toast dismissal is
  routed by the pill's fixed "Dismiss toast" label, so the supported
  pattern is a single toast at a time.
- **View purity:** `view()` must be pure; debug builds report arena mutation
  through `Cx` during `view`. `Cx::arena`/`Cx::keymap` remain mutable in
  event handlers (legitimate), but mutating during `view` corrupts the plan
  being built.
- **Overlays:** `OverlayHost` is stack/focus bookkeeping. Content mounted with
  `mount_into` lives outside reconcile and is removed by the next rebuild —
  persistent overlays keep their content in the view plan (the catalog
  pattern). Popovers use the non-trapping `Popover` role: Escape dismisses
  them (`AppEvent::Dismiss`) while Tab still leaves them. Invisible
  subtrees own no focus or dismiss scope — a dialog under a
  `visible(false)` wrapper neither traps Tab nor swallows Escape.
  View-placed
  overlays come in anchor-only and viewport forms (T28g), plus
  runtime-resolved anchored forms (`El::anchor(key, side)`, ADR 0010)
  that self-size from laid-out content and clamp after layout; context menus
  clamp inside the viewport by their exact panel size (`menu_size`), while
  popovers and tooltips take a caller-supplied size/width because view
  code cannot measure arbitrary content — full auto-placement at
  *view* time remains impossible (view cannot measure content), so the
  plain forms keep caller placement; `El::anchor` resolves after layout
  instead (ADR 0010).
- **Opacity:** group opacity applies per drawn element, not as a composited
  group: overlapping children inside an `opacity` subtree each blend at the
  group alpha (double-blend). Avoid fading overlapping content; offscreen
  group layers are deliberately not built.
- **GPU workload scope (measured, Phase 8a):** on an Apple M4 the
  headless GPU backend (full-frame render + per-frame readback)
  beats the CPU rasterizer on full-repaint gradient (~7×), shadow
  (~6×), and large-window scenes, and loses on text-heavy and
  dirty-rect incremental frames (hover/scroll/tick: GPU renders the
  whole frame, CPU repaints only dirty rects). Steady 10k-text
  frames re-measure ~39 ms GPU vs ~1.2 ms CPU (2026-12-17, post
  epoch-LRU; the cache's former O(n) recency scan accounted for
  roughly half the original ~79 ms, probe attribution now landed),
  the rest per-command draws and readback.
  Text shaping/masks, path masks, and image decode stay CPU-owned
  in both backends. Full table, method, and revisit conditions:
  [GPU.md](GPU.md). The reference app was not GPU-timed as a binary
  (CPU-headless journeys); the catalog scenes measure the same
  widget/paint paths it composes.
- **GPU present/loss lifecycle (Phase 8):** a `Suboptimal` surface
  presents its acquired frame first and reconfigures for the next
  (never discarding the frame). Device loss gets one rebuild+retry
  (headless renderer; presenter surface/device in windowed mode),
  then a latched CPU fallback in the renderer or a clear present
  error from the presenter — no retry loops. A *real* forced
  windowed device loss is **NOT VERIFIED** (no safe forcing path on
  Metal; sink-injected policy tests only). The page parity matrix
  excludes partial blocks at the surface's right/bottom edge from
  its block worst (both rasterisers' coverage diverges by a few
  pixels at the clipped stage corner there; still bounded by the
  global strong-diff limit). Details and tolerances: [GPU.md](GPU.md).
- **GPU text masks:** glyph masks are white ink tinted at draw time;
  selection and caret are separate rect draws from the shared parley
  geometry (`TextEngine::selection_rects`), so a caret blink or a
  selection change never re-rasterizes the mask (T21). Selection rects
  use the same single-run geometry as CPU painting; compositing the
  translucent selection under the glyphs is per-rect, not a single
  composited text layer. AccessKit text selection uses a single-run
  model (T24e): selections publish as character indices addressing the
  text node itself (its byte range converted at sync time), enabled text
  inputs advertise `SetTextSelection`, and requests whose positions
  address any other node are rejected. Structured multi-run text
  (AccessKit `TextRun` children with per-run `character_lengths`) is not
  modelled — Zelo nodes carry one text string, so a selection cannot
  span runs.
- **GPU gradients are not dithered:** the CPU rasterizer dithers long
  shallow gradient ramps (Bayer colour-space dither, fix-batch P5), but
  the GPU backend paints smooth ramps, which can band on flat-shaded
  gradients under close inspection. GPU dithering is deferred; the
  parity tolerances in GPU.md account for the difference.
- **Catalog field routing:** the catalog identifies its fields by their
  (unique-by-construction) labels; the reusable pattern for apps is key-based
  (`focused_key` + `edit_text`). Two same-label fields in a user app **must**
  use keys — label routing conflates them.
- **Multiline caret-follow is logical-line based (H7):** typing,
  arrow/Home/End movement, and IME commits in a multiline `TextEdit`
  scroll the caret line into the well (via `Cx::edit_text` and the kit
  key map), computed over logical (`\n`) lines at the model's viewport
  height — which is the painted height only while no `.h(..)` override
  is applied to the element. Wrapped visual lines do not drive the
  vertical follow, and a multiline field has no visible scrollbar;
  wheel scrolling over the focused field still works.
- **VirtualList precision:** offsets are `f32`; past ~16.7M px (~840k rows at
  20px) integer precision degrades.
- **Dialogs block the UI thread** (synchronous `rfd` file dialogs); async
  dialogs are deferred. Clipboard init failures retry after a 1 s
  cooldown (T37f) instead of latching permanently.
- **Wrapped-line Up/Down:** `Cx::edit_text` supplies the runtime's text
  engine measure plus the focused field's laid-out inner width (T27d/
  T35b), so ArrowUp/Down travel wrapped visual lines preserving
  measured x and single-line fields scroll by shaped prefix widths.
  The kit's unmeasured `handle_key` keeps the logical-line +
  approximation behaviour for engine-less callers. Caret/selection
  *painting* is alignment- and bidi-correct via parley
  cursor/selection geometry (T35b).
- **Timers/tasks:** there is no task-spawn runtime by design (no spawn
  API, priorities, or persistence — `docs/APP_LIFECYCLE.md`). `Cx::after`
  returns a `TimerId` for cancellation; owned work uses the Phase 7a
  token seam (`TaskSlot`/`TaskToken`, `Cx::after_tagged`,
  `WakeupSender::send_tagged`): cancelled, superseded, dropped-owner,
  and post-shutdown results are dropped by the runtime at delivery.
  Untagged timers/workers keep the older behaviour while running and
  are dropped after shutdown. Drops at the 1024 caps are reported via
  `last_error`.
- **Lifecycle:** there are no suspend/resume events. `PlatformEvent`
  has no `Suspended`/`Resumed` variants, the winit backend does not
  forward them, and `zelo-web` has no `visibilitychange` listener, so
  apps cannot pause work on OS suspend (timers keep their deadlines;
  `FocusChanged(false)` is only a window-focus hint). The Phase 7
  reference app is verified headlessly (journeys + PNGs) and its
  macOS launch/first render **PASS** (2026-12-11, screenshot
  reviewed — see `docs/PLATFORMS.md`); its Windows/Linux native runs
  and any browser run of it are **NOT VERIFIED** (no such host here —
  see `docs/APP_LIFECYCLE.md` for the exact missing seams).
- **macOS integration (fix-batch Phase 7):** every desktop window gets
  a default App/Edit/Window menu unless `WindowOptions::menu_bar`
  supplies a custom spec (the `menu-bar` feature is now a compatibility
  no-op; `muda` is a plain non-wasm dependency). Edit items and
  Minimize/Zoom/Close are regular items routed through the
  runner/runtime — *not* `PredefinedMenuItem` selectors, which target
  the first responder (a winit view is not a text field) and would
  silently no-op while consuming the key equivalent; Quit likewise
  routes through the veto-aware close path. The human app name comes
  from `WindowOptions::app_name` (menu item titles) and, for the
  menu-bar/Dock name, from the `.app` bundle's `CFBundleName` —
  `scripts/package_app.sh` + `assets/Zelo.icns` produce such a bundle;
  a bare binary still shows its executable name there. Windows get
  `WindowOptions::min_size` (default 480×360, enforced by the WM) and
  a first frame centred on the primary monitor clamped to its visible
  frame (28pt menu-bar inset; no remembered frame, and AppKit saved
  state can still restore an older frame). The window is shown only
  after its first present (H9). OS appearance is followed live via
  `ThemeChanged` (catalog/reference start in the OS theme; an explicit
  toggle pins an override; explicit `with_theme` stays pinned for
  tests/goldens). There is no automatic light/dark following in
  `App::theme` itself (fixed default `Theme::dark()`): an app that wants
  OS following handles `ThemeChanged` and flips its own override.
  Accessibility display settings (Reduce Motion /
  Increase Contrast / Reduce Transparency) are probed on macOS by
  reading `com.apple.universalaccess` through `defaults` (the objc2
  getters are `unsafe fn`s this workspace denies; the domain is
  read-only to scripts on macOS 26) and delivered as
  `AppEvent::AccessibilityChanged` + `Cx::accessibility()`; Reduce
  Motion also drives the runtime motion registry. macOS has no global
  UI text-scale API — `Theme::with_text_scale` is the app-level hook.
  The caret blinks at ~0.53s on native targets (timer-scheduled, reset
  on typing/focus/window activation, paused while inactive; web keeps
  a static caret until P8), in theme caret/selection colours —
  `NSColor` insertion/selection colours have no safe-Rust query under
  the unsafe deny, so the theme tokens remain the documented override.
  Scrollbars are app-owned (the OS "Show scroll bars" setting is
  ignored; natural scroll direction follows the OS delta). Drag hover
  (`HoveredFile`/`HoveredFileCancelled`) and drops are delivered;
  consumers are app code (catalog toast, notes drop zone).
- **Touch:** only the first active touch drives the pointer; additional
  simultaneous touches are ignored. Back/Forward mouse buttons, multi-char
  `Character` keys beyond the first char, and the fixed 24px wheel line are
  documented platform-surface limits.
- **Web input surface (remaining gaps):** Right-click raises
  `ContextMenu` only on the keyed interactive target
  under the pointer, matching native. During a pointer-captured drag
  the browser suppresses `pointerleave` until release, so hover clears
  on the outside `pointerup` rather than at the canvas boundary.
  The semantic mirror forwards only Click (press/release at the
  node's centre) and Focus (tabbing the runtime ring to the node);
  Increment/Decrement/Expand/Collapse/SetTextSelection are not
  forwarded on web, DOM focus stays on the canvas (the focused
  mirror node is marked with `data-zelo-focused` instead), and
  there are no full ARIA widget patterns (roving tabindex,
  composite keyboard handling) yet.
  Browser-verified behaviour is whatever `docs/WEB_CHECKLIST.md`'s run
  record says — nothing more.
- **Web page behaviour (fix-batch Phase 8):** the runtime cursor is
  applied to `canvas.style.cursor` (pointer over controls, text over
  text inputs, written only on change). The mirror carries names in
  `aria-label` only — never text content — so browser find returns
  0/0 instead of selecting the hidden tree; canvas text is therefore
  not findable, selectable or copyable by browser means, and
  screen readers keep the same names/roles. The demo page adds a
  loading spinner, a visible error state with reload on module
  failure, `theme-color`/favicon, `prefers-color-scheme` page chrome,
  and seeds/follows the OS colour scheme into the app
  (`ThemeChanged` before the first frame; pinned themes ignore it).
  Touch: the demo page relaxes the canvas to `touch-action:
  manipulation` after init, so pinch-zoom works while scrollbar
  drags still drive the canvas (generic `mount` hosts keep the
  inline `none` unless they override it the same way). Controls stay
  34 CSS px — below the 44 px touch guidance — as a scoped exception:
  there is no coarse-pointer density mode. Composition still reports
  no caret anchor (`cursor: None`): a proxy-textarea anchor was
  implemented and measured at +1,247 B gz (1,162 B over the
  1,572,864 cap) and reverted, so candidate-window placement near
  the caret is **NOT VERIFIED** on web. The caret stays static on
  web (the Phase 7 blink is compiled out on wasm32 for the budget).
- **Performance claims:** README perf numbers are medians of five
  `cargo run --release -p zelo-cli -- bench --json` runs on an Apple M4
  (2026-12-11), with scaling rows from
  `cargo test --release -p zelo --test perf_scale -- --nocapture`
  (see `docs/PERFORMANCE.md` for method, the rebuild decision, and the
  pre-Phase-6 curve); release perf budgets (idle 5 µs, catalog hover
  100 µs, 4k rebuild 12 ms, 10k rebuild-path hover 16.6 ms, 100k scroll
  5 ms, declarative scaling 1/2/3 ms; `perf_budgets`, `perf_scaling`,
  `perf_scale` and `scale_large_scenes`) run in CI on one macOS runner,
  but "0% idle CPU" describes the sleep-until-deadline event loop
  design, not a guarantee on every platform. Idle uses the median of
  100 frames because parallel full-suite load spikes the mean.
- **Allocations/RSS (measured, Phase 6):** idle frames allocate 0;
  declarative hover ~97 allocs/21.8 KB per frame at 10k rows; rebuild
  frames ~19.5k allocs/37.8 MB at 10k (freed the same frame) — the
  rebuild path is not zero-allocation. One residual: `merged_into`
  on >64 rects allocates a temporary grid scratch per call (the
  runtime coalesces first, so this is the renderer's defensive
  path; `coalesce` reuses retained scratch). RSS is flat over 60 s
  headless (counter-shaped 15.4 MiB, notes-shaped list 25.0 MiB,
  10k-row grid 82-84 MiB; no window/presenter included). Method and
  cache inventory: `docs/PERFORMANCE.md`.
- **Gradient stops over the cap:** directly constructed gradients
  with more than 32 stops are resampled uniformly to 32 at paint
  emission, preserving first and last colours exactly (V6-27);
  builder `with_stop` still ignores additions beyond 32.
- **Icon-mask cache bound:** count-bounded (64 entries, clear-all on
  exceed), not byte-bounded — aggregate bytes are 64 × one icon's
  mask at paint size; image/path stores bound per-item size, with
  item count owned by the app's explicit uploads/releases.
- **Sweep viewport:** `zelo_harness::sweep`/`sweep_items` resize the agent
  to each `ViewportSpec` (size and scale) before settling, so a factory
  that ignores the spec cannot pass a viewport it never rendered.
- **Harness scale:** `Agent::try_new`/`Agent::resize` clamp device-pixel
  ratios below 1.0 to 1.0 (the renderer requires scale ≥ 1.0);
  non-finite or non-positive scales are rejected.

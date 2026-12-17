# Web browser checklist

The exact browser pass that decides whether `zelo-web` may be called
"checked against the checklist". Web stays **experimental** (see
`docs/LIMITATIONS.md`) regardless — the run record at the bottom shows
exactly which steps were verified in which browser, and two steps
(10, 11) remain unverified. Rendering in a browser is not, by itself,
a support claim (`prompts/ZELO_VISION.md` §14). Steps 10/11/16 were
then closed by the scripted host-check run (2026-12-17, below).

## Status of this document

- Written for Phase 3 (2026-12-11). The Phase 3 implementer had **no
  browser available** and ran only step 12 (bundle size) plus the
  native tests below. The main session then ran the browser pass in
  the in-app Chromium (macOS, 1056×971, dpr 1, 2026-12-11): steps
  1–9, 3b and 12 **pass**. Web remains experimental — this pass is
  no production-readiness claim. The Phase 4b semantic mirror
  steps 13–15 then **passed** in the same in-app Chromium
  (2026-12-11, after the pruning/plain-text fix). Steps 10, 11 and
  16 **pass** as of the scripted host-check run (2026-12-17,
  headless Chrome on the dev Mac — see Setup): the minimal host
  page the steps always required now exists
  (`scripts/build_web_host.sh`), DPR comes from
  `--force-device-scale-factor` (the in-app Chromium offers no
  emulation), and the unmount assertions are the page's own
  `HOSTCHECK` lines, fault-proven by a no-op-unmount rebuild going
  red on exactly those checks.
- Native equivalents that *were* run (`cargo test -p zelo-web`, plus
  the workspace gate): the context-menu target resolution, the
  focus-loss conjunction tracker, lowercase ASCII chords, and wheel
  line/page conversion are pure-tested on the host; pointer-leave /
  focus-loss clearing of hover/press is covered by the runtime
  suites (`interaction_matrix`, `lifecycle`). These prove the mapping
  logic; the browser pass above proves the event delivery for the
  steps it ran.

## Setup (exact commands)

```bash
./scripts/build_web.sh        # builds the catalog demo into crates/zelo-web/www
python3 -m http.server --directory crates/zelo-web/www 8000
```

Open <http://localhost:8000/> with DevTools open on the Console tab.
Record the browser name/version and OS in the run record. The demo
page is `crates/zelo-web/www/index.html` (canvas `#zelo-canvas`,
100vw × 100vh) and mounts the component catalog through the
`catalog` feature.

Scripted host-check (steps 10/11/16, no DevTools needed):

```bash
./scripts/build_web_host.sh     # minimal host app (no catalog) into www-host
./scripts/run_web_host_check.sh # headless Chrome at DPR 1 / 1.5 / 2.0
```

The host page (`crates/zelo-web/www-host/host.html`) keeps its
`WebHandle`, drives clicks through the mirror and through canvas
coordinates, unmounts via the exported `zeloUnmount`, and prints
one `HOSTCHECK PASS|FAIL <name> <detail>` line per assertion into
the DOM for the runner to grep.

## Steps

### 1. Load

- **Do:** reload the page.
- **Expect:** the catalog overview renders (sidebar + stage) with no
  red errors in the console. Test typing/clicking works immediately
  (the canvas takes focus on the first press).

### 2. Sidebar navigation

- **Do:** click several sidebar entries (e.g. Buttons, then Virtual
  List, then Context Menu).
- **Expect:** each click switches the stage page; hover and pressed
  styles track the pointer; no console errors. (Native equivalent:
  catalog journeys in `crates/zelo/tests/catalog_headless`.)

### 3. Typing at a clicked caret (case preserved)

- **Do:** open a page with a text field (e.g. the Text Input page),
  click in the middle of the field text, then type `Zz9`.
- **Expect:** the caret lands where you clicked (not at the end);
  the field shows `Zz9` with the original case. Uppercase-first
  typing also proves the lowercase-chord fix (Phase 3 A3) did not
  case-fold `Text` events — chords lowercase, text does not.
  (Native equivalent: `dom_key_and_button_mapping`.)

### 3b. Command-palette chord

- **Do:** press Meta+K on macOS (Ctrl+K elsewhere) with the canvas
  focused. Then press Escape.
- **Expect:** the catalog command palette opens; Escape closes it.
- **Recorded run (2026-12-11):** a synthetic `keydown` with
  `key="K"`, `metaKey=true` opened the palette — proving the
  lowercase-chord fix (A3) matches the primary+K binding while
  `Text` events preserve the original case (step 3 still showed
  `Zz9`).

### 4. IME composition commits once

- **Do:** in the same field, compose `é` — macOS: Option+e, then e;
  Windows: your IME/dead-key path for `é`; Linux: IBus/Fcitx compose.
- **Expect:** the preedit shows while composing and `é` appears in
  the field **exactly once** on commit (no duplicated echo from the
  keydown path; the bridge suppresses `Text` while composing).

### 5. Right-click context menu, Escape, focus

- **Do:** on the Context Menu page (Overlays → Context Menu),
  right-click the playground **"Open context menu" button** (a keyed
  interactive control). Then press Escape.
- **Expect:** the browser's own context menu never appears; the
  catalog menu opens at the pointer (clamped inside the window) and
  the preview's **Open** prop reads `on`. Escape closes the menu and
  the focus ring is on the button you right-clicked (the press
  focused it; focus is not lost to the page body).
- **Note (native-identical):** right-clicking the labelled
  "Right-click this target" row, empty stage space, or a disabled
  control opens nothing — `AppEvent::ContextMenu` is raised only for
  the keyed interactive target under the pointer, exactly as on
  native (`hit_interactive_key`). This is the runtime contract, not
  a web gap; the row is neither keyed nor a control role.
  (Native equivalents: `context_menu_targets_the_keyed_control_under_the_pointer`,
  `v031_features` secondary-press tests.)

### 6. Pointer leave clears hover

- **Do:** hover a button until its hover style shows, then move the
  pointer out of the browser window (or off the canvas).
- **Expect:** the hover style clears (no stuck highlight when you
  return; moving back in re-hovers only on actual movement over the
  control). While a press+drag is in progress, leaving does *not*
  cancel the drag — pointer capture keeps delivering moves until
  pointerup.
  (Native equivalent: `PointerLeft` clearing in `interaction_matrix`.)

### 7. Window/canvas blur clears press and focus state

- **Do:** press-and-hold a button (pressed style visible), then
  Alt-Tab to another app. Release the mouse outside the window.
  Return and click the button once.
- **Expect:** the pressed style clears on blur and the outside
  release does **not** activate the button (count/state unchanged);
  the subsequent normal click activates exactly once. Repeat the
  press-hold part while dragging a slider: the drag must end on
  blur (the value stops following the pointer on return).
  Clicking into DevTools or the address bar (window blur) and back
  behaves the same. (Native equivalents:
  `focus_tracker_reports_only_conjunction_transitions` for the
  double-source dedup; `interaction_matrix`/`lifecycle` for the
  runtime clearing.) Synthetic dispatches must establish window
  focus first — the tracker only reports transitions out of a
  focused conjunction, so a blur dispatched before any focus edge
  is (correctly) a no-op.

### 8. Wheel on a virtual list

- **Do:** open the Virtual List page, hover the list, scroll down
  several wheel notches, then up.
- **Expect:** rows scroll smoothly in both directions and stop at
  the ends; the page itself does not scroll. Line-mode wheels move
  24 logical px per line (three lines ≈ 72 px of offset), matching
  native — noticeably more than the pre-Phase-3 web factor of 16.
  (Native equivalent: `wheel_deltas_match_native_line_and_pixel_semantics`.)

### 9. CSS resize 1000×700 → 700×520

- **Do:** with the window at 1000×700, resize it to 700×520 (drag a
  corner, or DevTools device emulation with those CSS pixels).
- **Expect:** the layout reflows (compact sidebar behaviour kicks
  in), the canvas backing store resizes without a blank/flashing
  frame, text stays sharp, and clicks still land on the controls as
  drawn. (ResizeObserver path, not just window resize.)

### 10. DPR 1.5 and 2.0

- **Do:** at each emulation DPR (DevTools device toolbar → DPR
  override 1.5, then 2.0; or move the window between a Retina and a
  non-Retina display): in the console run `window.devicePixelRatio`,
  then hover/click a few controls and type in a field.
- **Expect:** `devicePixelRatio` reports the emulated value; the
  rendering is sharp (crisp text at 1.5/2.0, no blurry upscale);
  hit positions match what is drawn at both densities.

### 11. Unmount removes listeners (host-app step)

The catalog page's `start` entry intentionally forgets its handle,
so unmount cannot be exercised there. Use a minimal host page/app
built on `zelo_web::mount` **without** the `catalog` feature, keeping
the returned `WebHandle` — `crates/zelo-web/www-host/host.html`
(built by `scripts/build_web_host.sh`, driven by
`scripts/run_web_host_check.sh`) is exactly that page, and the
scripted run is the recorded step-11 evidence. The manual
DevTools variant:

- **Do:** mount, confirm interaction works, then call
  `handle.unmount()` (or drop the handle). In the DevTools console:
  `getEventListeners(document.getElementById('zelo-canvas'))` (Chrome;
  Firefox: inspect via the event-listener panel). Then move/type on
  the canvas and resize the window.
- **Expect:** every registered listener is gone (`pointermove`,
  `pointerdown/up/cancel/leave`, `contextmenu`, `wheel`, `keydown/up`,
  composition events, canvas+window `focus`/`blur`, window `resize`,
  the reduced-motion `change`), the `ResizeObserver` is disconnected,
  and the canvas no longer reacts to input or resize.

### 12. Bundle size (budget gate)

- **Do:** `./scripts/build_web.sh`.
- **Expect:** raw and gz sizes print; the script fails (non-zero
  exit) if the gzipped wasm exceeds the budget (1.5 MiB default;
  override only deliberately via `ZELO_WEB_GZ_BUDGET_BYTES`).
- **Recorded (implementer, 2026-12-11, Apple M4, release build):**
  raw 3,401,790 bytes; gz 1,354,666 bytes (`gzip -c`, default level)
  — inside the 1.5 MiB (1,572,864 B) budget. Baseline before Phase 3
  was 3,398,075 raw / 1,353,417 gz. `wasm-pack` already runs
  `wasm-opt` when available, so the script adds no separate
  `wasm-opt` dependency.

### 13. Semantic mirror snapshot shows roles/names/states (Phase 4b)

- **Do:** open the Slider page. In the console:
  `document.querySelectorAll('#zelo-a11y [data-zelo-node]').length`,
  then inspect the element with `aria-label="Volume"`:
  `document.querySelector('[aria-label="Volume"]')?.outerHTML`.
  Open the Checkbox & Radio page and repeat for `aria-label="Checkbox"`.
  On the Button page, inspect the "Disabled" mirror element.
  (Chrome: also open DevTools → Accessibility for the AX snapshot.)
- **Expect:** `#zelo-a11y` exists as a sibling of the canvas with
  `role="group"` and `aria-label="Application controls"` (a named
  root); the Volume element has `role="slider"` and
  `aria-valuenow`/`valuemin`/`valuemax` in the slider's own 0..1
  range (e.g. 0.62 on a 0–1 slider) — the page's "62%" is the app's
  display formatting and the mirror does not carry a percent
  string, and no `aria-valuetext` is emitted (there is no
  display-text field, and a raw `f64` string must never be
  announced). The Checkbox element has `role="checkbox"` and
  `aria-checked` matching its painted state and **no duplicate
  text child** (note: the page's a11y panel also contains
  legitimate role-less text nodes whose text is "Checkbox", so a
  global "exactly one element named Checkbox" count is the wrong
  expectation); the Disabled element has `aria-disabled="true"`.
  Semantically empty layout wrappers are pruned (no unnamed
  `generic` elements), and label text is a plain element with
  **no** `role` attribute (there is no ARIA `text` role) carrying
  its text content. The canvas keeps `aria-label="Zelo
  application"`, has no `role="img"`, and remains the focused
  element for keyboard input.
  (Native equivalents: `mirror_carries_roles_names_states_and_skips_hidden_and_duplicates`
  and `mirror_prunes_bare_wrappers_and_keeps_semantics` in
  `zelo-web`; `a11y_components` one-name tests.)

### 14. Focusing a control updates the mirror (Phase 4b)

- **Do:** click the canvas, Tab to a named control (e.g. "Volume"
  on the Slider page). In the console:
  `document.querySelector('[data-zelo-focused="true"]')?.getAttribute('aria-label')`
  and `document.activeElement === document.getElementById('zelo-canvas')`.
- **Expect:** exactly one mirror element carries
  `data-zelo-focused="true"` and it is the focused control; DOM
  focus stayed on the canvas (`activeElement` is the canvas), so
  typed keys and arrows still drive the app. **Focus limitation:**
  runtime focus is only *marked* in the mirror — DOM focus never
  moves to a mirror element, so whether a screen reader announces
  the moved focus is **NOT VERIFIED**; the only focus *sync* beyond
  the marking is the `focusin` forwarding in step 15's path. Do not
  record this step as a screen-reader focus pass.

### 15. Clicking a mirror node activates the app (Phase 4b)

- **Do:** on the Button page, run
  `document.querySelector('[aria-label="Primary"]')?.click()` (or
  activate the element from the AT browse cursor).
  Then click the canvas and press a key.
- **Expect:** the app reacts exactly as for a pointer click on the
  button (its visual/props state changes); no console errors;
  subsequent keyboard input still works. This is the synthesised
  press/release-at-centre path — Increment/Decrement/Expand/
  Collapse/SetTextSelection are **not** forwarded from the mirror
  in this phase (see `docs/ACCESSIBILITY.md`).
  (Native equivalent: `mirror_click_synthesis_activates_only_enabled_controls`
  in `a11y_web_contract`.)

### 16. Unmount removes the mirror (Phase 4b, host-app step)

- **Do:** in the step-11 host-app setup (a minimal app keeping its
  `WebHandle`), after `handle.unmount()`: 
  `document.getElementById('zelo-a11y')`.
- **Expect:** `null` — the container is removed on drop, with the
  listeners. The catalog `start()` forgets its handle, so this
  step shares step 11's host-app limitation — discharged by the
  same scripted host-check run (step 16 PASS in the run record).
  (Native equivalent: `AccessMirror`'s `Drop` removes the
  container; only the registry drop is host-tested.)

## Run record

Filled by whoever actually runs the steps. "—" = not run.

| Step | Result | Browser / OS | By / date | Notes |
|---|---|---|---|---|
| 1. Load | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | catalog rendered, 0 console errors, canvas fully painted |
| 2. Sidebar navigation | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | TextInput & Textarea, Context Menu, VirtualList opened; no errors |
| 3. Typing at caret | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | field `Zz9`, Characters 3; case preserved |
| 3b. Command-palette chord | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | synthetic `keydown` `key="K"` + `metaKey` opened the palette (lowercase chord matches primary+K; `Text` keeps case) |
| 4. IME `é` once | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | synthetic composition committed `é` exactly once; field `Zz9é`, Characters 4 |
| 5. Context menu + Escape | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | right-click on keyed "Open context menu" opened menu, Open on; Escape closed, Open off, focus ring back on button; unkeyed row raises nothing (native-identical) |
| 6. Pointer leave | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | hover hash changed on hover, changed back after `pointerleave`; no stuck highlight |
| 7. Blur clears press/focus | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | window focus established first, then press-hold + window blur + outside release: no activation, focus ring remained on button |
| 8. Wheel virtual list | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | line-mode `deltaY=3` moved Offset 0 → 72 px (24 px/line); 17 of 100000 mounted |
| 9. CSS resize 700×520 | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | backing store 700×520, layout reflowed, fully painted, no errors |
| 10. DPR 1.5 / 2.0 | **PASS** | headless Chrome, macOS (dev Mac) | verification sprint, 2026-12-17 | `--force-device-scale-factor=1.5/2`: `devicePixelRatio` reported 1.5/2, backing store exactly client×DPR (1200×900, 1600×1200 on an 800×600 canvas), centre canvas-coordinate click incremented the counter at both DPRs (oversized full-canvas button, so this pins the pointer/DPR mapping, not fine-grained hit boxes) |
| 11. Unmount cleanup | **PASS** | headless Chrome, macOS (dev Mac) | verification sprint, 2026-12-17 | scripted host page (step-11 setup below): after `zeloUnmount()`, pointer/keyboard dispatch and a CSS resize change nothing — backing store frozen, no re-mount; a no-op-unmount rebuild fails exactly these checks |
| 12. Bundle size | **PASS** | n/a (native build) | P3 implementer, 2026-12-11 | raw 3,401,790 B; gz 1,354,666 B ≤ 1.5 MiB budget |
| 13. Mirror snapshot | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | Overview mirror 143 elements, generic 4 (all named), 0 `role="text"`, 0 unnamed generics; `#zelo-a11y` role=group + label; Volume slider role=slider, valuenow 0.62 (0..1), min 0, max 1; Checkbox role=checkbox aria-checked=true with no duplicate text child (plus two legitimate role-less "Checkbox" panel texts); Disabled role=button aria-disabled=true |
| 14. Mirror focus sync | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | Tab from canvas: exactly one `data-zelo-focused="true"` ("Open command palette"), `activeElement` is the canvas, visual focus ring matches (SR focus announcement itself remains NOT VERIFIED — see step 14) |
| 15. Mirror click activates | **PASS** | in-app Chromium, macOS, 1056×971, dpr 1 | main session, 2026-12-11 | `[aria-label="Open context menu"][role=button]` click opened the catalog menu, preview Open on; no console errors; keyboard still works |
| 16. Unmount removes mirror | **PASS** | headless Chrome, macOS (dev Mac) | verification sprint, 2026-12-17 | same scripted run as step 11: `document.getElementById('zelo-a11y') === null` after unmount at DPR 1/1.5/2 |

# Web browser checklist

The exact browser pass that decides whether `zelo-web` may be called
"checked against the checklist". Web stays **experimental** (see
`docs/LIMITATIONS.md`) regardless — the run record at the bottom shows
exactly which steps were verified in which browser, and two steps
(10, 11) remain unverified. Rendering in a browser is not, by itself,
a support claim (`prompts/ZELO_VISION.md` §14).

## Status of this document

- Written for Phase 3 (2026-12-11). The Phase 3 implementer had **no
  browser available** and ran only step 12 (bundle size) plus the
  native tests below. The main session then ran the browser pass in
  the in-app Chromium (macOS, 1056×971, dpr 1, 2026-12-11): steps
  1–9, 3b and 12 **pass**; steps 10 and 11 are **NOT VERIFIED** for
  the exact reasons in their run-record rows. Web remains
  experimental — this pass is no production-readiness claim and
  covers no accessibility mirror.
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
the returned `WebHandle`:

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
| 10. DPR 1.5 / 2.0 | **NOT VERIFIED** | in-app Chromium (reports dpr 1) | main session, 2026-12-11 | the in-app Chromium offers no DPR emulation; fractional-DPR rendering/hit accuracy unverified |
| 11. Unmount cleanup | **NOT VERIFIED** | — | main session, 2026-12-11 | catalog `start()` forgets its handle and no minimal host page was built; native `MountListeners` tests cover the registry, not browser teardown |
| 12. Bundle size | **PASS** | n/a (native build) | P3 implementer, 2026-12-11 | raw 3,401,790 B; gz 1,354,666 B ≤ 1.5 MiB budget |

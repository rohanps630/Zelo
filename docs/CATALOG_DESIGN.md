# Zelo Catalog Rebuild — Design (Phase 1)

Status: **for approval**. Phase 1 builds the shell, the page template, and the
Button page end-to-end, plus the web build. The other pages migrate in
Phases 2–5 after sign-off. Baseline (Phase 0, `main` @ `f6cee17`):
`./run check` green, 274 tests passed in the gate run; every current page
rendered to `target/zelo-review/catalog-before/` (92 PNGs: 23 pages ×
dark/light × desktop 1100×740 / compact 360×640, via the sidebar).

Defects the baseline renders exposed, which this design fixes:

- Overview is a wall of `Go to X` chips (one wraps and overflows its button).
- Pages are a header plus one card of plain controls: no playground, no
  states, no code, no live a11y readout.
- The seven stateful widgets share one Stateful page; drawer, popover, and
  context menu have no page at all.
- Resizing desktop → compact kept the desktop tree clipped into the small
  surface (framework bug, fixed separately: `fix(zelo): rebuild the view
  when the viewport changes`).

## 1. Information architecture

Sidebar groups (unchanged names, current page marked with accent fill +
semantics `checked`):

| Category | Pages |
|---|---|
| Overview | Overview (sample screens, §7) |
| Display | Text, Badge, Progress, Image, Divider |
| Inputs & Controls | Button, Toggle & Switch, Checkbox & Radio, Slider, Range Slider, TextInput & Textarea, Number Input, Select, Combobox, Colour Picker |
| Data | Table, VirtualList, Tree |
| Overlays & Menus | Dialog, Toast, Menu, Tooltip, Popover, Drawer, Context Menu |
| Layout & Runtime | Card & Tabs, ScrollView, SplitPane, Worker, Collapsible, Accordion |

New pages vs today: Range Slider, Number Input, Combobox, Colour Picker,
Tree, Popover, Drawer, Context Menu (the last three + the first name are
split out of the shared Stateful page, which disappears). `PageId` grows;
`Catalog`/`Category`/`CatalogJob` keep their signatures, and `zelo check`,
`zelo-web`, `examples/catalog.rs`, `catalog_headless`, `golden`, and
`perf_budgets` are updated in the same commits that move them.

Navigation:

- Grouped sidebar; at compact width (< 640px) it becomes a drawer that
  replaces the stage, toggled by the `Components` button, dismissed by
  picking a page or Escape.
- Command palette: `Primary+K` opens a centred overlay with a filter field,
  fuzzy-matched pages (recent pages first, then title matches, then
  category matches), ↑/↓ to move, Enter to go, Escape to close without
  moving. The existing sidebar-filter shortcut moves to the palette; the
  sidebar keeps its own filter field.
- History: Back/Forward buttons in the top bar and `Primary+[` /
  `Primary+]`. Every `open_page` from user navigation pushes history;
  Back/Forward themselves do not.
- Theme toggle stays in the top bar (label = mode it switches to).

## 2. Page template (identical order on every page)

```
┌ Title (font_heading, Bold)          [category badge]
│ one-line purpose (font_md, text_secondary)
├ Preview ──────────────────────────── live, real runtime
│   the widget under its playground props; label `<Name> preview`
├ Playground ───────────────────────── controls bound to the preview props
├ States ───────────────────────────── Default · Hovered · Focused ·
│                                      Disabled · Error (where applicable)
│                                      side by side, declarative styles
├ Code ─────────────────────────────── El snippet for the *current* props
│                                      [Copy code]  (platform wording, §8)
├ Accessibility ────────────────────── role · name · states of the preview,
│                                      read from the retained semantic tree
└ Keyboard ─────────────────────────── one line per key the widget answers
```

Panels are `card(theme, title, …)` built by one generic `template` module;
page modules supply data (props, preview builder, snippet builder, keyboard
notes), never panel chrome. The stage top-bar/sidebar/scrollbar machinery is
unchanged.

Accessibility panel mechanics: the view only records which preview label to
describe; `Catalog::on_tick` reads that node's `role` and state flags
(`checked`, `disabled`, `expanded`, `invalid`, `numeric` when present) from
the retained tree and stores the words for the next view to paint. The
recompute is armed by navigation and by any activation (props may have
changed), and the tick's rebuild keeps sleepy frontends (web/native idle)
pumping for exactly the frames convergence needs — a view-side fix-up
would never run there. First frames show `—` until the recompute lands.

## 3. Playground model

Each page declares a small prop struct held on `Catalog` (one per page,
e.g. `ButtonProps { variant, disabled, label: TextEdit }`). Controls are
ordinary Zelo widgets bound to those fields:

- variant/size/length choices → segmented chips (`button_auto`, one
  `checked`-semantics row per option);
- boolean props (disabled, required, error) → `checkbox`/`toggle`;
- text content → `text_input` over a per-page `TextEdit`;
- numeric props (value, min/max, step) → `number_input` or `slider`.

The preview is a pure function of the props. The code snippet is generated
from the same props by the page's snippet builder, so preview and code can
never drift apart. Changing any playground control returns
`Update::Rebuild`; hovering never does (all interactive styling is
declarative: `button_auto`, `hover_*`/`active_*`/`focus_*`).

**One labelled exception:** the Switch preview keeps reading interaction
state through `Cx::state_of` for its spring thumb, and its page says so.
That is the single page allowed to rebuild on hover, and the perf test
asserts every other page rebuilds zero times on hover.

States strip: copies of the preview widget built with crafted
`InteractionState` values (`IDLE`, `.hover()`, `.press()`, `.focus()`,
`.disable()`, and the widget's error builder where one exists), each with a
distinct label (`<preview> · focused`, …) so harness clicks and
`state_of` never collide with the live preview. Copies are demos, not
controls: they are built from the current props, so the strip tracks the
playground.

## 4. Visual system

Everything from `Theme` — no literals except geometry the theme does not
cover (panel widths clamped to the window):

- Space: `space_xs` (4) inside a control, `space_sm` (8) between controls,
  `space_md` (12) inside a card, `space_lg` (16) card padding/gutter on
  compact, `space_xl` (20) page gutter on desktop.
- Type: `font_heading` page title, `font_md` body/purpose, `font_sm`
  control labels, `font_xs` captions/metadata. One scale, both themes.
- Radius: `radius_sm` controls, `radius_md` cards/panels, `radius_lg`
  palette/dialog.
- Buttons size to content (`button_auto` in a wrapping row); full-width
  only where a layout deliberately stretches (compact top-bar actions).
- Compact (< 640px): single column, sidebar as drawer, template panels
  stack; the states strip wraps instead of scrolling sideways.

## 5. Command palette behaviour (Phase 2 build)

Overlay panel (`radius_lg`, `surface_elevated`), anchored top-centre below
the top bar, width `min(560, window − 2·space_lg)`. Filter field autofocused
with text selected. Ranking: recent pages (last 5, most recent first) →
substring title matches → subsequence (fuzzy) title matches → category
matches. ↑/↓ moves an `active` row (accent fill, `expanded`-style
announcement via label), Enter opens, Escape closes and returns focus to
the previously focused control. Mouse hover paints the row but never
rebuilds the view (declarative `hover_bg`).

## 6. Compact layout

Existing behaviour, kept: header stacks brand + two full-width actions
(theme, Components); body is one pane (stage or sidebar drawer). The
palette is full-width-minus-gutters at compact. Back/Forward move into the
stage header row at compact so they stay reachable one-handed.

## 7. Overview sample screens (Phase 4 build)

Three composed screens, each built only from Zelo widgets, each linking to
the pages of the widgets it uses, each keyboard-only operable:

1. **Settings form** — `field`/`field_with` + required/email validators,
   text inputs, select, switch, primary/ghost actions; submit with an
   invalid field shows the linked error and moves focus to it.
2. **Data table** — sortable `table` with selection, a `VirtualList`
   detail pane, progress + badge status.
3. **File browser** — `tab`s, `tree`, `split_pane`, context menu, toolbar
   buttons; ←/→ collapses panes at compact width.

These replace the chip wall. The multi-page journeys in
`catalog_headless` become the integration tests of these screens.

## 8. Platforms

One small `catalog::platform` module owns every OS/browser decision;
pages never see a `cfg`:

| Concern | Decision |
|---|---|
| Shortcut labels | Pure `shortcut_text(mac_primary: bool, key: &str)`; labels take the macOS answer from `cfg!(target_os="macos")` natively and **Ctrl on wasm** (`label_uses_mac_primary()`), because the *keymap* primary modifier is compile-time `cfg!(target_os)` in `zelo-core` — in a Mac browser Ctrl+K works, so the label must say Ctrl+K (verified in the browser). Making wasm follow ⌘ in a Mac browser needs a runtime browser-platform probe feeding the keymap: recorded finding, not done (would be a framework change beyond a catalog workaround). |
| Clipboard | Copy button label from `copy_label()`: native `Copy code`, wasm `Copy code (in-app)`, and the confirmation toast says which clipboard received it. No async browser-clipboard path in the rebuild (would need a framework change in `zelo-web`); recorded as a follow-up. |
| Worker page | `worker_capability()`: `Thread` native, `Timers` on wasm32. Timer path schedules `CatalogJob` steps with `cx.after(..)`; never calls `std::thread::spawn` on wasm. |
| Fonts | `catalog` feature enables `zelo-cpu/bundled-font`, and `Runtime::with_backend` registers it, so native, web, and headless all shape with bundled Inter. |
| A11y copy | The panel reads Zelo's own semantic tree (works everywhere); copy never promises screen-reader support on web. |
| File dialogs | Not used. |

Web verification: `scripts/build_web.sh` (wasm-pack, `--features catalog`,
output git-ignored), served from `www/`, screenshotted in a browser at
desktop and ~360px. `www/index.html` instructions corrected to the
catalog build. `./run` and CI gain
`cargo check --target wasm32-unknown-unknown -p zelo-web --features catalog`.

## 9. Prelude widget → page map

Today = where the constructor is actually exercised on `main`.
Target = the page that owns it after Phase 3 (coverage test in Phase 5
derives the constructor list from `zelo::prelude` source and fails if a
target page mounts none of them).

Since ADR 0011 the prelude carries only the `*_auto` forms (plus the
unpaired constructors); the baked `InteractionState` names below are
`zelo_kit` constructors the catalog demos as specimens via kit paths,
not prelude exports.

| Constructor | Today | Target page |
|---|---|---|
| `text` | Text (+ everywhere) | Text |
| `badge` | Badge, shell | Badge |
| `progress` | Progress | Progress |
| `image` | Image | Image |
| `divider`, `divider_vertical` | Divider | Divider |
| `button`, `button_auto`, `button_styled` | Button (styled only) | Button |
| `toggle`, `switch` | Toggle & Switch | Toggle & Switch |
| `checkbox`, `radio` | Checkbox & Radio | Checkbox & Radio |
| `slider` | Slider | Slider |
| `range_slider` | Stateful | Range Slider |
| `text_input`, `textarea` | TextFields (via `TextEdit`) | TextInput & Textarea |
| `field`, `field_with` | TextFields (with) | TextInput & Textarea (+ Settings sample) |
| `number_input`, `number_input_styled` | Stateful (styled) | Number Input |
| `select`, `select_menu` | Select | Select |
| `combobox`, `combobox_styled` | Stateful (styled) | Combobox |
| `color_picker` | Stateful | Colour Picker |
| `tree` | Stateful | Tree |
| `table` | Table | Table |
| `card`, `tabs` | Card & Tabs | Card & Tabs |
| `scroll_view`, `scroll_view_stateful`, `scrollbar_interactive` | ScrollView page + shell scrollbars | ScrollView |
| `split_pane` | SplitPane + shell | SplitPane |
| `dialog` | Dialog | Dialog |
| `toast`, `toast_styled` | Toast (unstyled) | Toast |
| `tooltip` | Tooltip | Tooltip |
| `popover` | — (kit tests only) | Popover |
| `drawer` | — (kit tests only) | Drawer |
| `context_menu` | — (kit tests only) | Context Menu |
| `collapsible` | Stateful | Collapsible |
| `accordion` | Stateful | Accordion |
| `col`, `row`, `grid` | layout primitives everywhere (`grid` unexercised) | Layout & Runtime tour + samples |

Validators (`required`, `email_basic`, `min_len`, `max_len`, `first_error`)
are exercised by the TextInput page playground and the Settings sample.

## 10. Phase 1 build (this commit)

- `catalog::platform` module (shortcut text, copy wording, worker
  capability) with unit tests.
- `catalog::template` module: header with category, preview/playground/
  states/code/accessibility/keyboard panels.
- Button page on the template: variant + label + disabled playground,
  five-state strip, generated snippet with working Copy, live a11y panel.
- Shell: Back/Forward buttons + `Primary+[`/`]` and history stack
  (palette itself is Phase 2, behaviour specified in §5).
- Worker page driver gated through `platform::worker_capability()`
  (timers on wasm32; thread path unchanged on native).
- Bundled font on every platform (§8) and the wasm catalog check in
  `./run` + CI, `scripts/build_web.sh`, corrected `www/index.html`.
- Golden checksums regenerated deliberately (shell grew Back/Forward);
  the OS-dependent shortcut keycap stays masked.
- Framework faults found and fixed in their own commits (each with a
  failing-first test): viewport changes not rebuilding the view;
  declarative hover styles never repainting on leave in mixed
  state-reading views; the catalog feature not wiring the bundled font;
  `zelo-web` clearing its canvas in the ResizeObserver and rendering
  blank in a real browser.

Explicitly not in Phase 1: palette overlay, migration of the other 22
pages, Overview samples, per-page journey tests, hover-rebuild perf test
(Phase 5).

## 11. Findings carried forward (measured during Phases 2–5)

- **Zero-rebuild-on-hover: resolved for the core controls.** The kit
  now ships declarative `*_auto` variants (`toggle_auto`,
  `checkbox_auto`, `radio_auto`, `switch_auto`, `slider_auto`,
  `select_auto`, `select_menu_auto`, `tabs_auto`, `menu_auto`,
  `TextEdit::view_auto`) whose palettes match the styled forms exactly;
  paint emission resolves their styles for parts of a control
  (descendant inheritance, stopping at nested interactive boundaries),
  and the runtime's fast path is now **per control**: a hover/press/
  focus change rebuilds only when the changed control was actually
  read by the last view (aggregate getters register their channel —
  focus vs pointer — not the whole view). Measured after: hovering
  the Toggle & Switch demo and the Button preview costs zero view
  rebuilds (`perf_budgets`, `hovering_the_toggle_demo_is_paint_only`),
  dirty fraction unchanged at 0.26%. The rest followed in the same
  pass: table/tree rows, split handles, scrollbars,
  accordion/collapsible headers, number-input steppers, range slider,
  combobox, colour picker, context menu, and toast all have `*_auto`
  variants now, and the catalog is migrated throughout — the only
  remaining `state_of` read in catalog *view* code is the Button
  page's variant-demo row, which exists to show the styled form
  (including its disabled palette). Hovering anywhere else in the
  catalog is paint-only.
- **Mac-browser primary modifier + browser clipboard: resolved.**
  `zelo-platform::primary_modifier()` probes `navigator.platform` on
  wasm (Mac → Cmd); the runtime installs it into the keymap before
  `init`, so `KeyChord::primary` bindings and the catalog's shortcut
  labels agree in Mac browsers (⌘K keycap included). The wasm
  clipboard drives the real async `navigator.clipboard` API with an
  in-memory cache as its synchronous face (paste-after-external-copy
  can lag one read; documented on the type). Copy wording only claims
  the system clipboard when the API is actually reachable (secure
  context); otherwise it honestly says "(in-app)".
- **No monospace font family: resolved.** `FontFamily::{Sans,
  Monospace}` threads through node → layout measurement → paint spec →
  CPU shaping (and GPU cache keys); IBM Plex Mono is bundled next to
  Inter (OFL) and registered as the monospace generic, so code renders
  identically on every OS. The catalog code panel uses it.
- **Overview "Mounted nodes": moot.** The Phase 4 redesign removed
  that readout cell; nothing in `view()` reads `arena.len()` anymore.
- **`catalog_render` stays a local review tool** (decision): the
  ignored sweep in `crates/zelo/tests/catalog_render.rs` renders every
  page × theme × width to `target/zelo-review/` for human/LLM visual
  review on demand. CI uploads no PNG artifacts — the `TextOverflow`
  invariant, journeys, and golden checksums carry the mechanical
  coverage; eyeballing stays a deliberate local step, not a gate.

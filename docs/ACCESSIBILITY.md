# Accessibility contract

Accessibility is a tested contract in Zelo, not a tree dump
(`prompts/ZELO_VISION.md` §12: "a component that looks correct but
cannot be operated effectively with assistive technology is
incomplete"). This document is the durable form of that contract:

1. what every shipped component announces (the contract table),
2. what the machine checks on every run (and the exact tests), and
3. the manual assistive-technology checklist, with honest run
   records. **No screen-reader pass has been run yet** — every
   checklist row below is **NOT VERIFIED** until someone records a
   run. Do not read the green test suite as AT verification.

Status as of 2026-12-11 (Phase 4): the desktop contract is
machine-checked (semantic JSON state, one name per labelled control,
per-page role/name/state assertions, and a keyboard-only journey).
The web semantic mirror has landed (below) with its pure mapping
host-tested; browser steps 13–15 **pass** in Chromium (recorded in
`docs/WEB_CHECKLIST.md`), step 16 (unmount removes the mirror)
**passes** in the scripted host-check run (2026-12-17), and
screen-reader focus announcement is still NOT VERIFIED.

## What is machine-checked (run these)

```bash
cargo test -p zelo-paint access          # tree sync: roles, names, states, actions
cargo test -p zelo --test a11y_state_json     # JSON carries every announced state
cargo test -p zelo --test a11y_components     # one-name widgets, table/tree shape, keyboard journey
cargo test -p zelo --test catalog_coverage    # every catalog page's key control
cargo test -p zelo --test a11y_actions        # Increment/Decrement/Expand/Collapse handling
cargo test -p zelo --test a11y_text_selection # SetTextSelection handling
```

- **Semantic JSON** (`zelo_harness::dump_semantic_json`): each node
  carries `checked`, `numeric_value`/`numeric_min`/`numeric_max`,
  `expanded`, `disabled`, `invalid`, `required`, `description`,
  `live`, `level`, `value` (input-like roles), and `actions` (the
  advertised AccessKit action names, mirroring the rule table in
  `zelo-paint::access`). The shape is additive.
- **One name per labelled control** (V6-22): in `build_tree_update`,
  a `Text` child whose text/label equals its parent control's
  accessible name is not exposed in the tree (the arena node stays —
  it paints). This covers `checkbox_auto`/`radio_auto` rows and an
  unlabeled control whose synthesised name came from its caption.
  A non-duplicate text sibling stays exposed.
- **Per-page assertions** (`catalog_coverage.rs`):
  `A11Y_EXPECTATIONS` maps every catalog page (`PageId::ALL`) to its
  key control's role, name, and state, asserted against both the
  arena node and the AccessKit node — a missing page, wrong role,
  wrong name, or wrong checked/expanded/disabled/numeric state, or
  a disabled control advertising Click/Focus, fails the test.
- **Keyboard-only completion** (below): the reference `notes` app
  driven with no pointer at all.
- **Catalog sidebar + initial tree** (Phase 6, G1/J1/J2):
  `sidebar_is_a_named_list_with_selected_page_and_headings` and the
  roving-focus test in `crates/zelo/tests/phase6_a11y.rs` pin the
  sidebar as one named `List` ("Pages") of `ListItem` rows with
  `Heading` sections and exactly one selected page (never a
  checked/toggled button), in the arena, the AccessKit tree, and the
  semantic JSON; `ax_click_opens_dialog_and_drawer_...` and
  `ax_spot_checks_...` drive dialog/drawer/select/colour-picker/
  developer-info through AccessKit Click actions. On macOS the
  desktop bridge wakes the event loop when a client connects (or
  sends an action) and publishes the retained tree without waiting
  for input — a fresh client on an idle window no longer sees only
  window chrome; the request stays queued until the first presented
  frame so startup clients never receive an unlaid-out tree
  (`zelo-platform` bridge tests + live AX evidence in the Phase 6
  report; VoiceOver itself remains NOT VERIFIED).

### Keyboard-only completion script (reference app)

App: `crates/zelo/examples/notes.rs` (`cargo run --example notes -p zelo`
for the manual version; the scripted version is the test
`notes_example_completes_with_keyboard_only` in
`crates/zelo/tests/a11y_components.rs`).

1. Launch; press Tab until the draft field ("Note") is focused.
   Type `keyboard note`.
2. Tab until "Add note" is focused; press Enter.
   **Expect:** one note row "keyboard note" appears; the draft clears.
3. Tab until "About" is focused; press Enter.
   **Expect:** the About dialog opens and traps Tab.
4. Press Escape. **Expect:** the dialog closes.

Run record: **PASS** (scripted `Agent` over the real `Runtime`,
2026-12-11, headless — this proves keyboard focus/activation, not
screen-reader announcements).

## Web semantic mirror (Phase 4b)

`zelo-web` mounts a hidden `#zelo-a11y` container (`role="group"`,
`aria-label="Application controls"` — a named root) beside the
canvas whose elements mirror the visible semantic tree
(reconciled by arena id on every frame; removed on unmount;
semantically empty `Container`/`Group`/`ScrollView` wrappers are
pruned and their descendants reparented, and label text is a plain
element with no `role` attribute — there is no ARIA `text` role).
It is a mirror, not a DOM renderer: layout and paint stay on the
canvas, which keeps `tabindex` and keyboard/IME listeners (it
carries only a generic `aria-label` — deliberately not
`aria-hidden`, which would make a focusable element hidden, and
no longer `role="img"`).

Scope, exactly:

- **Coverage:** visible nodes only (virtualized rows report their
  mounted state; position/set-size are not synthesised). Roles,
  names (including the one-name rule), descriptions, string/numeric
  values, checked/selected, expanded, disabled, invalid, required,
  live politeness, and level (arena 0-based converted to ARIA
  1-based) are mirrored. Numeric values ride in the node's own
  range (`aria-valuenow`/min/max — e.g. a 0..1 slider mirrors 0.62
  while the page displays "62%" as app formatting); no
  `aria-valuetext` is emitted, because there is no display-text
  field and a raw `f64` string must never be announced. The
  runtime-focused node is marked with
  `data-zelo-focused="true"`; DOM focus itself stays on the canvas,
  so screen-reader focus announcement is **NOT VERIFIED** — the
  marking plus the `focusin` forwarding below are the only focus
  sync, and no screen-reader focus pass is claimed.
- **Forwarded actions:** Click (synthesised primary
  press/release at the node's centre through the runtime pointer
  path) and Focus (tabbing the runtime ring to the node), because
  `zelo-web` cannot name AccessKit action types without a new
  dependency. Increment/Decrement/Expand/Collapse/SetTextSelection
  are **not** forwarded on web in this phase, even though the
  desktop tree advertises them.
- **Verified:** the pure mapping and the synthesised event
  sequences are host-tested (`cargo test -p zelo-web`,
  `a11y_web_contract`). Browser steps 13–15 in
  `docs/WEB_CHECKLIST.md` **pass** (in-app Chromium, macOS,
  2026-12-11, main session: pruned snapshot, focus marking with
  DOM focus staying on the canvas, mirror click activation);
  step 16 **passes** (scripted host-check, headless Chrome,
  2026-12-17: `#zelo-a11y` is `null` after unmount), and
  screen-reader focus announcement remains NOT VERIFIED.
- **Not a full ARIA widget implementation:** no roving-tabindex
  pattern, composite-widget keyboard handling, or live-region
  announcement guarantees beyond the attributes above. Keyboard
  operation remains the canvas path.

## Desktop assistive-technology checklist

Setup for every row: build the catalog (`cargo run --example catalog -p zelo`),
open the page named in the row, start the screen reader, and use
only keyboard/virtual-cursor navigation. Exact announcement wording
differs between VoiceOver, NVDA, and Orca; the **role, name, state,
and value** in the Expect column must match.

- **VoiceOver (macOS):** toggle with Cmd+F5. Move with
  Ctrl+Option+Arrow keys (VO+Right/Left), activate with VO+Space,
  jump by heading with VO+U rotor or VO+Cmd+H.
- **NVDA (Windows):** toggle with Insert (desktop layout). Move with
  Arrow keys / Tab, activate with Enter/Space on buttons.
- **Orca (Linux):** toggle with Super+Alt+S. Move with Arrow keys /
  Tab, press Orca+Space to activate focused controls.

| # | Task (catalog page) | Steps | Expect (role / name / state) | Status |
|---|---|---|---|---|
| 1 | Focus order (any page) | Tab through the page from the top | Sidebar/page controls in visual order; no focus on invisible or disabled nodes; focus ring visible at every stop | **NOT VERIFIED** — no AT session run |
| 2 | Text field (TextInput & Textarea) | Open the page; Tab to the single-line field; type; ArrowLeft | TextInput role, its label as name, typed text as value; caret moves with arrows | **NOT VERIFIED** |
| 3 | Validation error (TextInput & Textarea, field helper) | Type a 2-character username (min-length rule) | Field announces invalid + required; description/error text linked ("at least 3 characters" class message); status text is a polite live region | **NOT VERIFIED** |
| 4 | Checkbox (Checkbox & Radio) | Open the page; navigate to "Checkbox" | CheckBox, name "Checkbox" announced **once**, checked state announced; Space toggles and the new state announces | **NOT VERIFIED** |
| 5 | Radio (Checkbox & Radio) | Navigate the radio options | RadioButton per option, name announced once, selected option's checked state announced | **NOT VERIFIED** |
| 6 | Switch & toggle (Toggle & Switch) | Navigate to "Toggle" and "Switch"; Space each | Switch role, pressed/checked state flips and announces | **NOT VERIFIED** |
| 7 | Slider (Slider) | Focus "Volume"; ArrowRight; Home; End | Slider role, numeric value + min/max announced; value changes by step and at the ends; increments announce the new percent | **NOT VERIFIED** |
| 8 | Tabs (Card & Tabs) | Focus the tab strip; Left/Right arrows; Enter/Space | Tab roles; only the active tab is selected; the panel content swaps | **NOT VERIFIED** |
| 9 | Menu (Menu) | Activate "Open menu" | Menu opens; MenuItem rows with names/shortcuts; Escape closes and focus returns to "Open menu" | **NOT VERIFIED** |
| 10 | Dialog (Dialog) | Activate "Open dialog" | Dialog role, modal announced; Tab cycles only inside the dialog; Escape closes and focus returns to the trigger | **NOT VERIFIED** |
| 11 | Popover (Popover) | Activate "Open popover" | Dialog role but **not** modal; Tab leaves the popover; Escape dismisses it | **NOT VERIFIED** |
| 12 | Table (Table) | Open the page; navigate rows and header buttons | Table > Row > Cell/Header hierarchy announced; selected row marked; "Sort:" header buttons present | **NOT VERIFIED** |
| 13 | Tree (Tree) | Open the page; move through rows | TreeItem per row with level (depth) announced — src (level 1 in 1-based AT terms) before widgets before button.rs; collapsed branches announce collapsed and expand on activation | **NOT VERIFIED** |
| 14 | Toast / live region (Toast, Worker Wakeup) | Activate "Show toast" / start the worker | Status text announced politely without moving focus; a dismiss control also exists | **NOT VERIFIED** |
| 15 | Text selection (TextInput & Textarea) | Focus the field; Shift+Arrow to select; (AT) request selection | Selected text is reported by the AT (SetTextSelection path is machine-tested; AT announcement unverified) | **NOT VERIFIED** |
| 16 | Disabled (Button page; any "· disabled" sample) | Navigate to "Disabled" | Announced as dimmed/disabled where reachable, never activatable by keyboard or AT click; no Click/Focus action advertised (machine-checked) | **NOT VERIFIED** |
| 17 | Progress (Progress) | Open the page; use Less/More | ProgressIndicator announces its numeric percent as it changes | **NOT VERIFIED** |
| 18 | Headings (any page) | Rotor/headings-list navigation (VO+U / NVDA H / Orca H) | Page title is a Heading; section titles are headings; no heading is skipped as a control | **NOT VERIFIED** |

Run-record template: append rows to the table's Status column
(`PASS`/`FAIL` + AT name/version + OS + date + initials). A FAIL
gets a regression test in the suites above before the fix, per the
repo testing discipline.

## Component contract

One row per shipped component family. "Name source" is where the
accessible name comes from; "Actions" lists only actions the tree
actually advertises (advertised actions all have runtime handlers —
see `advertised_actions_follow_the_role` in `zelo-paint`).
Future widgets must fill a row here (and the per-page table above)
before they ship.

| Component | Role (AccessKit) | Name source | Values / states | Actions | Focus behavior | Tests |
|---|---|---|---|---|---|---|
| Text | Label | node's text/label | text-selection range when set | — | not focusable | paint access tests; `a11y_text_selection` |
| Heading | Heading | node's label/text | — | — | not focusable | catalog per-page (page titles) |
| Badge | Label | label text | — | — | not focusable | catalog per-page (Badge page) |
| Divider | GenericContainer | — (unlabelled) | none | — | not focusable, pointer-transparent | catalog headless sweep |
| Card | GenericContainer (+ Heading title) | container label if set; title heading inside | none | — | container not focusable | catalog per-page (Card & Tabs) |
| Image | GenericContainer | container label if set | none | — | not focusable | catalog headless sweep |
| Progress | ProgressIndicator | label (may be empty) | numeric 0.0–1.0 | — | not focusable | catalog per-page (Progress, Worker) |
| Button | Button | label, else synthesised from descendant text (caption then not re-exposed) | disabled | Click, Focus | Tab stop when enabled; Enter/Space activates | paint access tests; `a11y_actions`; catalog Button page |
| Toggle | Switch | label | checked (toggled), disabled | Click, Focus | Tab stop when enabled | catalog per-page (Toggle & Switch) |
| Switch | Switch | label | checked (toggled), disabled | Click, Focus | Tab stop when enabled | catalog per-page (Toggle & Switch) |
| Checkbox | CheckBox | row label (text child paints the same words, not exposed — V6-22) | checked (toggled), disabled | Click, Focus | Tab stop when enabled | `a11y_components`; catalog Selection page |
| Radio | RadioButton | row label (same one-name rule) | checked (toggled), disabled | Click, Focus | Tab stop when enabled | `a11y_components`; catalog Selection page |
| RadioGroup | RadioGroup | label if set | grouping only | — | container | paint access tests (role table) |
| Slider | Slider | label | numeric + min/max, disabled | Click, Focus, Increment, Decrement | Tab stop; arrows/Home/End step | `a11y_actions`; catalog Slider page |
| Range slider | Slider | label | numeric (real min/max/value of the range state), disabled | Click, Focus, Increment, Decrement | Tab stop; arrows/Home/End step | catalog Range Slider page |
| TextInput / Textarea | TextInput | label (placeholder is not the name) | string value, invalid, required, description, disabled; text selection (caret/selection) | Focus, SetTextSelection | Tab stop; caret by click/keys; IME via runtime | `a11y_text_selection`; catalog TextFields page |
| Number input | Container labelled by field label; inner TextInput + stepper Buttons ("… decrease"/"… increase") | field label; stepper labels carry the numeric value | numeric on steppers (value/min/max), disabled at bounds | stepper Click/Focus; field Focus/SetTextSelection | Tab stops on field and enabled steppers | catalog Number Input page |
| Select | ComboBox trigger (+ Menu/MenuItem panel when open) | placeholder/selected label | expanded, disabled, selected option | Click, Focus, Expand/Collapse | Tab stop; activation toggles panel | `a11y_actions` (Expand/Collapse idempotence); catalog Select page |
| Combobox | ComboBox | label | expanded, selected value, disabled | Click, Focus, Expand/Collapse | Tab stop | catalog Combobox page |
| Color picker | Container + Sliders (Hue, Saturation, Value) | field label; slider labels | numeric per slider, disabled | slider Click/Focus/Increment/Decrement | sliders are Tab stops | catalog Colour Picker page |
| Tabs | Tab (in a tab strip) | tab label | selected (from checked), disabled | Click, Focus | roving/tab stops per kit; arrows move | catalog Card & Tabs page |
| Menu / Context menu | Menu > MenuItem | item label | disabled items; shortcuts in label text | Click, Focus (items); trigger Expand/Collapse | Tab/arrows in menu; Escape closes, focus restored | catalog Menu/Context Menu pages; `interaction_matrix` |
| Dialog / Drawer | Dialog | label | modal (Dialog/Drawer semantic role), disabled n/a | Focus (focusable children) | modal Tab trap; Escape = Dismiss | `hidden_dialog`; catalog Dialog/Drawer pages |
| Popover | Dialog (non-modal) | label | expanded on trigger | Click, Focus, Expand/Collapse | Escape dismisses; Tab leaves (no trap) | catalog Popover page; `keyboard_nav` |
| Tooltip | Label (hint text) | hint text itself | none | — | never focusable, pointer-transparent | catalog Tooltip page |
| Toast | Button, live=polite | "Dismiss toast" (message is body text) | live-polite announcements when text changes | Click, Focus (dismiss) | does not steal focus; dismiss is a Tab stop when enabled | catalog Toast page |
| Table | Table > Row > Cell / ColumnHeader | header titles; row label | selected row (from checked); sort buttons are Buttons | row Click/Focus; header-button Click | rows/headers focusable per kit; arrows walk selection | `a11y_components` (shape); catalog Table page |
| Tree | TreeItem (nested) | node label | level (0-based depth), expanded, selected (from checked) | Click, Focus, Expand/Collapse | arrows/roving per kit | `a11y_components` (levels); catalog Tree page |
| VirtualList / ScrollView | ScrollView + mounted rows (Text/ListItem-shaped content) | container label; row text | scroll offset is not announced as a value; only mounted (visible) rows exist in the tree | scrollbar slider Increment/Decrement where present | container not a Tab stop; rows per content | catalog VirtualList/ScrollView pages; `identity` (virtualized group) |
| Scrollbar | Slider | scrollbar label (e.g. "Page scrollbar") | numeric 0.0–1.0; disabled thumb styles still advertise no Focus | Increment/Decrement, plus Click by the slider role rule | deliberately not a Tab stop (T28c) | catalog headless sweep |
| SplitPane | Slider handles | "Outer split"/"Inner split" | numeric 0.0–1.0 (position), disabled | Click, Focus, Increment, Decrement | handles are Tab stops | catalog SplitPane page |
| Collapsible | Button header | "Section …" label | expanded (body unmounts when collapsed) | Click, Focus, Expand/Collapse | header Tab stop | catalog Collapsible page |
| Accordion | Button headers | "Section …" label | expanded per section (exclusive) | Click, Focus, Expand/Collapse | headers are Tab stops | catalog Accordion page |
| Field helper (`field_with`) | Container + Label + control (+ help/error Text) | field label on the control; error text linked as description | invalid/required on the control; error live region (polite) | per control | per control | catalog TextFields page (Email/Username samples) |
| Catalog sidebar | List > (Heading + ListItem rows) | list name "Pages"; row page titles; section headings `OVERVIEW`/`DISPLAY`/… | selected current page (from `checked`); heading level 0 (arena) | Click, Focus | one roving Tab stop (the selected row); Up/Down/Home/End/typeahead move in visual order; Enter opens the page | `phase6_a11y` tests; live AX evidence (Phase 6 report) |

Notes on deliberate limits (also in `docs/LIMITATIONS.md`):
catalog/widget headings carry no level other than the sidebar's
section headings (arena level 0, i.e. ARIA level 1; page/panel
headings are `Heading` nodes without `aria-level`, and only tree
rows otherwise publish a level); structured
multi-run text selection is a
single-run model (character indices address the text node itself);
virtualized content reports only mounted rows.

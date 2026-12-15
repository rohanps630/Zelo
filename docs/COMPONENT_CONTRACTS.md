# Component contracts (Phase 7a)

One contract per component family used by the reference application
(`crates/zelo/examples/reference/`), plus the required families the
app composes around. Each entry states: visual states, pointer /
keyboard input, focus behaviour, accessibility (role / name / value /
actions — the machine-checked subset is `docs/ACCESSIBILITY.md`),
theme tokens, responsive behaviour, errors, lifecycle, state
ownership (controlled vs uncontrolled), and the tests that own the
row. **No screen-reader announcement is claimed from these rows**:
every AT cell is NOT VERIFIED until a human session runs
(`docs/ACCESSIBILITY.md` checklist).

Conventions used below:

- **Controlled** = the app owns the value/state (`bool`, index,
  `TextEdit`, `TableState`, `SplitState`, `TaskSlot`…) and passes it
  in on every frame; the widget never mutates it. Almost everything
  in Zelo is controlled — there is no hidden widget state to reset.
- **Uncontrolled** would mean the widget keeps its own state between
  frames. Zelo's kit has none by design (stateless `*_auto` forms in
  the prelude; baked `InteractionState` forms kit-internal since
  ADR 0011); the only framework-held interaction state is runtime
  hover/press/focus.
- Disabled (all families): not focusable, pointer-transparent where
  the widget says so, never activates by pointer, keyboard, or AT
  action, and advertises no Click/Focus action. This is
  runtime-enforced, not per-widget (`interaction_matrix` tests).
- A primary pointer press focuses the pressed focusable control
  (runtime, Phase 7a gap G9); secondary presses, disabled controls,
  and empty space never take focus. Caret placement inside a text
  field on press remains app-side (`TextEdit::pointer_down` via
  `Cx::hit_test_text`), as the catalog does.

## Summary

| Component | State ownership | Role / name | Owning tests |
|---|---|---|---|
| Text field + validation (`field_with`, `TextEdit`) | controlled (`TextEdit` per field) | TextInput / field label | kit `field` tests; `a11y_text_selection`; reference journeys |
| Button (`button_auto`) | controlled (`enabled`) | Button / label | kit controls tests; `interaction_matrix` |
| Toggle / switch (`toggle_auto`, `switch_auto`) | controlled (`on`, `thumb`) | Switch / label, checked | catalog Toggle & Switch; reference journeys |
| Select / combobox (`select_auto`, `combobox_auto`) | controlled (`selected`, open bool / `ComboboxState`) | ComboBox / value label, expanded | kit select tests; `a11y_actions` Expand/Collapse |
| Dialog (`dialog`) | controlled (`open` bool in app) | Dialog / title; modal trap | `hidden_dialog`; reference journeys |
| Menu (`menu_auto`) | controlled (open bool in app) | Menu > MenuItem / labels | `interaction_matrix`; catalog Menu page |
| Popover (`popover_in_viewport`) | controlled (`PopoverState`) | Dialog (non-modal) / label | catalog Popover page; `keyboard_nav` |
| Table (`table_auto` + VirtualList composition) | controlled (`TableState` or app rows/selection) | Table > TableRow > Cell; sortable header = Button | kit `contract_gaps`; `a11y_components` shape; reference journeys |
| Tabs (`tabs_auto`) | controlled (selected index) | Tab / label, checked=selected | catalog Card & Tabs; reference journeys |
| Tooltip (`tooltip_in_viewport`) | controlled (app mounts on hover) | Label / hint text | catalog Tooltip page |
| Toast / live region (`toast_auto`) | controlled (message + presence in app) | Button "Dismiss toast", live=polite | kit toast test; reference journeys |
| Command palette (app composition) | controlled (`open`, query `TextEdit`, active index) | Dialog panel + TextInput field + rows | reference journeys; catalog palette pattern |
| Split pane (`split_pane_auto`) | controlled (`SplitState` ratio) | Slider handle / label, numeric | catalog SplitPane page |
| Progress (`progress_labeled`) | controlled (0.0–1.0 value) | ProgressBar / label, numeric | catalog Progress page; reference task panel |
| App shell (root composition) | controlled (theme, screen, viewport from `Cx`) | Container tree; headings | reference journeys + PNG reviews |

## Text fields and validation

- **States**: idle / hover / pressed / focused (caret + ring) /
  disabled / invalid / required. Invalid also shows the error line;
  helper text is suppressed while an error shows.
- **Input**: pointer places caret (measured hit-testing), wheel
  scrolls a multiline field by content, keyboard via
  `Cx::edit_field` (preferred: routes by the `TextEdit` instance id
  stamped by `view_auto` — no `.key(..)` needed, never by label) or,
  for explicitly keyed fields, `Cx::edit_text` after matching
  `cx.focused_key()` (arrows, Home/End, selection, undo/redo,
  clipboard, IME preedit/commit, repeats). Two same-label fields
  stay distinct under both routings.
- **Focus**: Tab stop; the runtime moves the ring by focus events
  and repaints old+new holders. Caret follows focus-following scroll
  when the app calls `Cx::scroll_focused_into_view`.
- **A11y**: TextInput role; name = field label (`field_with` sets it;
  placeholder is *not* the name); value = current text; `invalid`,
  `required`, and `description` (helper or error text) are linked;
  the error line is a polite live region labelled
  `"{label}: {message}"`. Actions: Focus, SetTextSelection.
  Announcements NOT VERIFIED.
- **Theme**: `input_bg`, `border`, `focus_ring`, `danger` for error,
  `text`/`text_secondary`/`text_muted`; all from `Theme`.
- **Responsive**: fields take the width the app gives them
  (`flex_grow` + `min_w(0)` squeezes instead of clipping); long
  errors wrap within the field column.
- **Errors**: validators are pure `&str -> Result<(), String>`
  (`required`, `min_len`, `max_len`, `email_basic`, `first_error`).
  `email_basic` is a typo check (one `@`, dotted domain, TLD ≥ 2),
  not deliverability. Submit-time vs live validation is the app's
  choice; `field_with` renders whichever verdict the app passes.
- **Lifecycle**: none held by the widget; the app's `TextEdit`
  survives unmount if the app keeps it (see reference Settings).
- **Controlled**: the `TextEdit` is app state; `view_auto` derives
  every caret/selection pixel from it.

## Buttons

- **States**: rest / hover / pressed / focused / disabled. Hover and
  press are fill-only (no border thickening — that read as focus);
  focus is the shared outer ring (`docs/INTERACTION.md`). Ghost rests
  with a hairline `border_strong` border so it reads as a control.
- **Input**: pointer press+release on the same node activates;
  Enter/Space on the focused button activates; AT Click activates.
  One reducer per button: `.on_press(msg)` → `App::on_message`
  (preferred whenever the click carries data; element messages
  rebuild exactly once, D2), *or* `.action(ID)` → `on_action`, *or*
  `.key(..)` + `AppEvent::Activate` — never two on one control
  (`ZELO-015` reports action+message, and the message wins).
  `on_press` also makes the node focusable and Button-roled when it
  has no role, so keyboard/AT activation needs no extra wiring.
- **Focus**: Tab stop iff enabled. Activation never fires on key
  repeat.
- **A11y**: Button role; name = label (a descendant text child with
  the same words is not re-exposed — the one-name rule). Actions:
  Click, Focus (absent when disabled).
- **Theme**: Primary = `accent*`, Secondary = `surface*`, Ghost =
  transparent with a `border_strong` hairline; outer ring =
  `focus_ring` on every variant (past a `focus_gap` of page).
- **Responsive**: fixed height (`control_h`); width is app-given;
  labels never wrap.
- **Errors**: none owned; disabled is the failure state.
- **Lifecycle**: stateless per frame.
- **Controlled**: `enabled` is app state; the click effect is app
  state.

## Toggle and switch

- **States**: on/off × hover/pressed/focused/disabled.
  `toggle_auto` is a pill whose knob (check trailing when on, minus
  leading when off) states on/off beyond the fill; `switch_auto` is a
  track + knob whose `thumb` (0.0–1.0) is an app-supplied animation
  position (typically a spring) on top of the logical `on` state.
  The off track is the mid-grey `switch_off` in both themes.
- **Input**: pointer click, Enter/Space, AT Click — all funnel to
  the app's one reducer, which flips `on`. Holding Space does not
  repeat-activate.
- **Focus**: Tab stop iff enabled; focus ring paints declaratively
  in `*_auto` forms.
- **A11y**: Switch role; name = label; value = `checked` (on/off).
  Actions: Click, Focus.
- **Theme**: on = `accent*`, off = `surface` (toggle) / `switch_off`
  (switch track); border `accent` vs `border_strong`.
- **Responsive**: fixed control size; rows around them wrap by the
  app layout.
- **Errors**: none owned.
- **Lifecycle**: stateless; a spring driving `thumb` is app state
  cleared on unmount by the app dropping it.
- **Controlled**: both `on` and `thumb` are app state (uncontrolled
  toggling does not exist — the widget must not flip itself).

## Select and combobox

- **States**: trigger idle/hover/pressed/focused/disabled; panel
  rows idle/hover/pressed/focused, active row checked, disabled
  rows skipped.
- **Input**: pointer/Enter/Space on the trigger toggles the panel
  (app-owned `open`); pointer on a row selects and closes; arrows
  walk rows while the panel is open (runtime roving for MenuItem);
  Escape dismisses the Menu scope and returns focus per the app's
  trigger restore. `combobox_auto` bundles trigger + panel from one
  `ComboboxState`.
- **Focus**: trigger is a Tab stop; panel rows are focusable while
  open. Focus stays usable when the panel closes because the app
  keeps the trigger mounted and restores focus to its key (reference
  Settings journey).
- **A11y**: ComboBox trigger; name = placeholder or selected value;
  `expanded` announces open state (widgets default `expanded(false)`
  since Phase 7a; an app whose panel is open must override with
  `.expanded(true)` — `combobox_auto` does this from its state).
  Panel = Menu, rows = MenuItem with checked=selected. Actions:
  Click, Focus, Expand/Collapse on the trigger.
- **Theme**: trigger `input_bg`/`border`/`focus_ring`; panel
  `surface_elevated` + `shadow_md`; active row `accent_subtle`.
- **Responsive**: trigger width is app-given; panel width follows
  the trigger (clamp ≥120, via `dropdown_panel_width(trigger,
  viewport)`; the combobox trigger and panel share one width).
  Panels are overlays — a 320px viewport keeps the trigger
  full-width and the panel inside it.
- **Errors**: none owned; a required-but-empty select is app
  validation rendered as field error text.
- **Lifecycle**: stateless; open/closed is an app bool (or
  `ComboboxState`), so unmounting the screen unmounts the panel
  with it.
- **Controlled**: `selected` index/option and `open` are app state.

## Dialog

- **States**: modal (`dialog()`) scrim + elevated card; content
  states are the children's own. There is no drawer-specific state
  in the kit fn; `drawer` reuses the Dialog role with modal
  semantics, floats on the strong scrim, and its header carries a
  34px close-icon button labelled "Close drawer" (Phase 5, D1)
  that the app routes like any labelled action (or Escape).
- **Input**: buttons inside (`.action(..)`), Escape →
  `AppEvent::Dismiss` for the topmost Dialog scope (runtime-owned),
  scrim clicks are the app's policy (the kit scrim absorbs presses;
  the app decides whether a scrim press dismisses).
- **Focus**: Tab/Shift+Tab trap inside the first visible Dialog
  (runtime); focus return to the trigger is **app-owned**: record
  `cx.focused_key()` when opening and restore that key on close
  (`OverlayHost::open_dialog_for` + `handle_escape_restoring` for
  `mount_into` overlays; the same key-restore pattern for view-plan
  dialogs — reference confirm dialog journey proves it).
- **A11y**: Dialog role with the title as name; title is a Heading.
  Children keep their own roles/actions. Modal announcement NOT
  VERIFIED.
- **Theme**: `surface_elevated`, `border`, `radius_lg`, `shadow_lg`,
  `scrim_strong` scrim, `space_*` padding scale.
- **Responsive**: card `max_w` + shrink; at 320px the scrim padding
  keeps the card inside the viewport (catalog 320px overlay probes).
- **Errors**: none owned; destructive confirms are app copy +
  button variants.
- **Lifecycle**: view-plan dialogs mount/unmount with the app's
  `open` bool; `OverlayHost` bookkeeping is alternative plumbing for
  out-of-plan overlays (removed by the next rebuild — re-mount or
  close explicitly).
- **Controlled**: `open` (+ trigger key) is app state.

## Menu and context menu

- **States**: rows idle/hover/pressed/focused; disabled rows
  skipped by focus and pointer; destructive label in danger colour;
  dividers are plain separators. An item marked `.selected()`
  paints the leading check column and holds the `accent_subtle`
  fill in every state (Phase 5, D4, mirroring the select dropdown);
  a focused row additionally fills at hover level behind its inset
  focus border.
- **Input**: pointer click selects; arrows/Home/End roving;
  typeahead jumps by first letter (runtime list behaviour); Escape
  dismisses the Menu scope. Shortcut hints are painted text.
- **Focus**: trigger Tab stop; rows focusable while open; Escape
  returns to the trigger via the app's restore pattern (above).
- **A11y**: Menu container, MenuItem rows; name = item label;
  `disabled` where applicable; checked on the active item where the
  app marks one. Actions: Click, Focus on rows.
- **Theme**: `surface_elevated`, `radius_md`, `shadow_md`, hover
  `surface_hover`, pressed `surface_active`, selected
  `accent_subtle` + check, focus fill `surface_hover`, ring
  `focus_ring`.
- **Responsive**: fixed panel width (`MENU_WIDTH`) placed by the
  app (`*_in_viewport` variants clamp inside the window).
- **Errors**: none owned.
- **Lifecycle**: app-owned open bool + placement; rows are rebuilt
  per frame from `&[MenuItem]`.
- **Controlled**: open state and item list are app state; selection
  is an action the app handles.

## Popover

- **States**: open (panel mounted) / closed (zero-size placeholder,
  pointer-transparent). Panel content states are the children's.
- **Input**: trigger click toggles (app), Escape dismisses the
  Popover scope (runtime, Phase 2), inside clicks belong to the
  content. Scrim/outside policy is the app's.
- **Focus**: **not** a trap — Tab leaves the popover (Dialog role
  without modal semantics); focusable children are ordinary stops.
- **A11y**: Dialog role (non-modal), label overridable via
  `popover_with_label*`; trigger carries `expanded`.
- **Theme**: elevated surface/border/shadow tokens like menus.
- **Responsive**: `*_in_viewport` flips above the anchor and clamps
  inside the viewport when space is short; the caller supplies the
  expected panel `Size` (placement only, content still sizes).
  Self-sizing: `El::anchor(key, OverlaySide)` on the panel resolves its
  clamped position after layout from its laid-out size (ADR 0010);
  caller-sized forms keep working unchanged.
- **Errors**: none owned.
- **Lifecycle**: `PopoverState` (app-owned) open bool; unmount =
  close.
- **Controlled**: open bool is app state.

## Table

Two honoured shapes, both controlled:

1. **`table` / `table_auto`** (small, fixed row sets): app passes
   `columns`, `rows: &[Vec<String>]`, `&mut TableState`, body height.
   Root role Table; header row cells are ColumnHeader (non-sortable)
   or Button (sortable, label = clean title, arrow indicator painted
   in the text and announced as a `description` — "Sorted ascending"
   / "Sorted descending", Phase 7a); body rows are TableRow
   (focusable, `checked` = selected, label = first cell or
   "Table row N"); cells are Cell. Rows are **positional**: identity
   follows the slot in `rows`, so reordering the slice moves focus/
   selection by position, not by data. The widget cannot key rows by
   data identity because rows carry no ids.
2. **VirtualList composition** (large/dynamic data — the reference
   app): the app sorts its own keyed records, mounts only
   `VirtualList::visible_range()` rows keyed by **data id**
   (`.key(row_id)`), and keeps selection by id. Identity, focus, and
   scroll survive re-sorts and 320↔1280 resizes; arena size stays
   viewport-bound at any row count.

- **States**: row rest/hover/pressed/focused/selected (selected wins
  the fill); header sortable buttons rest/hover/pressed/focused.
- **Input**: click header = toggle sort (`TableState::toggle_sort`:
  none → ascending → descending → ascending); click row = select;
  arrows walk selection (runtime Step/roving for TableRow in shape
  1; app key handling in shape 2, reference journey); Enter on a
  header button toggles its sort.
- **Focus**: shape 1 rows/headers are Tab stops via roving groups;
  shape 2 rows are focusable stops keyed by id, and keyboard
  selection scrolls via `VirtualList::scroll_into_view` — a focused
  row scrolled out of the mounted range loses its node, so the app
  must keep the selected row mounted (the reference table does).
- **A11y**: Table > Row > Cell/ColumnHeader (shape 1, Phase 7a fix)
  or the app-labelled equivalent (shape 2); selected state rides
  `checked`; sort direction is the header description. Row/cell
  hierarchy announcements NOT VERIFIED.
- **Theme**: `surface`/`input_bg` striping, `accent_subtle`
  selected, `surface_hover/active` interaction fills, `focus_ring`.
- **Responsive**: shape 1 columns are fixed widths (app computes
  them from the viewport, as the catalog does); shape 2 picks its
  visible columns from `cx.viewport` (reference: fewer columns at
  320px, no clipped parent — invariants checked at both widths).
- **Errors**: empty row sets render an empty body (app copy);
  out-of-range selection index is clamped by the app (shape 2
  stores ids, so deletion is naturally safe).
- **Lifecycle**: shape 1 scroll lives in `TableState.scroll`
  (app-owned, survives rebuilds); shape 2 offset in the app's
  `VirtualList`. Neither widget holds state the app cannot reset.
- **Controlled**: sort, selection, and scroll are app state in both
  shapes.

## Tabs

- **States**: active tab elevated/filled; inactive rest/hover/
  pressed/focused; whole strip disabled via `enabled=false`.
- **Input**: click selects; Left/Right arrows move (runtime roving
  dispatches the app a Step/Activate — the app sets the index);
  Enter/Space activates the focused tab.
- **Focus**: roving — one Tab stop for the strip; arrows move the
  stop. Disabled strip = no stops.
- **A11y**: Tab roles, `checked` = selected, name = tab label.
  Actions: Click, Focus.
- **Theme**: strip `input_bg` + border; active `surface_elevated`
  (dark: border_strong edge, light: shadow).
- **Responsive**: tabs are intrinsic-width; at narrow widths the
  app keeps labels short (reference screens: Settings/Table/Tasks
  fit 320px) instead of scrolling the strip.
- **Errors**: none owned; an out-of-range selected index simply
  selects nothing (app must clamp after removing a screen).
- **Lifecycle**: stateless; index is app state.
- **Controlled**: selected index is app state.

## Tooltip

- **States**: mounted/unmounted (app decides, usually from hover
  state); never hovered/focused itself.
- **Input**: none — `pointer_events(false)`, never focusable, never
  steals pointer or focus.
- **Focus**: none by design; the hint describes the focused/hovered
  control it sits on.
- **Placement**: caller-rect forms take an anchor `Rect`; the
  self-sizing form is `El::anchor(key, OverlaySide::Below)` on the hint
  (resolved after layout, flipped/clamped like popovers).
- **A11y**: Label role carrying the hint text itself. (AT exposure
  of hover-only hints is NOT VERIFIED; do not put essential
  information only in a tooltip.)
- **Theme**: dark pill in both themes (Phase 5, D2: `text` surface
  with `surface` text in light mode, `surface_active` with `text`
  in dark), Regular 12px text, 12x6 padding, `shadow_md`.
- **Responsive**: `*_in_viewport` clamps inside the window.
- **Errors**: none owned.
- **Lifecycle**: app mounts/unmounts per frame from interaction
  state (e.g. `cx.state_of_key(..)`); no timers inside the widget.
- **Controlled**: presence is app state.

## Toast and live regions

- **States**: present (polite live region, accent dot, dismiss
  affordance) / absent.
- **Input**: the pill is a focusable Button labelled
  "Dismiss toast"; activation (pointer / Enter / Space / AT Click)
  is routed by the app. The kit pill carries no `.action(..)`/
  `.key(..)` seam (Phase 7a finding): the single-toast pattern
  routes `AppEvent::Activate` with label `"Dismiss toast"` — the
  catalog's by-construction label pattern. Multiple simultaneous
  toasts would collide on that label; the reference app keeps one.
- **Focus**: does not steal focus on appear; dismiss is a Tab stop
  while present.
- **A11y**: Button + `live=polite`; the message is body text; name
  is always "Dismiss toast". Live announcement NOT VERIFIED.
- **Theme**: `surface_elevated`, `radius_full`, `shadow_lg`,
  `accent` dot.
- **Responsive**: bottom-end corner pill at a `space_xl` safe-area
  inset (Phase 5, D3); long messages wrap in the app-provided width.
- **Errors**: a toast *is* the error surface for app failures
  (reference task errors also land in the task panel text).
- **Lifecycle**: app-owned presence + auto-dismiss timer if wanted
  (`Cx::after` tagged with the toast's own slot, `APP_LIFECYCLE.md`).
- **Controlled**: message and presence are app state.

## Command palette (app composition, not a kit widget)

There is deliberately no palette widget in the kit; the catalog and
the reference app compose it from documented pieces. The contract
for the composition:

- **Trigger**: keymap chord (`KeyChord::primary(Key::Character('k'))`
  bound in `init`) and/or a search-trigger button. Stateless widgets
  do the painting.
- **Panel**: Dialog-role overlay panel (focus trap applies), a
  `TextEdit` filter field that keeps focus, and rows
  (Button/MenuItem-shaped) with the active row filled.
- **Input**: typing filters (app computes the ranked/filtered list);
  ArrowUp/Down move the active row (app-owned index, clamped);
  Enter runs the active command and closes; Escape closes
  (Dismiss) and restores focus to the pre-palette trigger key.
- **Focus**: the field holds focus while open; Tab is trapped by
  the Dialog scope; close restores the recorded trigger key.
- **A11y**: Dialog + TextInput (name from the field) + row labels
  ("Palette: …" prefix keeps row labels distinct from the page
  behind them, per the catalog pattern). Active-row announcement
  NOT VERIFIED.
- **Theme**: `surface_elevated`, `shadow_lg`, `accent_subtle` active
  row.
- **Responsive**: panel width clamps to the viewport (reference:
  full-width minus padding at 320px).
- **Errors**: no matches renders an explicit empty row (never a
  blank panel).
- **Lifecycle**: `open`, query `TextEdit`, active index — all app
  state; closing unmounts the panel with the screen. Query reset on
  open is the app's choice (reference resets; catalog keeps).
- **Controlled**: everything is app state.
- **Owning tests**: reference journeys (shortcut open, filter,
  arrows, Enter, Escape restore); catalog palette (`zelo check`
  sweeps the open palette at 320px).

## Split pane

- **States**: handle rest/hover/pressed/focused/dragging.
- **Input**: drag the handle (app tracks pointer movement into
  `SplitState`); keyboard: the handle is a Slider — runtime Step
  events (arrows/Page/Home/End) go to the app, which applies
  `SplitState::step_by`.
- **Focus**: handle is a Tab stop.
- **A11y**: Slider role, name = handle label, numeric 0.0–1.0 =
  ratio. Actions: Click, Focus, Increment, Decrement.
- **Theme**: a 1px hairline centred in a 12px hit strip (Phase 4,
  C4) — `border_strong` rest, `text_secondary` hover, `accent`
  active/dragging, `focus_ring` focused, with an inset `focus_ring`
  border on the strip while focused (see `docs/INTERACTION.md`).
- **Responsive**: orientation is app-chosen per viewport (reference
  uses a horizontal split only at wide widths; at 320px the summary
  pane collapses away entirely rather than stacking past the
  viewport height — stacking both panes overflowed 640px in the
  reference journey and was caught by invariants); panes clamp to a
  minimum ratio so neither collapses at wide widths.
- **Errors**: non-finite/out-of-range ratios are clamped by
  `SplitState` setters.
- **Lifecycle**: `SplitState` is app state; dragging flag clears on
  pointer-up/cancel in the app reducer.
- **Controlled**: ratio is app state.

## Progress

- **States**: determinate value 0.0–1.0 with painted percent caption;
  clamped (non-finite → 0).
- **Input**: none (display only).
- **Focus**: never focusable.
- **A11y**: ProgressBar role via `progress_labeled` (name it);
  numeric value/min/max announced values ride the node. Percent
  text is display text. Announcements NOT VERIFIED.
- **Theme**: track `border`, fill `accent`.
- **Responsive**: takes the app-given width.
- **Errors**: the widget cannot fail; its *value* comes from a task
  whose errors are app state (reference task panel paints both the
  bar and the error line).
- **Lifecycle**: stateless.
- **Controlled**: value is app state — typically fed by tagged task
  messages (`docs/APP_LIFECYCLE.md`).

## App shell

- **States**: the composition of screens, navigation (tabs), theme,
  and overlays — each owned by its row above.
- **Input**: everything routes by key/action to the top-level
  reducer; overlays (dialog, palette, menu, toast) layer in the
  view plan with Dialog/Menu scopes the runtime traps/dismisses.
- **Focus**: one Tab order through the visible tree; modal scopes
  trap; close paths restore recorded trigger keys (each overlay
  row). Focus never lands on invisible/disabled nodes (runtime).
- **A11y**: roles/names composed per child row; page titles are
  Headings. Shell-level landmark roles are not synthesised.
- **Theme**: one `Theme` (light or dark) flows to every widget per
  frame; `App::background()` must match the theme's `bg` or the
  canvas clears to the wrong colour (reference overrides it).
- **Responsive**: breakpoints read from `cx.viewport` in `view()`
  (pure function of state + viewport; resize rebuilds). Reference
  breakpoints: <560px stacked single column, table drops columns;
  ≥560px side-by-side panes allowed.
- **Errors**: `Runtime::last_error()` surfaces pipeline failures;
  field/task errors are app state rendered in place.
- **Lifecycle**: `init` (keymap, first tasks) → running →
  `CloseRequested` (vetoable) → `Shutdown` (final event; cancel
  task slots) → runtime gate closed. See `docs/APP_LIFECYCLE.md`.
- **Controlled**: the whole shell is app state; the framework holds
  only arena/interaction/timer state.

## Gap log (Phase 7a findings)

| # | Gap found (before) | Resolution |
|---|---|---|
| G1 | `table`/`table_auto` emitted no Table root role, no Cell roles, and text-only headers (the a11y doc's Table>Row>Cell shape existed only in hand-built test arenas) | Kit fix: Table root, Cell bodies, ColumnHeader non-sortable headers; sortable headers announce sort via description. Tests: `crates/zelo-kit/tests/contract_gaps.rs`. |
| G2 | Table sort direction was painted (▲/▼) but never announced | Same fix (header `description`). |
| G3 | `select`/`select_auto` triggers announced `expanded=None` standalone | Kit fix: default `expanded(false)`; apps override when open. Test in `contract_gaps.rs`. |
| G4 | Late timer/worker results delivered after `Shutdown`; no runtime shutdown state | Runtime fix: `Runtime::shutdown()`/`is_shutdown()`, closed timer queue, gated delivery, platform Shutdown arm closes the gates. Tests: `crates/zelo/tests/app_lifecycle.rs`. |
| G5 | Stale-result suppression was a hand-rolled per-app recipe (forgetting one check = mutation of a dead owner) | Runtime fix: `TaskSlot`/`TaskToken` + `Cx::after_tagged`/`WakeupSender::send_tagged`, dropped at delivery. Tests: `app_lifecycle.rs` + `app/tasks.rs` unit tests. ADR: `docs/APP_LIFECYCLE.md`. |
| G6 | Toast pill has no key/action seam (label-routed) | Documented as the single-toast contract above; not fixed in kit (a pill-addressing API is a design change for Phase 10's surface freeze). Reference journey proves dismiss works. |
| G7 | View-plan dialog focus return is not automatic (only `OverlayHost` restore existed, for out-of-plan overlays) | Documented pattern (record trigger key, restore on close) in the Dialog row; reference journey proves it. No kit change needed — the pattern uses existing `Cx` seams. |
| G8 | Suspend/resume seam missing on native (no `PlatformEvent` variants / winit forwarding) and web (no `visibilitychange`) | Stop-and-report per brief: exact seam recorded in `APP_LIFECYCLE.md`. Platform crates untouched. |
| G9 | A pointer press never moved keyboard focus, contradicting ARCHITECTURE's interaction model ("A press focuses that control"); the catalog reimplemented click-focus app-side per control | Runtime fix in `app/interaction.rs` dispatch: primary press focuses the hit focusable control (old+new repaint-dirtied); secondary/disabled/empty presses do not. Tests: `crates/zelo/tests/press_focus.rs` (3 failed before, pass after; fault: reverting to secondary-only focus fails `primary_press_focuses_the_pressed_button`). |
| G10 | `toggle_auto` (and `switch_auto` fills) computed hover/active fills from `on` only, ignoring `enabled`: a disabled-on toggle paired muted text with accent fills (contrast ≈1.1, caught by harness invariants in the reference Tasks journey) | Kit fix: disabled controls paint no interaction fills (styles stay on the rest fill). Test: `disabled_toggle_and_switch_paint_no_interaction_fills` in `contract_gaps.rs`; styled forms were already correct. |

Pixel impact of G1–G3: none (roles/descriptions/expanded are not
painted); the golden suite must stay byte-identical — verified in the
Phase 7 gate.

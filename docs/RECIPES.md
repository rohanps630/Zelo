# Production recipes

Copyable, harness-tested building blocks for the features real apps need
(matching tests live in `crates/zelo/tests/recipe_<name>.rs` and each run
`verify_app(..).assert_clean()`). Every recipe is a standalone example
under 150 lines using only the prelude and the current APIs; copy the
file, rename the app type, and adapt. Run any of them with
`cargo run -p zelo --example recipe_<name>`.

## Form validation — `crates/zelo/examples/recipe_form_validation.rs`

When a form needs required/format checks with inline errors and a submit
button that stays disabled until valid. Key APIs: `field_with` (label row
+ helper/error line), `required`/`email_basic` validators, `edit_field`
routing, errors shown once a field has content or the form is attempted
(Enter in a field submits).

## CRUD list — `crates/zelo/examples/recipe_crud_list.rs`

When rows are added, edited, and deleted. Key APIs: keyed rows
(`.key(id)`), per-row typed payloads `on_press(Msg::Edit(id))` /
`Delete(id)` delivered to `on_message`, one bound draft field via
`edit_field` reused for both add and edit, and an explicit empty state.

## Async load — `crates/zelo/examples/recipe_async_load.rs`

When a screen loads data with loading/error/empty/data states and
cancellation. Key APIs: `TaskSlot` (`begin` supersedes, `cancel` or
dropping the slot stales the token), `Cx::after_tagged` for the fake
fetch (workers use `WakeupSender::send_tagged` the same way), and the
runtime dropping late results for stale tokens. See
`docs/APP_LIFECYCLE.md` for the ownership rules.

## Confirm dialog — `crates/zelo/examples/recipe_confirm_dialog.rs`

When a destructive action needs confirmation. Key APIs: `SemanticRole::Dialog`
content in the view plan (Tab trapped by the runtime, Escape delivered as
`AppEvent::Dismiss`), all close paths (Confirm/Cancel/Escape) returning
focus to the opener via `cx.focus_node`.

## Navigation — `crates/zelo/examples/recipe_navigation.rs`

When an app has a handful of screens. Key APIs: a `Screen` enum with
discriminant indices (distilled from the reference app), back/forward
stacks, Alt+Left/Right shortcuts, and the pending-focus pattern —
`on_tick` retries `cx.focus_node` until the arrived screen has mounted,
restoring focus to the control that opened it.

## Reorder list — `crates/zelo/examples/recipe_reorder_list.rs`

When a keyed list is user-orderable. Key APIs: pointer down/move/up hit
against live row bounds (`Rect::contains`, node keys recomputed with
`NodeKey::path`), live move on drag, and Alt+Up/Down on the selected row
as the keyboard equivalent. Smooth/ghost drag previews are not shipped;
the press-and-drop move is the recipe.

## Shortcuts palette — `crates/zelo/examples/recipe_shortcuts_palette.rs`

When an app needs global shortcuts and a command palette. Key APIs:
`cx.keymap.bind(None, chord, action)` once in `init` (Cmd/Ctrl+K opens
via `on_action`), substring filtering over command titles, ArrowUp/Down
+ Enter in `on_event` while the palette (a `Dialog`) is open, Escape via
`AppEvent::Dismiss`, and `edit_field` for the query once focused.

## Settings persist — `crates/zelo/examples/recipe_settings_persist.rs`

When settings must survive restarts without a serialization dependency.
Key APIs: `App::theme` override for light/dark, plain-text `key=value`
save/load with `std::fs` at a caller-given path, `edit_field` for the
text setting, and `App::on_diagnostic` logging runtime diagnostics with
`eprintln!`.

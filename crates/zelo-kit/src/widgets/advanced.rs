//! Advanced stateful widgets: drawers, popovers, context menus, trees,
//! comboboxes, and a colour picker — each a small state struct plus a view
//! function that paints from it, mirroring the rest of the kit.

use zelo_core::{AlignItems, FontWeight, IconKind, Overflow, Point, Rect, SemanticRole, Size};

#[cfg(test)]
use zelo_core::Color;

use super::menus::{MenuItem, menu, menu_auto, menu_size};
use super::select::{select, select_auto, select_menu, select_menu_auto};
use crate::{El, InteractionState, Theme};

/// Gap between a popover and the anchor it floats under.
const POPOVER_GAP: f32 = 4.0;
/// Width of the drawer panel.
const DRAWER_WIDTH: f32 = 280.0;
// ---------------------------------------------------------------------------
// Drawer / sheet

/// Open state of a slide-over drawer panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DrawerState {
    open: bool,
    title: &'static str,
}

impl DrawerState {
    #[must_use]
    pub const fn new(title: &'static str) -> Self {
        Self { open: false, title }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    #[must_use]
    pub const fn title(&self) -> &'static str {
        self.title
    }

    pub fn open(&mut self) -> bool {
        let changed = !self.open;
        self.open = true;
        changed
    }

    pub fn close(&mut self) -> bool {
        let changed = self.open;
        self.open = false;
        changed
    }

    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.open
    }
}

/// Full-height slide-over panel pinned to the left edge (a "sheet" when the
/// app anchors it differently). Closed drawers mount nothing.
///
/// Phase 5 (D1): the sheet floats on the strong scrim (the page behind
/// visibly recedes, as behind a dialog) and its header carries a real
/// close icon button — a 34px (`control_h`) hit target labelled
/// "Close drawer" — beside the title. Apps route that label (or
/// Escape) to `DrawerState::close`.
#[must_use]
#[track_caller]
pub fn drawer(theme: &Theme, state: &DrawerState, body: El) -> El {
    if !state.is_open() {
        return El::new().w(0.0).h(0.0).pointer_events(false);
    }
    let close =
        super::controls::button_auto(theme, "", super::controls::ButtonVariant::Secondary, true)
            .px(0.0, 0.0)
            .w(theme.control_h)
            .h(theme.control_h)
            .label("Close drawer")
            .child(
                El::new()
                    .w(16.0)
                    .h(16.0)
                    .flex_shrink(0.0)
                    .fg(theme.text)
                    .icon(IconKind::Close),
            );
    crate::row().overlay().gap(0.0).children([
        crate::col()
            .role(SemanticRole::Dialog)
            .label(state.title())
            .w(DRAWER_WIDTH)
            .p(theme.space_lg)
            .gap(theme.space_md)
            .bg(theme.surface_elevated)
            .border(theme.border_hairline, theme.border)
            .shadow(theme.shadow_lg)
            .overflow(Overflow::Hidden)
            .children([
                crate::row()
                    .align(AlignItems::Center)
                    .gap(theme.space_sm)
                    .children([
                        crate::text(state.title())
                            .font_size(theme.font_lg)
                            .font_weight(FontWeight::SemiBold)
                            .fg(theme.text)
                            .flex_grow(1.0),
                        close,
                    ]),
                body,
            ])
            .flex_shrink(0.0),
        El::new().flex_grow(1.0).bg(theme.scrim_strong),
    ])
}

// ---------------------------------------------------------------------------
// Popover

/// Open state of an anchored popover panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PopoverState {
    open: bool,
}

impl PopoverState {
    #[must_use]
    pub const fn new() -> Self {
        Self { open: false }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.open
    }

    pub fn close(&mut self) -> bool {
        let changed = self.open;
        self.open = false;
        changed
    }
}

/// Anchored floating panel shown while `state` is open (mounts nothing when
/// closed). The app positions it with the returned out-of-flow layer.
#[must_use]
#[track_caller]
pub fn popover(theme: &Theme, anchor: Rect, state: &PopoverState, content: El) -> El {
    popover_with_label(theme, anchor, state, "Popover", content)
}

/// [`popover_with_label`] placed inside `viewport` (T28g): the panel
/// goes below the anchor when there is room, flips above it when there
/// is not, and clamps inside the window on both axes. `size` is the
/// panel size the caller expects (view code cannot measure arbitrary
/// content, so fixed-size content is the honest use); it steers
/// placement only — the panel still sizes to its content.
#[must_use]
#[track_caller]
pub fn popover_in_viewport(
    theme: &Theme,
    anchor: Rect,
    size: Size,
    viewport: Size,
    state: &PopoverState,
    content: El,
) -> El {
    popover_with_label_in_viewport(theme, anchor, size, viewport, state, "Popover", content)
}

/// [`popover_in_viewport`] with an overridable accessible label.
#[must_use]
#[track_caller]
pub fn popover_with_label_in_viewport(
    theme: &Theme,
    anchor: Rect,
    size: Size,
    viewport: Size,
    state: &PopoverState,
    label: &str,
    content: El,
) -> El {
    if !state.is_open() {
        return El::new().w(0.0).h(0.0).pointer_events(false);
    }
    popover_panel(
        theme,
        label,
        super::placement::place_overlay_with_gap(anchor, size, viewport, POPOVER_GAP),
        content,
    )
}

/// [`popover`] with an overridable accessible label. The panel uses the
/// non-trapping `Popover` role: it never becomes a Tab scope and is
/// never announced modal (T28g).
#[must_use]
#[track_caller]
pub fn popover_with_label(
    theme: &Theme,
    anchor: Rect,
    state: &PopoverState,
    label: &str,
    content: El,
) -> El {
    if !state.is_open() {
        return El::new().w(0.0).h(0.0).pointer_events(false);
    }
    popover_panel(
        theme,
        label,
        Point::new(anchor.x, anchor.bottom() + POPOVER_GAP),
        content,
    )
}

fn popover_panel(theme: &Theme, label: &str, position: Point, content: El) -> El {
    crate::col()
        .role(SemanticRole::Popover)
        .label(label)
        .at(position.y, position.x)
        .p(theme.space_md)
        .gap(theme.space_sm)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .shadow(theme.shadow_lg)
        .overflow(Overflow::Hidden)
        .child(content)
}

// ---------------------------------------------------------------------------
// Context menu

/// Open position of a right-click context menu.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ContextMenuState {
    position: Option<Point>,
}

impl ContextMenuState {
    #[must_use]
    pub const fn new() -> Self {
        Self { position: None }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.position.is_some()
    }

    #[must_use]
    pub const fn position(&self) -> Option<Point> {
        self.position
    }

    pub fn open_at(&mut self, position: Point) -> bool {
        let changed = self.position != Some(position);
        self.position = Some(position);
        changed
    }

    pub fn close(&mut self) -> bool {
        self.position.take().is_some()
    }
}

/// Command menu floating at the position recorded in `state`.
#[must_use]
#[track_caller]
pub fn context_menu(
    theme: &Theme,
    items: &[MenuItem<'_>],
    state: &ContextMenuState,
    interaction: impl Fn(&str) -> InteractionState,
) -> El {
    context_menu_core(theme, items, state, None, ContextPaint::Baked(&interaction))
}

/// Per-menu paint source (ADR 0011).
#[derive(Clone, Copy)]
pub(crate) enum ContextPaint<'a> {
    Baked(&'a dyn Fn(&str) -> InteractionState),
    Auto,
}

/// Shared context-menu body (ADR 0011).
#[track_caller]
pub(crate) fn context_menu_core(
    theme: &Theme,
    items: &[MenuItem<'_>],
    state: &ContextMenuState,
    viewport: Option<Size>,
    mode: ContextPaint<'_>,
) -> El {
    let Some(position) = state.position() else {
        return El::new().w(0.0).h(0.0).pointer_events(false);
    };
    let clamped = match viewport {
        Some(viewport) => {
            super::placement::clamp_overlay_position(position, menu_size(theme, items), viewport)
        }
        None => position,
    };
    let panel = match mode {
        ContextPaint::Baked(resolve) => menu(theme, items, resolve),
        ContextPaint::Auto => menu_auto(theme, items),
    };
    panel.at(clamped.y, clamped.x)
}

/// [`context_menu`] clamped inside `viewport` (T28g): the panel's size
/// is exact ([`super::menus::menu_size`]), so a cursor near the right
/// or bottom edge pulls the whole panel back inside the window instead
/// of spilling off it. The panel clamps — it does not flip above the
/// cursor, so the recorded position stays inside the panel.
#[must_use]
#[track_caller]
pub fn context_menu_in_viewport(
    theme: &Theme,
    items: &[MenuItem<'_>],
    state: &ContextMenuState,
    interaction: impl Fn(&str) -> InteractionState,
    viewport: Size,
) -> El {
    context_menu_core(
        theme,
        items,
        state,
        Some(viewport),
        ContextPaint::Baked(&interaction),
    )
}

// ---------------------------------------------------------------------------
// Tree

// ---------------------------------------------------------------------------
// Combobox

/// Combobox state: open panel plus the chosen option index.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ComboboxState {
    open: bool,
    selected: Option<usize>,
}

impl ComboboxState {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            open: false,
            selected: None,
        }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    #[must_use]
    pub const fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.open
    }

    /// Chooses `index` and closes the panel.
    pub fn choose(&mut self, index: usize) -> bool {
        let changed = self.selected != Some(index) || self.open;
        self.selected = Some(index);
        self.open = false;
        changed
    }
}

/// Select field with an in-flow option panel while open; filtering is the
/// app's `TextEdit` query applied before calling this. The trigger and
/// the panel share the fixed 220px width (Phase 4, C2).
#[must_use]
#[track_caller]
pub fn combobox(
    theme: &Theme,
    options: &[&str],
    state: &ComboboxState,
    interaction: InteractionState,
) -> El {
    combobox_styled(
        theme,
        "Choose an option",
        options,
        220.0,
        state,
        interaction,
        |_| InteractionState::IDLE,
    )
}

/// [`combobox`] with a custom placeholder, trigger/panel width, and
/// per-option interaction states (hover/press/focus paint on the popup
/// rows). `width` is both widths (Phase 4, C2): the trigger takes it
/// and the panel matches it exactly, so build it from the layout the
/// trigger must fill (e.g. `field_column_width`) and clamp it to the
/// window with `dropdown_panel_width` when the trigger can overflow.
#[must_use]
#[track_caller]
pub fn combobox_styled(
    theme: &Theme,
    placeholder: &str,
    options: &[&str],
    width: f32,
    state: &ComboboxState,
    interaction: InteractionState,
    option_interaction: impl Fn(&str) -> InteractionState,
) -> El {
    combobox_core(
        theme,
        placeholder,
        options,
        width,
        state,
        ComboPaint::Baked(interaction, &option_interaction),
    )
}

/// Per-field/menu paint source for comboboxes (ADR 0011).
#[derive(Clone, Copy)]
pub(crate) enum ComboPaint<'a> {
    Baked(InteractionState, &'a dyn Fn(&str) -> InteractionState),
    Auto(bool),
}

/// Shared combobox body (ADR 0011).
#[track_caller]
pub(crate) fn combobox_core(
    theme: &Theme,
    placeholder: &str,
    options: &[&str],
    width: f32,
    state: &ComboboxState,
    mode: ComboPaint<'_>,
) -> El {
    let selected = state
        .selected()
        .and_then(|index| options.get(index).copied());
    let field = match &mode {
        ComboPaint::Baked(interaction, _) => select(theme, placeholder, selected, *interaction),
        ComboPaint::Auto(enabled) => select_auto(theme, placeholder, selected, *enabled),
    }
    .expanded(state.is_open())
    .w(width);
    let mut column = crate::col()
        .role(SemanticRole::Container)
        .gap(theme.space_xs)
        .child(field);
    if state.is_open() {
        let menu = match &mode {
            ComboPaint::Baked(_, resolve) => select_menu(theme, options, selected, width, resolve),
            ComboPaint::Auto(_) => select_menu_auto(theme, options, selected, width),
        };
        column = column.child(menu);
    }
    column
}

// ---------------------------------------------------------------------------
// Colour picker

#[cfg(test)]
mod tests;

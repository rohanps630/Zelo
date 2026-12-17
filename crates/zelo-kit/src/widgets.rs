//! The v0.2 widget suite: theme-aware, composable, and built on the `El` API.
//!
//! The controls are `Button` (primary/secondary/ghost/disabled), `Toggle`,
//! `Checkbox`, `Radio`, `Switch`, `Slider`, `Progress`, `Badge`, `Card`, `Tabs`,
//! `TextInput`, `Textarea`, `Select`, `ScrollView`, `VirtualList`, `Dialog` &
//! `Toast`, plus the primitives every real app needs: `Divider`, `Tooltip`, and
//! `Menu`, each rendering hover, press, focus, and disabled states from an
//! `InteractionState`.

use crate::InteractionState;

/// How a widget core paints interaction (ADR 0011 internal unification):
/// declarative (`Auto`, runtime-resolved hover/press/focus styles) or
/// baked from an exact `InteractionState` snapshot (catalog specimens).
#[derive(Debug, Clone, Copy)]
pub(super) enum PaintMode {
    Auto(bool),
    Baked(InteractionState),
}

impl PaintMode {
    pub(super) fn enabled(self) -> bool {
        match self {
            Self::Auto(enabled) => enabled,
            Self::Baked(state) => state.is_enabled(),
        }
    }
    pub(super) fn baked(self) -> Option<InteractionState> {
        match self {
            Self::Auto(_) => None,
            Self::Baked(state) => Some(state),
        }
    }
}

pub mod advanced;
pub mod chrome;
pub mod color;
pub mod containers;
pub mod controls;
pub mod controls_auto;
pub mod data;
pub mod data_auto;
pub mod field;
pub mod menus;
pub mod meters;
pub mod number_input;
pub mod panes;
pub mod placement;
pub mod select;
pub mod selection;
pub mod stateful;
pub mod stateful_auto;
pub mod toggle;
pub mod tree;

pub use advanced::{
    ComboboxState, ContextMenuState, DrawerState, PopoverState, combobox, combobox_styled,
    context_menu, context_menu_in_viewport, drawer, popover, popover_in_viewport,
    popover_with_label, popover_with_label_in_viewport,
};
pub use chrome::{CalloutTone, callout, empty_state, icon_button, kbd, segmented_control, spinner};
pub use color::{ColorPickerState, color_picker};
pub use containers::{
    card, dialog, divider, divider_vertical, scroll_view, scroll_view_stateful, scrollbar, tabs,
    tabs_auto, toast, toast_auto, toast_styled,
};
pub use controls::{
    ButtonVariant, button_auto, button_sized, button_styled, checkbox, radio, slider, switch,
};
pub use controls_auto::{checkbox_auto, radio_auto, slider_auto, switch_auto, toggle_auto};
pub use data::{
    SortOrder, SplitOrientation, SplitState, TableColumn, TableState, scrollbar_interactive,
    split_pane, table,
};
pub use data_auto::{scrollbar_interactive_auto, split_pane_auto, table_auto, tree_auto};
pub use field::{
    FieldResult, email_basic, field, field_column_width, field_with, field_with_width, first_error,
    max_len, min_len, required,
};
pub use menus::{MenuItem, menu, menu_auto, menu_size, tooltip, tooltip_in_viewport};
pub use meters::{badge, progress, progress_labeled};
pub use placement::{
    DROPDOWN_MIN_WIDTH, DROPDOWN_VIEWPORT_MARGIN, clamp_overlay_position, dropdown_panel_width,
    place_overlay, place_overlay_with_gap,
};
pub use select::{select, select_auto, select_menu, select_menu_auto};
pub use stateful::{
    AccordionState, CollapsibleState, NumberInputState, RangeSliderState, accordion, collapsible,
    number_input, number_input_styled, range_slider,
};
pub use stateful_auto::{
    accordion_auto, collapsible_auto, color_picker_auto, combobox_auto, context_menu_auto,
    context_menu_auto_in_viewport, number_input_auto, range_slider_auto,
};
pub use toggle::toggle;
pub use tree::{TreeNode, TreeState, tree};

use crate::{El, TextEdit, Theme};

/// Text input widget backed by a [`TextEdit`].
///
/// State-free like the other `*_auto` widgets: hover/press/focus paint
/// declaratively from runtime interaction state, so the focus ring and
/// caret show exactly when the field holds focus.
#[must_use]
#[track_caller]
pub fn text_input(edit: &TextEdit, theme: &Theme) -> El {
    edit.view_auto(theme, true)
}

/// Multi-line textarea widget backed by a multi-line [`TextEdit`].
/// See [`text_input`] for the state-free focus contract.
#[must_use]
#[track_caller]
pub fn textarea(edit: &TextEdit, theme: &Theme) -> El {
    edit.view_auto(theme, true)
}

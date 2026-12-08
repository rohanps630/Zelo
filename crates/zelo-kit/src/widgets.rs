//! The v0.2 widget suite: theme-aware, composable, and built on the `El` API.
//!
//! The controls are `Button` (primary/secondary/ghost/disabled), `Toggle`,
//! `Checkbox`, `Radio`, `Switch`, `Slider`, `Progress`, `Badge`, `Card`, `Tabs`,
//! `TextInput`, `Textarea`, `Select`, `ScrollView`, `VirtualList`, `Dialog` &
//! `Toast`, plus the primitives every real app needs: `Divider`, `Tooltip`, and
//! `Menu`, each rendering hover, press, focus, and disabled states from an
//! `InteractionState`.

pub mod containers;
pub mod controls;
pub mod data;
pub mod menus;

pub use containers::{
    card, dialog, divider, divider_vertical, scroll_view, scroll_view_stateful, scrollbar, select,
    select_menu, tabs, toast,
};
pub use controls::{
    ButtonVariant, badge, button_styled, checkbox, progress, radio, slider, switch, toggle,
};
pub use data::{
    SortOrder, SplitOrientation, SplitState, TableColumn, TableState, scrollbar_interactive,
    split_pane, table,
};
pub use menus::{MenuItem, menu, tooltip};

use crate::{El, TextEdit, Theme};

/// Text input widget backed by a [`TextEdit`].
#[must_use]
pub fn text_input(edit: &TextEdit, theme: &Theme) -> El {
    edit.view(theme)
}

/// Multi-line textarea widget backed by a multi-line [`TextEdit`].
#[must_use]
pub fn textarea(edit: &TextEdit, theme: &Theme) -> El {
    edit.view(theme)
}

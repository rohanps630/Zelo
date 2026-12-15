//! Declarative (`*_auto`) variants of the stateful widgets in
//! [`super::stateful`], [`super::color`], and [`super::advanced`]:
//! hover/press/focus paint through interaction styles resolved at
//! emission. Palettes match the styled counterparts exactly (parity
//! tests in `tests/auto_variants.rs`).

use zelo_core::{AlignItems, FontWeight, IconKind, SemanticRole, Size};

use super::advanced::{ComboboxState, ContextMenuState};
use super::color::ColorPickerState;
use super::controls::{ButtonVariant, button_auto, button_styled};
use super::controls_auto::slider_auto;
use super::menus::{MenuItem, menu_auto};
use super::select::{select_auto, select_menu_auto};
use super::stateful::{
    AccordionState, CollapsibleState, DISCLOSURE_SIZE, NumberInputState, RangeSliderState,
    STEPPER_WIDTH, disclosure_container,
};
use crate::{El, InteractionState, TextEdit, Theme};

fn accordion_header_auto(theme: &Theme, title: &str, open: bool, enabled: bool) -> El {
    crate::row()
        .role(SemanticRole::Button)
        .label(format!("Section {title}"))
        .expanded(open)
        .focusable(enabled)
        .disabled(!enabled)
        .align(AlignItems::Center)
        .gap(theme.space_sm)
        .h(theme.control_h)
        .px(theme.space_md, 0.0)
        .bg(theme.surface)
        .hover_bg(theme.surface_hover)
        .active_bg(theme.surface_active)
        // No border of its own (Phase 4, C7): the container owns it.
        .focus_ring_width(theme.border_thick)
        .focus_ring_gap(theme.focus_gap)
        .focus_ring_color(theme.focus_ring)
        .radius(theme.radius_sm)
        .children([
            El::new()
                .w(DISCLOSURE_SIZE)
                .h(DISCLOSURE_SIZE)
                .flex_shrink(0.0)
                .fg(theme.text_secondary)
                .icon(if open {
                    IconKind::ChevronDown
                } else {
                    IconKind::ChevronRight
                }),
            crate::text(title.to_owned())
                .font_size(theme.font_md)
                .font_weight(FontWeight::Medium)
                .fg(theme.text)
                .flex_grow(1.0)
                .text_wrap(false),
        ])
}

/// State-free [`super::stateful::collapsible`]: the header paints
/// hover/press/focus declaratively.
#[must_use]
#[track_caller]
pub fn collapsible_auto(
    theme: &Theme,
    title: &str,
    body: El,
    state: CollapsibleState,
    enabled: bool,
) -> El {
    let header = accordion_header_auto(theme, title, state.is_open(), enabled);
    disclosure_container(theme, header, state.is_open().then_some(body))
}

/// State-free [`super::stateful::accordion`]: section headers paint
/// hover/press/focus declaratively. `enabled` applies to every header.
#[must_use]
#[track_caller]
pub fn accordion_auto(
    theme: &Theme,
    sections: Vec<(String, El)>,
    state: &AccordionState,
    enabled: bool,
) -> El {
    let mut column = crate::col()
        .role(SemanticRole::Container)
        .gap(theme.space_sm);
    for (index, (title, body)) in sections.into_iter().enumerate() {
        let open = state.is_open(index);
        column = column.child(disclosure_container(
            theme,
            accordion_header_auto(theme, &title, open, enabled),
            open.then_some(body),
        ));
    }
    column
}

/// State-free [`super::stateful::number_input`]: steppers are
/// `button_auto`s and the field is `view_auto`. Steppers still
/// auto-disable at the value bounds (a constant disabled styled
/// button, so no view ever reads interaction state for them).
#[must_use]
#[track_caller]
pub fn number_input_auto(
    theme: &Theme,
    label: &str,
    state: &NumberInputState,
    edit: &TextEdit,
    enabled: bool,
) -> El {
    let minus_label = format!("{label} decrease");
    let plus_label = format!("{label} increase");
    let stepper = |kind: IconKind, step_label: String, step_on: bool| {
        let base = if step_on {
            button_auto(theme, "", ButtonVariant::Secondary, true)
        } else {
            button_styled(
                theme,
                "",
                ButtonVariant::Secondary,
                InteractionState::IDLE.disable(),
            )
        };
        let glyph = if step_on {
            theme.text
        } else {
            theme.text_muted
        };
        base.px(0.0, 0.0)
            .child(
                El::new()
                    .w(16.0)
                    .h(16.0)
                    .flex_shrink(0.0)
                    .fg(glyph)
                    .icon(kind),
            )
            .w(STEPPER_WIDTH)
            .label(step_label)
            .numeric(
                f64::from(state.value()),
                f64::from(state.min()),
                f64::from(state.max()),
            )
    };
    crate::row()
        .role(SemanticRole::Container)
        .label(label)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(theme.control_h)
        .children([
            stepper(IconKind::Minus, minus_label, state.value() > state.min()),
            edit.view_auto(theme, enabled).flex_grow(1.0),
            stepper(IconKind::Plus, plus_label, state.value() < state.max()),
        ])
}

/// State-free [`super::stateful::range_slider`]: the slider face is
/// `slider_auto`, announcing the real min/max/value range.
#[must_use]
#[track_caller]
pub fn range_slider_auto(
    theme: &Theme,
    label: &str,
    state: &RangeSliderState,
    width: f32,
    enabled: bool,
) -> El {
    slider_auto(theme, label, state.normalized(), width, enabled).numeric(
        f64::from(state.value()),
        f64::from(state.min()),
        f64::from(state.max()),
    )
}

/// State-free [`super::color::color_picker`]: hue, saturation, and
/// value sliders are `slider_auto` (Phase 5, F3 — the auto form used
/// to ship hue only while the page claimed HSV editing).
#[must_use]
#[track_caller]
pub fn color_picker_auto(
    theme: &Theme,
    label: &str,
    state: &ColorPickerState,
    width: f32,
    enabled: bool,
) -> El {
    let hex = format!(
        "#{:02X}{:02X}{:02X}",
        state.color().r,
        state.color().g,
        state.color().b
    );
    crate::col()
        .role(SemanticRole::Container)
        .label(label)
        .gap(theme.space_sm)
        .w(width)
        .children([
            El::new()
                .w(width)
                .h(56.0)
                .bg(state.color())
                .border(theme.border_hairline, theme.border)
                .radius(theme.radius_md),
            slider_auto(theme, "Hue", state.hue() / 360.0, width, enabled),
            slider_auto(theme, "Saturation", state.saturation(), width, enabled),
            slider_auto(theme, "Value", state.value(), width, enabled),
            crate::text(hex)
                .font_size(theme.font_sm)
                .fg(theme.text_secondary)
                .text_wrap(false),
        ])
}

/// State-free [`super::advanced::combobox`]: `select_auto` trigger and
/// `select_menu_auto` panel, both painting declaratively. `width` is
/// the trigger width and the panel width alike (Phase 4, C2).
#[must_use]
#[track_caller]
pub fn combobox_auto(
    theme: &Theme,
    placeholder: &str,
    options: &[&str],
    width: f32,
    state: &ComboboxState,
    enabled: bool,
) -> El {
    let selected = state
        .selected()
        .and_then(|index| options.get(index).copied());
    let field = select_auto(theme, placeholder, selected, enabled)
        .expanded(state.is_open())
        .w(width);
    let mut column = crate::col()
        .role(SemanticRole::Container)
        .gap(theme.space_xs)
        .child(field);
    if state.is_open() {
        column = column.child(select_menu_auto(theme, options, selected, width));
    }
    column
}

/// State-free [`super::advanced::context_menu`]: `menu_auto` rows at
/// the position recorded in `state`.
#[must_use]
#[track_caller]
pub fn context_menu_auto(theme: &Theme, items: &[MenuItem<'_>], state: &ContextMenuState) -> El {
    let Some(position) = state.position() else {
        return El::new().w(0.0).h(0.0).pointer_events(false);
    };
    menu_auto(theme, items).at(position.y, position.x)
}

/// State-free [`super::advanced::context_menu_in_viewport`]: `menu_auto`
/// rows at the recorded position, clamped inside `viewport` by the
/// panel's exact size (T28g).
#[must_use]
#[track_caller]
pub fn context_menu_auto_in_viewport(
    theme: &Theme,
    items: &[MenuItem<'_>],
    state: &ContextMenuState,
    viewport: Size,
) -> El {
    let Some(position) = state.position() else {
        return El::new().w(0.0).h(0.0).pointer_events(false);
    };
    let clamped = super::placement::clamp_overlay_position(
        position,
        super::menus::menu_size(theme, items),
        viewport,
    );
    menu_auto(theme, items).at(clamped.y, clamped.x)
}

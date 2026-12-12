//! Phase 5 kit-level surface contracts (D1-D4, F1, F3): dark tooltip,
//! elevated corner toast, drawer scrim + close icon, menu selected
//! check/focus fill, Regular badge, honest HSV colour picker.

use zelo_core::{Arena, Color, FontWeight, IconKind, NodeId, PhaseError, Rect, SemanticRole};
use zelo_kit::{
    ColorPickerState, DrawerState, El, InteractionState, MenuItem, Theme, badge, color_picker_auto,
    drawer, menu, menu_auto, toast_auto, tooltip,
};

fn mount(el: El) -> Result<(Arena, NodeId), PhaseError> {
    let mut arena = Arena::new();
    let id = el.mount(&mut arena)?;
    Ok((arena, id))
}

fn node(arena: &Arena, id: NodeId) -> zelo_core::Node {
    arena.get(id).cloned().unwrap_or_default()
}

fn by_label(arena: &Arena, label: &str) -> Option<NodeId> {
    arena
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some(label))
        .map(|(id, _)| id)
}

fn styles(node: &zelo_core::Node) -> zelo_core::InteractionStyles {
    node.interaction_styles
        .as_deref()
        .copied()
        .unwrap_or_default()
}

/// D2: the tooltip is a dark, Regular-weight, elevated pill whose text
/// clears 4.5:1 on its own surface in both themes.
#[test]
fn tooltip_is_dark_readable_and_elevated() -> Result<(), PhaseError> {
    for theme in [Theme::light(), Theme::dark()] {
        let (arena, _root) = mount(tooltip(
            &theme,
            "Save the file",
            Rect::new(10.0, 10.0, 100.0, 24.0),
        ))?;
        let id = arena
            .iter()
            .find(|(_, n)| n.text.as_deref() == Some("Save the file"))
            .map(|(id, _)| id)
            .ok_or(PhaseError::MutationDuringPaint)?;
        let pill = node(&arena, id);
        let expected_bg = if theme.dark {
            theme.surface_active
        } else {
            theme.text
        };
        let expected_fg = if theme.dark {
            theme.text
        } else {
            theme.surface
        };
        assert_eq!(pill.bg_color, Some(expected_bg), "dark tooltip surface");
        assert_eq!(pill.fg_color, Some(expected_fg), "tooltip text colour");
        assert_eq!(pill.font_weight, FontWeight::Regular, "tooltip weight");
        assert_eq!(pill.shadow, Some(theme.shadow_md), "tooltip elevation");
        let ratio = expected_fg.contrast_ratio(expected_bg);
        assert!(ratio >= 4.5, "tooltip text contrast {ratio:.2}:1");
    }
    Ok(())
}

/// D4 (auto): a selected menu row carries the check, the accent-subtle
/// fill, and `checked`; an unselected focused row gains a hover-level
/// focus fill behind its focus border.
#[test]
fn menu_rows_show_selected_check_and_focus_fill() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let items = [
        MenuItem::new("Chosen").selected(),
        MenuItem::new("Plain"),
        MenuItem::new("Gone").disabled(),
    ];
    let (arena, root) = mount(menu_auto(&theme, &items))?;
    let chosen = node(&arena, by_label(&arena, "Chosen").unwrap_or_default());
    assert_eq!(chosen.checked, Some(true), "selected row announces checked");
    assert_eq!(chosen.bg_color, Some(theme.accent_subtle), "selected fill");
    assert_eq!(
        styles(&chosen).focus_bg,
        Some(theme.accent_subtle),
        "selected focus fill"
    );
    let slot = node(&arena, chosen.children.first().copied().unwrap_or_default());
    assert_eq!(slot.icon, Some(IconKind::Check), "selected row check glyph");

    let plain_id = by_label(&arena, "Plain").unwrap_or_default();
    let plain = node(&arena, plain_id);
    assert_ne!(plain.checked, Some(true), "unselected row is not checked");
    assert_eq!(
        styles(&plain).focus_bg,
        Some(theme.surface_hover),
        "focus fill behind the focus border"
    );
    let plain_slot = node(&arena, plain.children.first().copied().unwrap_or_default());
    assert_eq!(
        plain_slot.icon, None,
        "unselected row reserves an empty slot"
    );
    let _ = root;
    Ok(())
}

/// D4 (styled): focused rows fill at hover level (selected rows hold
/// the subtle tint) in addition to the 2px focus border.
#[test]
fn styled_menu_focus_fills_the_row() -> Result<(), PhaseError> {
    let theme = Theme::light();
    let items = [MenuItem::new("Chosen").selected(), MenuItem::new("Plain")];
    let (arena, _root) = mount(menu(&theme, &items, |label| {
        if label == "Plain" {
            InteractionState::IDLE.focus()
        } else {
            InteractionState::IDLE
        }
    }))?;
    let plain = node(&arena, by_label(&arena, "Plain").unwrap_or_default());
    assert_eq!(plain.bg_color, Some(theme.surface_hover), "focused fill");
    assert_eq!(plain.border_color, theme.focus_ring, "focused border kept");
    let chosen = node(&arena, by_label(&arena, "Chosen").unwrap_or_default());
    assert_eq!(chosen.bg_color, Some(theme.accent_subtle), "selected fill");
    let slot = node(&arena, chosen.children.first().copied().unwrap_or_default());
    assert_eq!(slot.icon, Some(IconKind::Check), "selected check (styled)");
    Ok(())
}

/// D1: the drawer floats on the strong scrim and its header close
/// icon is a `control_h` square button labelled "Close drawer".
#[test]
fn drawer_uses_strong_scrim_and_icon_close() -> Result<(), PhaseError> {
    let theme = Theme::light();
    let mut state = DrawerState::new("Settings");
    state.open();
    let (arena, root) = mount(drawer(&theme, &state, El::new().w(10.0).h(10.0)))?;
    let row = node(&arena, root);
    let scrim = node(&arena, row.children.get(1).copied().unwrap_or_default());
    assert_eq!(
        scrim.bg_color,
        Some(theme.scrim_strong),
        "drawer scrim is the strong scrim"
    );
    let close_id = by_label(&arena, "Close drawer").unwrap_or_default();
    let close = node(&arena, close_id);
    assert_eq!(close.role, SemanticRole::Button, "close is a real button");
    assert!(close.focusable, "close icon is a focus stop");
    // Declarative size lives in the layout style: the button_auto
    // face is control_h square by construction (w/h set in drawer()).
    let glyph = node(&arena, close.children.first().copied().unwrap_or_default());
    assert_eq!(
        glyph.icon,
        Some(IconKind::Close),
        "close glyph is the X icon"
    );
    Ok(())
}

/// D3: the toast pill carries the large elevation shadow.
#[test]
fn toast_pill_uses_large_shadow() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let (arena, _root) = mount(toast_auto(&theme, "Saved", true))?;
    let pill = node(
        &arena,
        by_label(&arena, "Dismiss toast").unwrap_or_default(),
    );
    assert_eq!(pill.shadow, Some(theme.shadow_lg), "toast elevation");
    assert_eq!(
        pill.role,
        SemanticRole::Button,
        "dismiss pill stays a button"
    );
    Ok(())
}

/// F1: badges read Regular at every size.
#[test]
fn badge_text_is_regular() -> Result<(), PhaseError> {
    let theme = Theme::light();
    let (arena, root) = mount(badge(&theme, "v1.2.3", true))?;
    assert_eq!(
        node(&arena, root).font_weight,
        FontWeight::Regular,
        "badge weight"
    );
    Ok(())
}

/// F3: the auto colour picker edits hue, saturation, and value —
/// three labelled sliders whose values track the state, and a swatch
/// that follows S/V changes.
#[test]
fn color_picker_auto_edits_hsv() -> Result<(), PhaseError> {
    let theme = Theme::light();
    let mut state = ColorPickerState::new(Color::rgb(40, 120, 240));
    let check = |state: &ColorPickerState| -> Result<(), PhaseError> {
        let (arena, root) = mount(color_picker_auto(&theme, "Hue", state, 220.0, true))?;
        for (label, expected) in [
            ("Hue", f64::from(state.hue() / 360.0)),
            ("Saturation", f64::from(state.saturation())),
            ("Value", f64::from(state.value())),
        ] {
            // The picker container itself carries the "Hue" label, so
            // match the slider by role as well as label.
            let id = arena
                .iter()
                .find(|(_, n)| n.label.as_deref() == Some(label) && n.role == SemanticRole::Slider)
                .map(|(id, _)| id)
                .unwrap_or_default();
            let slider = node(&arena, id);
            assert_eq!(slider.role, SemanticRole::Slider, "{label} is a slider");
            let value = slider.numeric.map(|n| n.value).unwrap_or(-1.0);
            assert!(
                (value - expected).abs() < 1e-6,
                "{label} slider {value} != state {expected}"
            );
        }
        // Swatch is the first child (the current-colour block).
        let root_node = node(&arena, root);
        let swatch = node(
            &arena,
            root_node.children.first().copied().unwrap_or_default(),
        );
        assert_eq!(swatch.bg_color, Some(state.color()), "swatch follows state");
        Ok(())
    };
    check(&state)?;
    assert!(state.set_saturation(0.25), "saturation changes");
    assert!(state.set_value(0.5), "value changes");
    check(&state)?;
    Ok(())
}

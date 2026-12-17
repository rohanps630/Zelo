use super::*;
use crate::{
    ButtonVariant, ControlSize, InteractionState, TextEdit, button_auto, button_sized,
    button_styled, menu_auto, select_auto, select_menu_auto, tabs_auto,
};
use zelo_core::{Arena, Color, NodeId, PhaseError};

fn mount(el: El) -> Result<(Arena, NodeId), PhaseError> {
    let mut arena = Arena::new();
    let id = el.mount(&mut arena)?;
    Ok((arena, id))
}

fn node_at(arena: &Arena, id: NodeId) -> zelo_core::Node {
    let node = arena.get(id).cloned().unwrap_or_default();
    assert!(arena.get(id).is_some(), "mounted node exists");
    node
}

fn child(arena: &Arena, parent: NodeId, index: usize) -> zelo_core::Node {
    let found = arena
        .get(parent)
        .and_then(|parent| parent.children.get(index).copied())
        .and_then(|id| arena.get(id).cloned());
    assert!(found.is_some(), "child {index} exists");
    found.unwrap_or_default()
}

fn styles(node: &zelo_core::Node) -> zelo_core::InteractionStyles {
    assert!(
        node.interaction_styles.is_some(),
        "auto parts carry declarative styles"
    );
    node.interaction_styles
        .as_deref()
        .copied()
        .unwrap_or_default()
}

#[test]
fn toggle_auto_matches_toggle_palette() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let (arena, root) = mount(toggle_auto(&theme, "Wi-Fi", true, true))?;
    let node = node_at(&arena, root);
    assert_eq!(node.bg_color, Some(theme.accent_subtle));
    assert_eq!(
        styles(&node).hover_bg,
        Some(theme.accent_subtle.over(theme.surface_hover)),
        "hover fill"
    );
    assert_eq!(
        styles(&node).active_bg,
        Some(theme.accent_subtle.over(theme.surface_active)),
        "press fill"
    );
    assert_eq!(
        styles(&node).focus_ring_color,
        Some(theme.focus_ring),
        "focus ring"
    );
    assert_eq!(node.checked, Some(true), "on state survives");
    // B6: the knob is the trailing child when on, carrying a check.
    let knob = child(&arena, root, 1);
    assert_eq!(knob.icon, Some(zelo_core::IconKind::Check), "on knob glyph");
    assert_eq!(knob.bg_color, Some(theme.accent), "on knob fill");

    let (arena, root) = mount(toggle_auto(&theme, "Wi-Fi", false, false))?;
    let node = node_at(&arena, root);
    assert!(node.disabled, "disabled toggle is disabled");
    assert_eq!(node.bg_color, Some(theme.surface), "disabled fill");
    // Off: the knob leads as a hollow ring, no minus-circle glyph.
    let knob = child(&arena, root, 0);
    assert_eq!(knob.icon, None, "off knob is a hollow ring");
    assert_eq!(knob.border_width, 1.0, "ring stroke");
    Ok(())
}

#[test]
fn checkbox_and_radio_auto_declare_their_box_styles() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let (arena, root) = mount(checkbox_auto(&theme, "Agree", true, true))?;
    let boxed = child(&arena, root, 0);
    assert_eq!(boxed.bg_color, Some(theme.accent), "checked box fill");
    assert_eq!(styles(&boxed).hover_bg, Some(theme.accent_hover));
    assert_eq!(styles(&boxed).active_bg, Some(theme.accent_active));
    assert_eq!(
        styles(&boxed).focus_ring_color,
        Some(theme.focus_ring),
        "outer focus ring rides on the box"
    );
    assert_eq!(
        styles(&boxed).focus_ring_gap,
        Some(theme.focus_gap),
        "outer ring gap"
    );

    let (arena, root) = mount(radio_auto(&theme, "Radio", false, true))?;
    let ring = child(&arena, root, 0);
    assert_eq!(ring.border_color, theme.border_strong, "rest ring");
    assert_eq!(
        styles(&ring).hover_border_color,
        Some(theme.accent),
        "hover ring"
    );
    assert_eq!(
        styles(&ring).focus_ring_color,
        Some(theme.focus_ring),
        "outer focus ring"
    );
    Ok(())
}

#[test]
fn switch_and_slider_auto_match_styled_parts() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let (arena, root) = mount(switch_auto(&theme, "Switch", true, 1.0, true))?;
    let node = node_at(&arena, root);
    assert_eq!(node.bg_color, Some(theme.accent), "on track");
    assert_eq!(styles(&node).hover_bg, Some(theme.accent_hover));
    assert_eq!(styles(&node).active_bg, Some(theme.accent_active));
    assert_eq!(
        styles(&node).focus_ring_color,
        Some(theme.focus_ring),
        "switch outer focus ring"
    );

    let (arena, root) = mount(switch_auto(&theme, "Switch", false, 0.0, true))?;
    let node = node_at(&arena, root);
    assert_eq!(
        node.bg_color,
        Some(theme.switch_off),
        "off track is mid-grey (B4)"
    );
    assert_eq!(
        styles(&node).hover_bg,
        Some(theme.switch_off_hover),
        "off hover darkens one step"
    );

    let (arena, root) = mount(slider_auto(&theme, "Volume", 0.5, 200.0, true))?;
    let halo = child(&arena, root, 0);
    assert_eq!(
        styles(&halo).active_bg,
        Some(theme.accent_subtle),
        "pressed halo paints declaratively"
    );
    let fill = child(&arena, root, 2);
    assert_eq!(styles(&fill).hover_bg, Some(theme.accent_hover));
    assert_eq!(styles(&fill).active_bg, Some(theme.accent_active));
    let thumb = child(&arena, root, 3);
    assert_eq!(thumb.border_color, theme.accent, "thumb edge is the fill");
    assert_eq!(
        styles(&thumb).focus_ring_color,
        None,
        "the thumb itself carries no ring"
    );
    let lane = node_at(&arena, root);
    assert_eq!(
        styles(&lane).focus_ring_color,
        Some(theme.focus_ring),
        "the lane rings around the whole slider"
    );
    assert_eq!(
        styles(&thumb).hover_border_color,
        Some(theme.accent_hover),
        "hovered thumb follows the fill"
    );
    Ok(())
}

#[test]
fn select_tabs_menu_and_field_auto_variants_declare_styles() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let (arena, root) = mount(select_auto(&theme, "Plan", Some("Team"), true))?;
    let node = node_at(&arena, root);
    assert_eq!(node.bg_color, Some(theme.input_bg));
    assert_eq!(styles(&node).hover_bg, Some(theme.surface_hover));
    assert_eq!(
        styles(&node).focus_ring_color,
        Some(theme.focus_ring),
        "outer focus ring"
    );
    assert_eq!(
        styles(&node).hover_border_color,
        None,
        "hover carries no border colour (B2)"
    );
    let chevron = child(&arena, root, 1);
    assert_eq!(
        styles(&chevron).hover_fg,
        Some(theme.text),
        "chevron brightens on hover (inherited target)"
    );

    let (arena, root) = mount(tabs_auto(&theme, &["One", "Two"], 0, true))?;
    let second = child(&arena, root, 1);
    assert_eq!(
        second.bg_color,
        Some(Color::TRANSPARENT),
        "unselected tab rests transparent"
    );
    assert_eq!(styles(&second).hover_bg, Some(theme.surface_hover));

    let items = [crate::MenuItem::new("Cut")];
    let (arena, root) = mount(menu_auto(&theme, &items))?;
    let row = child(&arena, root, 0);
    assert_eq!(
        row.bg_color,
        Some(Color::TRANSPARENT),
        "menu row rests transparent"
    );
    assert_eq!(styles(&row).hover_bg, Some(theme.surface_hover));
    assert_eq!(styles(&row).active_bg, Some(theme.surface_active));

    let (arena, root) = mount(select_menu_auto(
        &theme,
        &["Alpha", "Beta"],
        Some("Alpha"),
        160.0,
    ))?;
    let beta = child(&arena, root, 1);
    assert_eq!(styles(&beta).hover_bg, Some(theme.surface_hover));

    let edit = TextEdit::single_line().with_text("hello");
    let (arena, root) = mount(edit.view_auto(&theme, true))?;
    let node = node_at(&arena, root);
    assert_eq!(
        styles(&node).focus_ring_color,
        Some(theme.focus_ring),
        "field outer focus ring is declarative"
    );
    assert_eq!(
        styles(&node).hover_border_color,
        None,
        "field hover is fill-only, never the grey border (B3)"
    );
    assert_eq!(
        styles(&node).hover_bg,
        Some(theme.surface_hover),
        "field hover lifts the well fill"
    );
    assert_eq!(
        node.selection,
        Some((5, 5)),
        "caret is set unconditionally; emission gates it on focus"
    );
    Ok(())
}

#[test]
fn button_labels_fit_their_line_box_so_centering_is_not_clamped() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let mut cases: Vec<El> = vec![button_auto(&theme, "Go", ButtonVariant::Primary, true)];
    for size in [
        ControlSize::Xs,
        ControlSize::Sm,
        ControlSize::Md,
        ControlSize::Lg,
    ] {
        cases.push(button_sized(
            &theme,
            "Go",
            ButtonVariant::Primary,
            size,
            true,
        ));
    }
    for (index, el) in cases.into_iter().enumerate() {
        let (arena, root) = mount(el)?;
        let node = node_at(&arena, root);
        let height = node.layout.height.unwrap_or_default();
        let content = height - node.layout.padding.top - node.layout.padding.bottom;
        let line_box = node.font_size * 1.4;
        assert!(
            content >= line_box,
            "case {index}: content {content} must fit line box {line_box}"
        );
        assert!(node.center_vertical, "case {index}: glyphs are centred");
    }
    Ok(())
}

#[test]
fn disabled_ghost_button_keeps_its_borderless_face() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    for (label, el) in [
        (
            "auto",
            button_auto(&theme, "Forward", ButtonVariant::Ghost, false),
        ),
        (
            "baked",
            button_styled(
                &theme,
                "Forward",
                ButtonVariant::Ghost,
                InteractionState::IDLE.disable(),
            ),
        ),
    ] {
        let (arena, root) = mount(el)?;
        let node = node_at(&arena, root);
        assert!(node.disabled, "{label}: disabled state survives");
        assert_eq!(
            node.bg_color,
            Some(theme.surface_hover),
            "{label}: disabled ghost keeps a faint borderless face"
        );
        assert_eq!(node.border_width, 0.0, "{label}: no disabled wireframe");
        assert_eq!(
            node.fg_color,
            Some(theme.text_muted),
            "{label}: only the ink dims"
        );
    }
    Ok(())
}

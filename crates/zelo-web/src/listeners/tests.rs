use super::*;
use zelo_core::PhaseError;

#[test]
fn key_chord_carries_every_modifier_flag() {
    let chord = key_chord(Key::Character('s'), true, false, true, false);
    assert_eq!(chord.key, Key::Character('s'));
    assert_eq!(
        chord.modifiers,
        Modifiers {
            shift: true,
            ctrl: true,
            alt: false,
            meta: false,
        }
    );
    assert_eq!(
        key_chord(Key::Escape, false, false, false, false).modifiers,
        Modifiers::NONE
    );
    assert!(
        key_chord(Key::Character('k'), false, true, false, true)
            .modifiers
            .meta
    );
}

#[test]
fn registry_tracks_and_clears_every_record() {
    let mut registry = ListenerRegistry::default();
    assert!(registry.is_empty());
    registry.register("canvas", "pointerdown");
    registry.register("canvas", "keydown");
    registry.register("window", "resize");
    assert_eq!(registry.len(), 3);
    assert_eq!(registry.records()[1].kind, "keydown");
    assert_eq!(registry.remove_all(), 3);
    assert!(registry.is_empty());
    assert_eq!(registry.remove_all(), 0, "second remove is a no-op");
}

#[test]
fn context_menu_targets_the_keyed_control_under_the_pointer() -> Result<(), PhaseError> {
    use zelo_core::{
        FlexDirection, FramePhase, LayoutStyle, Node, NodeKey, SemanticRole, Size, compute_layout,
    };
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            direction: FlexDirection::Row,
            width: Some(300.0),
            height: Some(40.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let button = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        key: Some(NodeKey::of("target")),
        label: Some("Right-click this target".to_owned()),
        layout: LayoutStyle {
            width: Some(100.0),
            height: Some(40.0),
            flex_shrink: 0.0,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, button)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(300.0, 40.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    let over_button = Point::new(50.0, 20.0);
    assert_eq!(
        context_menu_event(&arena, over_button),
        Some(AppEvent::ContextMenu {
            position: over_button,
            key: NodeKey::of("target"),
            node: button,
        }),
        "a right-click on a keyed control raises its ContextMenu"
    );
    assert_eq!(
        context_menu_event(&arena, Point::new(250.0, 20.0)),
        None,
        "empty space inside the root raises nothing"
    );
    assert_eq!(
        context_menu_event(&arena, Point::new(500.0, 20.0)),
        None,
        "outside the root raises nothing"
    );
    Ok(())
}

#[test]
fn wheel_deltas_match_native_line_and_pixel_semantics() {
    // Pixel mode passes CSS pixels through (already logical px).
    assert_eq!(wheel_delta(120.0, 0, 600.0), 120.0);
    assert_eq!(wheel_delta(-120.0, 0, 600.0), -120.0);
    // Line mode uses the native fixed 24px line (not 16).
    assert_eq!(wheel_delta(3.0, 1, 600.0), 72.0);
    assert_eq!(wheel_delta(-1.0, 1, 600.0), -24.0);
    // Page mode is one viewport extent per page.
    assert_eq!(wheel_delta(1.0, 2, 600.0), 600.0);
    assert_eq!(wheel_delta(-0.5, 2, 600.0), -300.0);
    // Unknown modes fall back to pixels.
    assert_eq!(wheel_delta(10.0, 99, 600.0), 10.0);
}

#[test]
fn cursor_shapes_map_to_css_values() {
    use zelo::prelude::CursorIcon;
    assert_eq!(cursor_css(CursorIcon::Default), "auto");
    assert_eq!(cursor_css(CursorIcon::Pointer), "pointer");
    assert_eq!(cursor_css(CursorIcon::Text), "text");
    assert_eq!(cursor_css(CursorIcon::ResizeHorizontal), "ew-resize");
    assert_eq!(cursor_css(CursorIcon::ResizeVertical), "ns-resize");
}

#[test]
fn event_target_membership_rules() {
    assert!(event_target_belongs(true, false), "the canvas itself");
    assert!(event_target_belongs(false, true), "a descendant");
    assert!(event_target_belongs(true, true));
    assert!(
        !event_target_belongs(false, false),
        "unrelated page elements never receive mount events"
    );
}

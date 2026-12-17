
use super::*;
use zelo_core::{FramePhase, LayoutStyle, Node, Size, compute_layout};

/// Column of controls: an enabled button, a disabled button, and an input.
fn column() -> Result<(Arena, NodeId, Vec<NodeId>), zelo_core::PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            height: Some(200.0),
            width: Some(200.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let mut controls = Vec::new();
    for (index, role, disabled) in [
        (0, SemanticRole::Button, false),
        (1, SemanticRole::Button, true),
        (2, SemanticRole::TextInput, false),
    ] {
        let node = arena.insert(Node {
            role,
            focusable: true,
            disabled,
            label: Some(format!("Control {index}")),
            layout: LayoutStyle {
                height: Some(30.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        arena.append_child(root, node)?;
        controls.push(node);
    }
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(200.0, 200.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    arena.transition_phase(FramePhase::InputMutation)?;
    Ok((arena, root, controls))
}

/// Page controls plus a modal dialog holding its own buttons, laid out.
fn page_with_dialog() -> Result<(Arena, Vec<NodeId>, Vec<NodeId>), zelo_core::PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            height: Some(400.0),
            width: Some(300.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let mut page = Vec::new();
    for label in ["Light", "Containers"] {
        let node = arena.insert(Node {
            role: SemanticRole::Button,
            focusable: true,
            label: Some(label.to_owned()),
            layout: LayoutStyle {
                height: Some(30.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        arena.append_child(root, node)?;
        page.push(node);
    }
    let dialog = arena.insert(Node {
        role: SemanticRole::Dialog,
        label: Some("Delete everything?".to_owned()),
        layout: LayoutStyle {
            height: Some(150.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, dialog)?;
    let mut modal = Vec::new();
    for label in ["Close", "Confirm"] {
        let node = arena.insert(Node {
            role: SemanticRole::Button,
            focusable: true,
            label: Some(label.to_owned()),
            layout: LayoutStyle {
                height: Some(30.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        arena.append_child(dialog, node)?;
        modal.push(node);
    }

    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(300.0, 400.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    arena.transition_phase(FramePhase::InputMutation)?;
    Ok((arena, page, modal))
}

/// Moves focus to the stop the runtime's shared picker chooses.
///
/// Returns `true` when a stop was picked (a single-stop scope stays
/// put, matching `traverse_roving`), so tests exercise the real
/// picker rather than a copy of its logic.
fn move_to_next_stop(arena: &mut Arena, reverse: bool) -> Result<bool, zelo_core::PhaseError> {
    let Some(next) = super::roving::next_tab_stop(arena, reverse) else {
        return Ok(false);
    };
    if Some(next) == arena.focused() {
        return Ok(true);
    }
    zelo_core::set_focus(arena, Some(next))?;
    Ok(true)
}

#[test]
fn tab_traps_focus_inside_an_open_dialog() -> Result<(), zelo_core::PhaseError> {
    let (mut page_only, root, controls) = column()?;
    assert_eq!(focus_scope(&page_only), Some(root));
    assert!(move_to_next_stop(&mut page_only, false)?);
    assert_eq!(page_only.focused(), Some(controls[0]));
    assert!(move_to_next_stop(&mut page_only, true)?);
    assert_eq!(
        page_only.focused(),
        Some(controls[2]),
        "reverse traversal wraps to the last enabled stop"
    );

    // With a modal open, every Tab stop stays inside it.
    let (mut arena, page, modal) = page_with_dialog()?;
    let scope = focus_scope(&arena);
    assert_eq!(
        scope.and_then(|scope| arena.get(scope).map(|node| node.label.clone())),
        Some(Some("Delete everything?".to_owned()))
    );
    for _ in 0..5 {
        assert!(move_to_next_stop(&mut arena, false)?);
        let focused = arena.focused();
        assert!(
            !focused.is_some_and(|focused| page.contains(&focused)),
            "focus never leaves the modal"
        );
    }
    assert_eq!(arena.focused(), Some(modal[0]), "focus wraps inside it");
    Ok(())
}

#[test]
fn enter_and_space_activate_only_an_enabled_control() -> Result<(), zelo_core::PhaseError> {
    let (mut arena, _, controls) = column()?;
    let (button, disabled, input) = (controls[0], controls[1], controls[2]);

    zelo_core::set_focus(&mut arena, Some(button))?;
    assert_eq!(
        activation_target(&arena, KeyChord::new(Key::Enter)),
        Some(button)
    );
    assert_eq!(
        activation_target(&arena, KeyChord::new(Key::Space)),
        Some(button)
    );
    assert_eq!(
        activation_target(&arena, KeyChord::primary(Key::Enter)),
        None,
        "a modified key belongs to the keymap"
    );
    assert_eq!(activation_target(&arena, KeyChord::new(Key::Tab)), None);

    // A text field keeps Enter and Space for typing.
    zelo_core::set_focus(&mut arena, Some(input))?;
    assert_eq!(activation_target(&arena, KeyChord::new(Key::Space)), None);
    assert_eq!(activation_target(&arena, KeyChord::new(Key::Enter)), None);

    // A disabled control can never take focus, let alone activation.
    zelo_core::set_focus(&mut arena, Some(disabled))?;
    assert_eq!(arena.focused(), None);
    assert_eq!(activation_target(&arena, KeyChord::new(Key::Enter)), None);
    Ok(())
}

#[test]
fn arrow_keys_step_only_focused_range_and_selection_controls() -> Result<(), zelo_core::PhaseError>
{
    let mut arena = Arena::new();
    let slider = arena.insert(zelo_core::Node {
        role: SemanticRole::Slider,
        focusable: true,
        ..zelo_core::Node::default()
    })?;
    let button = arena.insert(zelo_core::Node {
        role: SemanticRole::Button,
        focusable: true,
        ..zelo_core::Node::default()
    })?;
    zelo_core::set_focus(&mut arena, Some(slider))?;
    assert_eq!(
        step_target(&arena, KeyChord::new(Key::ArrowRight)),
        Some((slider, 1))
    );
    assert_eq!(
        step_target(&arena, KeyChord::new(Key::ArrowDown)),
        Some((slider, -1))
    );
    assert_eq!(
        step_target(&arena, KeyChord::new(Key::PageDown)),
        Some((slider, 10))
    );
    assert_eq!(
        step_target(&arena, KeyChord::new(Key::End)),
        Some((slider, i32::MAX))
    );
    assert_eq!(
        step_target(&arena, KeyChord::new(Key::Home)),
        Some((slider, i32::MIN))
    );
    assert_eq!(
        step_target(&arena, KeyChord::primary(Key::ArrowRight)),
        None,
        "modified arrows belong to the keymap"
    );

    // A focused plain button keeps its arrows for the app.
    zelo_core::set_focus(&mut arena, Some(button))?;
    assert_eq!(step_target(&arena, KeyChord::new(Key::ArrowRight)), None);
    Ok(())
}

#[test]
fn a_disabled_dialog_neither_traps_tab_nor_swallows_escape() -> Result<(), zelo_core::PhaseError> {
    let (mut arena, page, modal) = page_with_dialog()?;
    let dialog = arena
        .get(modal[0])
        .and_then(|node| node.parent)
        .unwrap_or(NodeId::from_raw(0));
    if let Some(node) = arena.get_mut(dialog)? {
        node.disabled = true;
    }
    assert!(
        arena
            .get(dialog)
            .is_some_and(|node| node.role == SemanticRole::Dialog),
        "dialog node located"
    );

    assert_eq!(
        focus_scope(&arena),
        arena.root(),
        "the inert dialog no longer owns the Tab scope"
    );
    assert!(
        dismiss_scope(&arena).is_none(),
        "the inert dialog cannot swallow Escape"
    );
    assert!(move_to_next_stop(&mut arena, false)?);
    assert!(
        page.contains(&arena.focused().unwrap_or(NodeId::from_raw(0))),
        "Tab reaches the page controls"
    );
    Ok(())
}

#[test]
fn an_ineligible_checked_member_does_not_orphan_a_roving_group() -> Result<(), zelo_core::PhaseError>
{
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            height: Some(200.0),
            width: Some(200.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let row = arena.insert(Node::default())?;
    arena.append_child(root, row)?;
    // Checked, but not itself a Tab stop: `group_members` still sees it,
    // so the old picker chose it and the collector then skipped it.
    let checked = arena.insert(Node {
        role: SemanticRole::Radio,
        checked: Some(true),
        focusable: false,
        label: Some("checked".to_owned()),
        ..Node::default()
    })?;
    let eligible = arena.insert(Node {
        role: SemanticRole::Radio,
        focusable: true,
        label: Some("eligible".to_owned()),
        layout: LayoutStyle {
            height: Some(30.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(row, checked)?;
    arena.append_child(row, eligible)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(200.0, 200.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    arena.transition_phase(FramePhase::InputMutation)?;

    assert_eq!(
        super::roving::collect_tab_stops(&arena, root),
        vec![eligible],
        "the group contributes its eligible sibling"
    );
    assert!(move_to_next_stop(&mut arena, false)?);
    assert_eq!(arena.focused(), Some(eligible), "Tab enters the group");
    Ok(())
}

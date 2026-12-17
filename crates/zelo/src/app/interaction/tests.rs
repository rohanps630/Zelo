//! Interaction unit tests (pure-move extraction for the LOC ratchet).

use super::*;

fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

#[test]
fn repeated_presses_climb_to_a_triple_click_and_then_stop() {
    let origin = at(0);
    let point = Point::new(10.0, 10.0);
    let mut previous = None;
    let mut counts = Vec::new();
    for step in 0..4 {
        let now = origin + std::time::Duration::from_millis(step * 10);
        let count = click_count(previous, point, now);
        previous = Some((point, now, count));
        counts.push(count);
    }
    assert_eq!(counts, vec![1, 2, 3, 3]);
}

#[test]
fn a_press_far_away_or_long_after_starts_a_new_single_click() {
    let origin = at(0);
    let point = Point::new(10.0, 10.0);
    let previous = Some((point, origin, 3));

    let nearby = Point::new(12.0, 12.0);
    let soon = origin + std::time::Duration::from_millis(100);
    assert_eq!(
        click_count(previous, nearby, soon),
        3,
        "still climbs, capped"
    );

    let far = Point::new(40.0, 10.0);
    assert_eq!(click_count(previous, far, soon), 1, "a far press restarts");

    let late = origin + std::time::Duration::from_millis(900);
    assert_eq!(
        click_count(previous, nearby, late),
        1,
        "a late press restarts"
    );
}

#[test]
fn targets_compare_by_key_and_label_not_by_handle() {
    let key = NodeKey::of("plus");
    let first = Target {
        node: NodeId::from_raw(1),
        key,
        label: Some("+".to_owned()),
    };
    let rebuilt = Target {
        node: NodeId::from_raw(2),
        key,
        label: Some("+".to_owned()),
    };
    let other = Target {
        node: NodeId::from_raw(3),
        key: NodeKey::of("minus"),
        label: Some("-".to_owned()),
    };
    assert!(same_control(Some(&first), Some(&rebuilt)));
    assert!(!same_control(Some(&first), Some(&other)));
    assert!(!same_control(Some(&first), None));
    assert!(same_control(None, None));
}

/// Two 20px buttons in a flex row with a 2px gap, laid out at 0..20 and
/// 22..42. Points 4px apart can therefore still land on different targets.
fn two_buttons() -> Result<(Arena, NodeId, NodeId), zelo_core::PhaseError> {
    use zelo_core::{FramePhase, LayoutStyle, Node, SemanticRole, Size, compute_layout};

    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            direction: zelo_core::FlexDirection::Row,
            gap: 2.0,
            width: Some(200.0),
            height: Some(100.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let mut buttons = Vec::new();
    for key in ["a", "b"] {
        let node = arena.insert(Node {
            key: Some(NodeKey::of(key)),
            role: SemanticRole::Button,
            focusable: true,
            label: Some(key.to_owned()),
            layout: LayoutStyle {
                width: Some(20.0),
                height: Some(20.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        arena.append_child(root, node)?;
        buttons.push(node);
    }
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(200.0, 100.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    arena.transition_phase(FramePhase::InputMutation)?;
    Ok((arena, root, buttons[0]))
}

fn down(position: Point, button: PointerButton) -> AppEvent {
    AppEvent::PointerDown { position, button }
}

fn up(position: Point, button: PointerButton) -> AppEvent {
    AppEvent::PointerUp { position, button }
}

#[test]
fn empty_space_and_a_different_control_both_restart_the_click_count()
-> Result<(), zelo_core::PhaseError> {
    let (arena, _, _) = two_buttons()?;
    let mut interaction = Interaction::default();
    let a = Point::new(19.0, 10.0);
    let gap = Point::new(21.0, 10.0);
    let b = Point::new(23.0, 10.0);

    interaction.sync(&arena, &down(a, PointerButton::Primary), at(0));
    interaction.sync(&arena, &up(a, PointerButton::Primary), at(0));
    assert_eq!(interaction.clicks(), 1);

    // Empty space within slop of the first press: must not seed a sequence.
    interaction.sync(&arena, &down(gap, PointerButton::Primary), at(50));
    interaction.sync(&arena, &up(gap, PointerButton::Primary), at(50));
    assert_eq!(interaction.clicks(), 1);
    interaction.sync(&arena, &down(a, PointerButton::Primary), at(100));
    assert_eq!(interaction.clicks(), 1, "empty space did not seed a click");

    // Adjacent control B within slop of A: its first press is a single click.
    interaction.sync(&arena, &up(a, PointerButton::Primary), at(100));
    interaction.sync(&arena, &down(b, PointerButton::Primary), at(150));
    assert_eq!(interaction.clicks(), 1, "a different control restarts");
    Ok(())
}

#[test]
fn repeated_presses_on_the_same_control_climb_to_two() -> Result<(), zelo_core::PhaseError> {
    let (arena, _, _) = two_buttons()?;
    let mut interaction = Interaction::default();
    let first = Point::new(10.0, 10.0);
    let second = Point::new(12.0, 10.0);
    interaction.sync(&arena, &down(first, PointerButton::Primary), at(0));
    interaction.sync(&arena, &up(first, PointerButton::Primary), at(0));
    interaction.sync(&arena, &down(second, PointerButton::Primary), at(100));
    assert_eq!(interaction.clicks(), 2);
    Ok(())
}

#[test]
fn a_secondary_press_does_not_report_a_press_change() -> Result<(), zelo_core::PhaseError> {
    let (arena, _, _) = two_buttons()?;
    let mut interaction = Interaction::default();
    let point = Point::new(10.0, 10.0);
    interaction.sync(&arena, &AppEvent::PointerMoved(point), at(0));
    assert!(
        !interaction.sync(&arena, &down(point, PointerButton::Secondary), at(0)),
        "only hover is already settled; no press changed"
    );
    assert_eq!(interaction.pressed(), None);
    Ok(())
}

#[test]
fn prune_is_ancestor_aware_and_refreshes_surviving_snapshots() -> Result<(), zelo_core::PhaseError>
{
    let (mut arena, root, button) = two_buttons()?;
    let point = Point::new(10.0, 10.0);
    let mut interaction = Interaction::default();
    interaction.sync(&arena, &AppEvent::PointerMoved(point), at(0));
    interaction.sync(&arena, &down(point, PointerButton::Primary), at(0));

    if let Some(node) = arena.get_mut(button)? {
        node.label = Some("renamed".to_owned());
    }
    interaction.prune(&arena);
    assert_eq!(interaction.hovered_label(), Some("renamed"));
    assert_eq!(interaction.hovered().map(|t| t.node), Some(button));

    if let Some(node) = arena.get_mut(root)? {
        node.visible = false;
    }
    interaction.prune(&arena);
    assert!(
        interaction.hovered().is_none(),
        "hidden ancestor clears hover"
    );
    assert!(
        interaction.pressed().is_none(),
        "hidden ancestor clears press"
    );

    if let Some(node) = arena.get_mut(root)? {
        node.visible = true;
        node.disabled = true;
    }
    interaction.sync(&arena, &down(point, PointerButton::Primary), at(200));
    interaction.prune(&arena);
    assert!(
        interaction.pressed().is_none(),
        "disabled ancestor clears press too"
    );
    Ok(())
}

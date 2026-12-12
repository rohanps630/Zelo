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

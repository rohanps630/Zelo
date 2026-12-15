//! Conditional builder tests (D5): `when`/`when_some` apply a closure
//! only on the matching branch and never discard builder calls made
//! before them.

use zelo_core::{Arena, Color, FlexDirection, PhaseError};
use zelo_kit::El;

fn mount_children(el: El) -> Result<usize, PhaseError> {
    let plan = el.into_plan();
    let mut arena = Arena::new();
    let root = plan.mount(&mut arena)?;
    Ok(arena
        .get(root)
        .map(|node| node.children.len())
        .unwrap_or_default())
}

fn gap_of(el: &El) -> f32 {
    el.node().layout.gap
}

#[test]
fn when_true_applies_the_closure() {
    let el = El::col().when(true, |el| el.gap(7.0));
    assert!((gap_of(&el) - 7.0).abs() < f32::EPSILON);
}

#[test]
fn when_false_leaves_the_element_untouched() {
    let el = El::col().when(false, |el| el.gap(7.0));
    assert!((gap_of(&el) - 0.0).abs() < f32::EPSILON);
}

#[test]
fn when_some_applies_and_when_none_does_not() {
    let some = El::col().when_some(Some(3.0_f32), |el, gap| el.gap(gap));
    assert!((gap_of(&some) - 3.0).abs() < f32::EPSILON);

    let none: Option<f32> = None;
    let none = El::col().when_some(none, |el, gap| el.gap(gap));
    assert!((gap_of(&none) - 0.0).abs() < f32::EPSILON);
}

#[test]
fn chaining_keeps_earlier_builder_state() -> Result<(), PhaseError> {
    // Direction, colour and children set before `when` survive it, and the
    // closure adds children on top.
    let el = El::row()
        .bg(Color::rgb(10, 20, 30))
        .child(El::text("kept"))
        .when(true, |el| el.child(El::text("added")))
        .gap(5.0);

    assert_eq!(el.node().layout.direction, FlexDirection::Row);
    assert_eq!(el.node().bg_color, Some(Color::rgb(10, 20, 30)));
    assert_eq!(mount_children(el)?, 2);
    Ok(())
}

#[test]
fn when_some_can_build_children_from_the_value() -> Result<(), PhaseError> {
    let items = vec![1, 2, 3];
    let el = El::col()
        .child(El::text("header"))
        .when_some(Some(items), |el, items| {
            el.children(items.into_iter().map(|n| El::text(format!("{n}"))))
        });

    assert_eq!(mount_children(el)?, 4);
    Ok(())
}

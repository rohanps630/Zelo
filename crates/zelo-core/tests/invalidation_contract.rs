//! P1-01 invalidation contract: every rendering-relevant node property
//! must dirty the flags its consumer reads — `tabular_nums` re-measures
//! and repaints, and the second shadow layer and per-side borders
//! repaint (paint-only, never a layout pass).

use zelo_core::{BoxShadow, Color, DirtyFlags, Edges, Node};

fn reused(node: Node, next: Node) -> DirtyFlags {
    let mut node = node;
    node.reuse(next)
}

#[test]
fn tabular_nums_change_remeasures_and_repaints() {
    let node = Node {
        text: Some("1234".to_owned()),
        ..Node::default()
    };
    let mut next = node.clone();
    next.tabular_nums = true;
    assert_eq!(
        reused(node, next),
        DirtyFlags::LAYOUT.union(DirtyFlags::PAINT),
        "tabular figures change the measured advance of every digit"
    );
}

#[test]
fn secondary_shadow_change_dirties_paint_only() {
    let node = Node {
        bounds: zelo_core::Rect::new(0.0, 0.0, 40.0, 20.0),
        ..Node::default()
    };
    let mut next = node.clone();
    next.shadow_secondary = Some(BoxShadow::new(0.0, 1.0, 4.0, 0.0, Color::BLACK));
    assert_eq!(
        reused(node, next),
        DirtyFlags::PAINT,
        "a second shadow layer must repaint without a layout pass"
    );
}

#[test]
fn border_sides_change_dirties_paint_only() {
    let node = Node::default();
    let mut next = node.clone();
    next.border_sides = Some(Edges::all(1.0));
    assert_eq!(
        reused(node, next),
        DirtyFlags::PAINT,
        "per-side borders must repaint without a layout pass"
    );
}

#[test]
fn unchanged_node_dirties_nothing() {
    let node = Node::default();
    assert_eq!(reused(node.clone(), node), DirtyFlags::NONE);
}

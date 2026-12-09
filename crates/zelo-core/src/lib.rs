//! Core retained UI arena, phase-locked reactivity, incremental layout, springs, and hit-testing.

pub mod action;
pub mod arena;
pub mod dirty;
pub mod geometry;
pub mod hit_test;
pub mod image;
pub mod input;
pub mod key;
pub mod layout;
pub mod motion;
pub mod path;
pub mod reactivity;
pub mod semantic;
pub mod text;

pub use action::{Action, ActionId, Keymap};
pub use arena::{
    Arena, DirtyFlags, EntityId, FramePhase, Live, Node, NodeId, PhaseError, SemanticRole,
    SubscriptionId,
};
pub use geometry::{
    BoxShadow, Color, Edges, GradientStop, IconKind, LinearGradient, Point, PointerButton, Rect,
    Size,
};
pub use hit_test::{
    collect_focusable, effective_bounds, focus_next, focus_prev, hit_interactive,
    hit_interactive_key, hit_interactive_node, hit_label, hit_test, next_focusable, set_focus,
};
pub use image::{ImageData, ImageFit, ImageId, ImageStore};
pub use input::{Key, KeyChord, Modifiers};
pub use key::NodeKey;
pub use layout::{
    AlignItems, AlignSelf, Display, FlexDirection, FlexWrap, GridPlacement, GridTemplate,
    GridTrack, Inset, JustifyContent, LayoutEngine, LayoutStyle, Overflow, Position,
    compute_layout, compute_layout_with_measure,
};
pub use motion::{Easing, MAX_TWEEN_DT, MotionRegistry, SpringConfig, SpringTrack, TweenTrack};
pub use path::{PathData, PathId, PathSegment, PathStore, PathStyle};
pub use reactivity::{Entity, EntityStore};
pub use semantic::NumericValue;
pub use text::{
    ApproxTextMeasure, FontWeight, TextAlign, TextHitRequest, TextHitTest, TextMeasure, TextSpan,
    caret_rect,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_lock_blocks_mutation_during_paint() {
        let mut arena = Arena::new();
        assert_eq!(arena.transition_phase(FramePhase::LayoutFlush), Ok(()));
        assert_eq!(arena.transition_phase(FramePhase::PaintReadOnly), Ok(()));
        assert_eq!(
            arena.insert(Node::default()),
            Err(PhaseError::MutationDuringPaint)
        );
    }

    #[test]
    fn reactive_entity_coalesces_and_prunes_unmounted_nodes() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let mut store = EntityStore::new();
        let counter = store.insert(0u32);

        let n1 = arena.insert(Node::default())?;
        let n2 = arena.insert(Node::default())?;
        arena.clear_all_dirty()?;

        let _ = store.subscribe(&mut arena, n1, counter, DirtyFlags::PAINT)?;
        let _ = store.subscribe(&mut arena, n2, counter, DirtyFlags::PAINT)?;

        // Burst of 100 mutations coalesces into one flush.
        for _ in 0..100 {
            let _ = store.update(counter, |v| *v += 1);
        }
        assert_eq!(store.read(counter), Some(&100));

        // Unmount n2 before flush; flush should prune its dead subscription.
        let _ = arena.remove_subtree(n2)?;
        let dirtied = store.flush(&mut arena)?;
        assert_eq!(dirtied, 1);
        assert_eq!(store.live_subscription_count(), 1);
        Ok(())
    }

    #[test]
    fn incremental_flex_layout_and_hit_test_agree() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            layout: LayoutStyle {
                direction: FlexDirection::Row,
                padding: Edges::all(16.0),
                gap: 8.0,
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let left = arena.insert(Node {
            layout: LayoutStyle {
                width: Some(100.0),
                height: Some(40.0),
                ..LayoutStyle::default()
            },
            focusable: true,
            ..Node::default()
        })?;
        let right = arena.insert(Node {
            layout: LayoutStyle {
                flex_grow: 1.0,
                height: Some(40.0),
                ..LayoutStyle::default()
            },
            focusable: true,
            ..Node::default()
        })?;
        arena.append_child(root, left)?;
        arena.append_child(root, right)?;

        compute_layout(&mut arena, root, Size::new(340.0, 100.0))?;

        let left_bounds = arena.get(left).map(|n| n.bounds);
        let right_bounds = arena.get(right).map(|n| n.bounds);
        assert_eq!(left_bounds, Some(Rect::new(16.0, 16.0, 100.0, 40.0)));
        assert_eq!(right_bounds, Some(Rect::new(124.0, 16.0, 200.0, 40.0)));

        assert_eq!(hit_test(&arena, root, Point::new(50.0, 30.0)), Some(left));
        assert_eq!(hit_test(&arena, root, Point::new(200.0, 30.0)), Some(right));
        assert_eq!(next_focusable(&arena, root, Some(left)), Some(right));
        Ok(())
    }

    #[test]
    fn motion_registry_ticks_transform_only() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let node = arena.insert(Node::default())?;
        arena.clear_all_dirty()?;

        let mut motion = MotionRegistry::new();
        motion.set_target(node, 0, 0.0, 100.0, SpringConfig::SNAPPY);
        let active = motion.tick(&mut arena, 1.0 / 120.0)?;
        assert!(active);

        let flags = arena.get(node).map(|n| n.dirty);
        assert_eq!(flags, Some(DirtyFlags::TRANSFORM));
        Ok(())
    }
}

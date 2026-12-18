//! Core retained UI arena, phase-locked frames, incremental layout, springs, and hit-testing.

pub mod action;
pub mod arena;
pub mod diagnostic;
pub mod dirty;
pub mod field;
pub mod focus_gate;
pub mod geometry;
pub mod hit_test;
pub mod image;
pub mod input;
pub mod key;
pub mod layout;
pub mod message;
pub mod motion;
pub mod path;
pub mod semantic;
pub mod text;

pub use action::{Action, ActionId, Keymap};
pub use arena::{
    Anchored, Arena, DirtyFlags, FramePhase, InteractionStyles, Live, Node, NodeExtras, NodeId,
    PhaseError, SemanticRole,
};
pub use diagnostic::{Diagnostic, Severity};
pub use field::FieldId;
pub use focus_gate::{can_hold_focus, is_effectively_disabled, is_effectively_visible};
pub use geometry::{
    BoxShadow, Color, Edges, GradientStop, IconKind, LinearGradient, Point, PointerButton, Rect,
    Size,
};
pub use hit_test::{
    collect_focusable, effective_bounds, focus_next, focus_prev, hit_interactive,
    hit_interactive_key, hit_interactive_node, hit_label, hit_test, next_focusable, set_focus,
};
pub use image::{ImageData, ImageFit, ImageId, ImageStore, fit_into};
pub use input::{Key, KeyChord, Modifiers};
pub use key::NodeKey;
pub use layout::{
    AlignItems, AlignSelf, Direction, Display, FlexDirection, FlexWrap, GridPlacement,
    GridTemplate, GridTrack, Inset, JustifyContent, LayoutEngine, LayoutStyle, Overflow,
    OverlaySide, Position, compute_layout, compute_layout_with_measure,
};
pub use message::ElMessage;
pub use motion::{Easing, MAX_TWEEN_DT, MotionRegistry, SpringConfig, SpringTrack, TweenTrack};
pub use path::{PathData, PathId, PathSegment, PathStore, PathStyle};
pub use semantic::NumericValue;
pub use text::{
    ApproxTextMeasure, FontFamily, FontStyle, FontWeight, MeasureSpec, TextAlign, TextHitRequest,
    TextHitTest, TextMeasure, TextOverflow, TextSpan, TextStyle, caret_rect,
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

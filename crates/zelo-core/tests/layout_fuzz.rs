//! Deterministic layout fuzz: random Flexbox/Grid trees and degenerate viewports.
//!
//! A seeded xorshift64\* PRNG builds nested rows, columns, and grids with
//! wrapping, absolute positive/negative insets, hidden and visible overflow,
//! unmounts, and restyles. Every combination must produce finite bounds, keep
//! the phase lock intact, and leak no subscription.

use zelo_core::{
    AlignItems, AlignSelf, Arena, Display, Edges, FlexDirection, FlexWrap, FramePhase,
    GridTemplate, GridTrack, Inset, JustifyContent, LayoutStyle, Node, NodeId, Overflow,
    PhaseError, Position, Size, compute_layout,
};

/// Tiny deterministic PRNG so a failure replays exactly from the seed.
struct Rng(u64);

impl Rng {
    const fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn pick(&mut self, values: &[f32]) -> f32 {
        values[self.below(values.len())]
    }
}

fn random_style(rng: &mut Rng) -> LayoutStyle {
    let mut style = LayoutStyle {
        direction: match rng.below(4) {
            0 => FlexDirection::Column,
            1 => FlexDirection::Row,
            2 => FlexDirection::ColumnReverse,
            _ => FlexDirection::RowReverse,
        },
        padding: Edges::all(rng.pick(&[0.0, 4.0, 12.0, 24.0])),
        gap: rng.pick(&[0.0, 8.0, 16.0]),
        justify: match rng.below(3) {
            0 => JustifyContent::Start,
            1 => JustifyContent::Center,
            _ => JustifyContent::SpaceBetween,
        },
        align: match rng.below(3) {
            0 => AlignItems::Start,
            1 => AlignItems::Center,
            _ => AlignItems::Stretch,
        },
        align_self: match rng.below(3) {
            0 => AlignSelf::Auto,
            1 => AlignSelf::Start,
            _ => AlignSelf::End,
        },
        wrap: match rng.below(3) {
            0 => FlexWrap::NoWrap,
            1 => FlexWrap::Wrap,
            _ => FlexWrap::WrapReverse,
        },
        ..LayoutStyle::default()
    };
    if rng.below(3) == 0 {
        style.width = Some(rng.pick(&[0.0, 10.0, 80.0, 320.0]));
    }
    if rng.below(3) == 0 {
        style.height = Some(rng.pick(&[0.0, 10.0, 40.0, 200.0]));
    }
    if rng.below(4) == 0 {
        style.flex_grow = 1.0;
    }
    if rng.below(4) == 0 {
        style.position = Position::Absolute;
        style.inset = match rng.below(3) {
            0 => Inset::at(rng.pick(&[-24.0, 0.0, 12.0]), rng.pick(&[-32.0, 0.0, 8.0])),
            1 => Inset::new(-8.0, 4.0, 16.0, -2.0),
            _ => Inset::top_stretch(rng.pick(&[-40.0, 0.0, 30.0])),
        };
    }
    if rng.below(5) == 0 {
        style.overflow = match rng.below(4) {
            0 => Overflow::Visible,
            1 => Overflow::Hidden,
            2 => Overflow::Clip,
            _ => Overflow::Scroll,
        };
    }
    if rng.below(4) == 0 {
        style.display = Display::Grid;
        let tracks: Vec<GridTrack> = (0..1 + rng.below(3))
            .map(|_| match rng.below(4) {
                0 => GridTrack::Auto,
                1 => GridTrack::Px(rng.pick(&[20.0, 60.0])),
                2 => GridTrack::Percent(50.0),
                _ => GridTrack::Fr(1.0),
            })
            .collect();
        style.grid = Some(GridTemplate::columns(tracks));
    }
    style
}

fn build(
    arena: &mut Arena,
    rng: &mut Rng,
    parent: Option<NodeId>,
    depth: usize,
) -> Result<NodeId, PhaseError> {
    let mut node = Node {
        layout: random_style(rng),
        visible: rng.below(7) != 0,
        ..Node::default()
    };
    if rng.below(6) == 0 {
        node.text = Some("Zelo layout fuzz".to_owned());
    }
    let id = arena.insert(node)?;
    if let Some(parent) = parent {
        arena.append_child(parent, id)?;
    }
    if depth >= 3 {
        return Ok(id);
    }
    for _ in 0..rng.below(4) {
        build(arena, rng, Some(id), depth + 1)?;
    }
    Ok(id)
}

fn assert_sane(arena: &Arena, context: &str) {
    for (id, node) in arena.iter() {
        let bounds = node.bounds;
        assert!(
            bounds.x.is_finite() && bounds.y.is_finite(),
            "{context}: node {id:?} sits at {bounds:?}"
        );
        assert!(
            bounds.width.is_finite() && bounds.width >= 0.0,
            "{context}: node {id:?} has width {bounds:?}"
        );
        assert!(
            bounds.height.is_finite() && bounds.height >= 0.0,
            "{context}: node {id:?} has height {bounds:?}"
        );
        assert!(
            node.text_size.width.is_finite() && node.text_size.height.is_finite(),
            "{context}: node {id:?} measured {node:?}"
        );
    }
    assert_eq!(
        arena.active_subscription_count(),
        0,
        "{context}: layout leaks no subscription"
    );
}

const VIEWPORTS: [Size; 6] = [
    Size::new(0.0, 0.0),
    Size::new(1.0, 1.0),
    Size::new(320.0, 240.0),
    Size::new(3840.0, 2160.0),
    Size::new(f32::NAN, 100.0),
    Size::new(f32::INFINITY, 100.0),
];

const SEEDS: [u64; 4] = [
    0x9E37_79B9_7F4A_7C15,
    0x0DDB_1A5E_D312_9A0B,
    0x1234_5678_9ABC_DEF1,
    0x2545_F491_4F6C_DD1D,
];

#[test]
fn random_trees_lay_out_to_finite_non_negative_bounds() -> Result<(), PhaseError> {
    for seed in SEEDS {
        for viewport in VIEWPORTS {
            let mut rng = Rng::new(seed);
            let mut arena = Arena::new();
            let root = build(&mut arena, &mut rng, None, 0)?;
            assert_eq!(arena.phase(), FramePhase::InputMutation);

            arena.transition_phase(FramePhase::LayoutFlush)?;
            compute_layout(&mut arena, root, viewport)?;
            assert_sane(&arena, "first layout");
            arena.transition_phase(FramePhase::PaintReadOnly)?;
            assert_eq!(arena.phase(), FramePhase::PaintReadOnly);

            // Unmount a random subtree and restyle a random node, then lay out again.
            arena.transition_phase(FramePhase::InputMutation)?;
            let victim = arena
                .iter()
                .map(|(id, _)| id)
                .find(|id| *id != root && rng.below(4) == 0);
            if let Some(victim) = victim {
                let _ = arena.remove_subtree(victim)?;
            }
            let restyled = arena.iter().map(|(id, _)| id).find(|_| rng.below(3) == 0);
            if let Some(restyled) = restyled {
                arena.mark_dirty(restyled, zelo_core::DirtyFlags::LAYOUT)?;
            }
            if arena.get(root).is_none() {
                continue;
            }

            arena.transition_phase(FramePhase::LayoutFlush)?;
            compute_layout(&mut arena, root, viewport)?;
            assert_sane(&arena, "second layout");
            arena.transition_phase(FramePhase::PaintReadOnly)?;
            arena.transition_phase(FramePhase::InputMutation)?;
        }
    }
    Ok(())
}

#[test]
fn a_degenerate_viewport_never_reaches_the_arena_as_nan() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(200.0),
            height: Some(120.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let child = arena.insert(Node {
        layout: LayoutStyle {
            flex_grow: 1.0,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, child)?;

    for viewport in VIEWPORTS {
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, viewport)?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;
        arena.transition_phase(FramePhase::InputMutation)?;
        assert_sane(&arena, "degenerate viewport");
    }
    Ok(())
}

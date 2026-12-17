//! Public CSS Flexbox and Grid layout styles plus the incremental layout entrypoints.

use crate::arena::{Arena, NodeId, PhaseError};
use crate::geometry::{Edges, Size};
use crate::text::TextMeasure;

mod convert;
// Deep layout runs on a large-stack worker thread, which wasm has no
// counterpart for; the shallow path serves wasm (callers are cfg-gated
// the same way, so compiling `deep` there is only dead code).
#[cfg(not(target_arch = "wasm32"))]
mod deep;
mod engine;

pub use engine::LayoutEngine;

/// Layout algorithm used by a node for its children.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Display {
    #[default]
    Flex,
    Grid,
    None,
}

/// Flexbox main axis of a container (`Row`/`Column` plus their reverses).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FlexDirection {
    #[default]
    Column,
    Row,
    ColumnReverse,
    RowReverse,
}

/// Text direction for row/grid flow mirroring (CSS `direction`, ADR 0008).
/// Physical padding/margins are unaffected; only flow order mirrors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Direction {
    /// Left-to-right flow (explicit).
    Ltr,
    /// Right-to-left flow: rows start from the right edge.
    Rtl,
    /// Inherit from the nearest ancestor with an explicit direction.
    #[default]
    Inherit,
}

/// Side of the anchor an overlay is placed on (ADR 0010).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OverlaySide {
    /// Below the anchor (flips above when there is no room).
    #[default]
    Below,
    /// Above the anchor (flips below when there is no room).
    Above,
    /// Right of the anchor (flips left when there is no room).
    Right,
    /// Left of the anchor (flips right when there is no room).
    Left,
}

/// Flexbox/Grid main-axis distribution of free space.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum JustifyContent {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

/// Cross-axis alignment applied by a container to its items.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AlignItems {
    Start,
    Center,
    End,
    #[default]
    Stretch,
}

/// Cross-axis alignment requested by an item, overriding its container.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AlignSelf {
    #[default]
    Auto,
    Start,
    Center,
    End,
    Stretch,
}

/// Whether flex items wrap onto multiple lines.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FlexWrap {
    #[default]
    NoWrap,
    Wrap,
    WrapReverse,
}

/// Absolute insets for out-of-flow nodes; [`None`] on a side means `auto`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Inset {
    pub top: Option<f32>,
    pub right: Option<f32>,
    pub bottom: Option<f32>,
    pub left: Option<f32>,
}

impl Inset {
    pub const NONE: Self = Self {
        top: None,
        right: None,
        bottom: None,
        left: None,
    };
    pub const ZERO: Self = Self {
        top: Some(0.0),
        right: Some(0.0),
        bottom: Some(0.0),
        left: Some(0.0),
    };

    /// Insets for all four sides.
    #[must_use]
    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top: Some(top),
            right: Some(right),
            bottom: Some(bottom),
            left: Some(left),
        }
    }

    /// Insets for the top-left corner only, leaving the other sides `auto`.
    #[must_use]
    pub const fn at(top: f32, left: f32) -> Self {
        Self {
            top: Some(top),
            left: Some(left),
            ..Self::NONE
        }
    }

    /// Pins the top edge to `top` while stretching left and right to `0.0` (scrolled content).
    #[must_use]
    pub const fn top_stretch(top: f32) -> Self {
        Self {
            top: Some(top),
            right: Some(0.0),
            bottom: None,
            left: Some(0.0),
        }
    }
}

/// CSS positioning scheme of a node.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Position {
    /// Participates in its parent's flow.
    #[default]
    Relative,
    /// Removed from flow and positioned by its `inset` against its parent.
    Absolute,
}

/// How children overflowing a container affect its own layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Overflow {
    #[default]
    Visible,
    Hidden,
    Clip,
    Scroll,
}

/// One CSS Grid track sizing option.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GridTrack {
    Auto,
    Px(f32),
    Percent(f32),
    Fr(f32),
}

/// Explicit CSS Grid template (column and row tracks) for a container.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GridTemplate {
    pub columns: Vec<GridTrack>,
    pub rows: Vec<GridTrack>,
}

impl GridTemplate {
    /// Builds a column template from track sizing options.
    #[must_use]
    pub fn columns(tracks: impl Into<Vec<GridTrack>>) -> Self {
        Self {
            columns: tracks.into(),
            rows: Vec::new(),
        }
    }
}

/// Explicit grid line placement for a grid item (`grid-column: 2 / span 2`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GridPlacement {
    /// 1-based line index, or [`None`] for auto-placement.
    pub line: Option<i16>,
    /// Number of tracks to span.
    pub span: Option<u16>,
}

/// CSS layout properties stored directly on each retained [`Node`](crate::arena::Node).
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutStyle {
    pub display: Display,
    pub direction: FlexDirection,
    /// Text direction for flow mirroring (ADR 0008); not the flex axis above.
    pub text_direction: Direction,
    pub justify: JustifyContent,
    pub align: AlignItems,
    pub align_self: AlignSelf,
    pub wrap: FlexWrap,
    /// Gap between siblings on both axes, in logical pixels.
    pub gap: f32,
    pub padding: Edges,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub min_width: Option<f32>,
    pub max_width: Option<f32>,
    pub min_height: Option<f32>,
    pub max_height: Option<f32>,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Option<f32>,
    pub overflow: Overflow,
    /// Flow or out-of-flow positioning; overlays use [`Position::Absolute`].
    /// Cross-axis line distribution for wrapping containers (T32e).
    pub align_content: Option<JustifyContent>,
    /// Space around the box, outside its border (T32a). Negative values
    /// pull siblings closer, as in CSS.
    pub margin: Edges,
    /// Width as a fraction (0.0..=1.0+) of the parent's content width;
    /// when set it wins over `width` (T32b).
    pub width_pct: Option<f32>,
    /// Height as a fraction of the parent's content height; wins over
    /// `height` when set (T32b).
    pub height_pct: Option<f32>,
    /// Preferred aspect ratio (width / height); non-positive/NaN is
    /// ignored at conversion (T32c).
    pub aspect_ratio: Option<f32>,
    /// Per-axis gap overrides; `None` falls back to `gap` (T32d).
    pub gap_x: Option<f32>,
    pub gap_y: Option<f32>,
    pub position: Position,
    /// Offsets used when the node is [`Position::Absolute`].
    pub inset: Inset,
    pub grid: Option<GridTemplate>,
    pub grid_column: GridPlacement,
    pub grid_row: GridPlacement,
}

impl Default for LayoutStyle {
    fn default() -> Self {
        Self {
            display: Display::Flex,
            direction: FlexDirection::Column,
            text_direction: Direction::Inherit,
            justify: JustifyContent::Start,
            align: AlignItems::Stretch,
            align_self: AlignSelf::Auto,
            wrap: FlexWrap::NoWrap,
            gap: 0.0,
            padding: Edges::ZERO,
            width: None,
            height: None,
            min_width: None,
            max_width: None,
            min_height: None,
            max_height: None,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: None,
            overflow: Overflow::Visible,
            align_content: None,
            margin: Edges::ZERO,
            width_pct: None,
            height_pct: None,
            aspect_ratio: None,
            gap_x: None,
            gap_y: None,
            position: Position::Relative,
            inset: Inset::NONE,
            grid: None,
            grid_column: GridPlacement::default(),
            grid_row: GridPlacement::default(),
        }
    }
}

/// One-shot convenience layout used by tests, the CLI, and the headless harness.
pub fn compute_layout(arena: &mut Arena, root: NodeId, viewport: Size) -> Result<(), PhaseError> {
    LayoutEngine::new().compute(arena, root, viewport)
}

/// One-shot convenience layout measuring text through the supplied engine.
pub fn compute_layout_with_measure(
    arena: &mut Arena,
    root: NodeId,
    viewport: Size,
    measure: &mut dyn TextMeasure,
) -> Result<(), PhaseError> {
    LayoutEngine::new().compute_with_measure(arena, root, viewport, measure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::Node;
    use crate::geometry::Rect;

    fn node(style: LayoutStyle) -> Node {
        Node {
            layout: style,
            ..Node::default()
        }
    }

    #[test]
    fn taffy_flexbox_centers_rows() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let root = arena.insert(node(LayoutStyle {
            direction: FlexDirection::Row,
            justify: JustifyContent::Center,
            align: AlignItems::Center,
            gap: 10.0,
            height: Some(100.0),
            ..LayoutStyle::default()
        }))?;
        let mut children = Vec::new();
        for _ in 0..3 {
            let child = arena.insert(node(LayoutStyle {
                width: Some(40.0),
                height: Some(20.0),
                flex_shrink: 0.0,
                ..LayoutStyle::default()
            }))?;
            arena.append_child(root, child)?;
            children.push(child);
        }

        compute_layout(&mut arena, root, Size::new(200.0, 100.0))?;

        // 3 * 40 + 2 * 10 = 140 wide, centered inside 200 -> starts at 30.
        assert_eq!(
            arena.get(children[0]).map(|n| n.bounds),
            Some(Rect::new(30.0, 40.0, 40.0, 20.0))
        );
        assert_eq!(
            arena.get(children[2]).map(|n| n.bounds),
            Some(Rect::new(130.0, 40.0, 40.0, 20.0))
        );
        Ok(())
    }

    #[test]
    fn taffy_grid_template_places_columns() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let root = arena.insert(node(LayoutStyle {
            display: Display::Grid,
            gap: 10.0,
            width: Some(320.0),
            height: Some(50.0),
            grid: Some(GridTemplate::columns(vec![
                GridTrack::Fr(1.0),
                GridTrack::Fr(1.0),
                GridTrack::Px(100.0),
            ])),
            ..LayoutStyle::default()
        }))?;
        let mut children = Vec::new();
        for _ in 0..3 {
            let child = arena.insert(node(LayoutStyle {
                height: Some(50.0),
                ..LayoutStyle::default()
            }))?;
            arena.append_child(root, child)?;
            children.push(child);
        }

        compute_layout(&mut arena, root, Size::new(320.0, 50.0))?;

        let widths: Vec<f32> = children
            .iter()
            .filter_map(|id| arena.get(*id).map(|n| n.bounds.width))
            .collect();
        assert_eq!(widths.len(), 3);
        // 320 total: 10 + 10 gaps -> 300 across 1fr / 1fr / 100px.
        assert!((widths[0] - 100.0).abs() < 0.01, "{widths:?}");
        assert!((widths[2] - 100.0).abs() < 0.01, "{widths:?}");
        assert_eq!(
            children
                .get(2)
                .and_then(|id| arena.get(*id))
                .map(|n| n.bounds.x),
            Some(220.0)
        );
        Ok(())
    }

    #[test]
    fn text_leaves_measure_through_the_injected_engine() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let root = arena.insert(node(LayoutStyle {
            padding: Edges::all(10.0),
            width: Some(120.0),
            ..LayoutStyle::default()
        }))?;
        let label = arena.insert(Node {
            text: Some("wrapping label text that needs two lines".to_owned()),
            font_size: 14.0,
            ..Node::default()
        })?;
        arena.append_child(root, label)?;

        compute_layout(&mut arena, root, Size::new(120.0, 200.0))?;

        let bounds = arena.get(label).map(|n| n.bounds);
        let text_size = arena.get(label).map(|n| n.text_size).unwrap_or(Size::ZERO);
        assert_eq!(bounds.map(|b| b.width), Some(100.0));
        assert!(text_size.height > 14.0);
        assert!(bounds.is_some_and(|b| b.height >= text_size.height));
        Ok(())
    }

    #[test]
    fn engine_skips_frames_without_layout_work() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let root = arena.insert(node(LayoutStyle {
            padding: Edges::all(8.0),
            gap: 4.0,
            ..LayoutStyle::default()
        }))?;
        let child = arena.insert(node(LayoutStyle {
            height: Some(20.0),
            ..LayoutStyle::default()
        }))?;
        arena.append_child(root, child)?;

        let mut engine = LayoutEngine::new();
        engine.compute(&mut arena, root, Size::new(200.0, 200.0))?;
        let backend_nodes = engine.backend_node_count();
        let bounds = arena.get(child).map(|n| n.bounds);
        assert_eq!(backend_nodes, 2);

        // No new layout work and an unchanged viewport: nothing is touched.
        let epoch = arena.layout_epoch();
        engine.compute(&mut arena, root, Size::new(200.0, 200.0))?;
        assert_eq!(arena.layout_epoch(), epoch);
        assert_eq!(arena.get(child).map(|n| n.bounds), bounds);

        // A viewport resize re-lays out the same backend tree.
        engine.compute(&mut arena, root, Size::new(240.0, 200.0))?;
        assert_eq!(engine.backend_node_count(), backend_nodes);
        assert_eq!(arena.get(child).map(|n| n.bounds.width), Some(224.0));
        Ok(())
    }
}

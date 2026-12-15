//! Style translation between Zelo layout styles and `taffy`.

use taffy::geometry::{Point as TaffyPoint, Rect as TaffyRect, Size as TaffySize};
use taffy::style_helpers::minmax;
use taffy::style_helpers::{FromFr, FromLength, FromPercent, TaffyAuto};
use taffy::{
    AlignContent, AlignItems as TaffyAlignItems, AlignSelf as TaffyAlignSelf, Dimension,
    Direction as TaffyDirection, Display as TaffyDisplay, FlexDirection as TaffyFlexDirection,
    FlexWrap as TaffyFlexWrap, GridPlacement as TaffyGridPlacement, GridTemplateComponent,
    LayoutInput, LayoutOutput, LengthPercentage, LengthPercentageAuto, Line,
    MaxTrackSizingFunction, MinTrackSizingFunction, Overflow as TaffyOverflow, Style as TaffyStyle,
    TrackSizingFunction, compute_leaf_layout,
};

use super::{
    AlignItems, AlignSelf, Direction, Display, FlexDirection, FlexWrap, GridPlacement, GridTrack,
    JustifyContent, LayoutStyle, Overflow, Position,
};
use crate::arena::Node;
use crate::geometry::Size;

/// Effective direction for `node_id`: its own explicit value, else the
/// nearest ancestor's, else LTR (taffy has no `Inherit` variant, ADR 0008).
pub(super) fn resolve_direction(
    arena: &crate::arena::Arena,
    node_id: crate::arena::NodeId,
) -> Direction {
    let mut current = Some(node_id);
    let mut steps = 0usize;
    while let Some(id) = current {
        steps += 1;
        if steps > arena.len() + 1 {
            break;
        }
        let Some(node) = arena.get(id) else {
            break;
        };
        if node.layout.text_direction != Direction::Inherit {
            return node.layout.text_direction;
        }
        current = node.parent;
    }
    Direction::Ltr
}

/// Converts a retained [`LayoutStyle`] into a `taffy` style.
pub(super) fn to_taffy_style(
    style: &LayoutStyle,
    visible: bool,
    direction: Direction,
) -> TaffyStyle {
    let px = |value: f32| LengthPercentage::length(value.max(0.0));
    let bounded = |value: Option<f32>| match value {
        Some(value) => LengthPercentageAuto::length(value.max(0.0)),
        None => LengthPercentageAuto::auto(),
    };
    let inset = |value: Option<f32>| match value {
        Some(value) if value.is_finite() => LengthPercentageAuto::length(value),
        _ => LengthPercentageAuto::auto(),
    };
    let dimension = |value: Option<f32>| match value {
        Some(value) => Dimension::length(value.max(0.0)),
        None => Dimension::auto(),
    };

    let display = if !visible {
        TaffyDisplay::None
    } else {
        match style.display {
            Display::Flex => TaffyDisplay::Flex,
            Display::Grid => TaffyDisplay::Grid,
            Display::None => TaffyDisplay::None,
        }
    };
    let overflow = match style.overflow {
        Overflow::Visible => TaffyOverflow::Visible,
        Overflow::Hidden => TaffyOverflow::Hidden,
        Overflow::Clip => TaffyOverflow::Clip,
        Overflow::Scroll => TaffyOverflow::Scroll,
    };
    let columns: Vec<GridTemplateComponent<String>> = style
        .grid
        .as_ref()
        .map(|grid| grid.columns.iter().copied().map(grid_component).collect())
        .unwrap_or_default();
    let rows: Vec<GridTemplateComponent<String>> = style
        .grid
        .as_ref()
        .map(|grid| grid.rows.iter().copied().map(grid_component).collect())
        .unwrap_or_default();

    TaffyStyle {
        display,
        flex_direction: match style.direction {
            FlexDirection::Column => TaffyFlexDirection::Column,
            FlexDirection::Row => TaffyFlexDirection::Row,
            FlexDirection::ColumnReverse => TaffyFlexDirection::ColumnReverse,
            FlexDirection::RowReverse => TaffyFlexDirection::RowReverse,
        },
        direction: match direction {
            Direction::Rtl => TaffyDirection::Rtl,
            _ => TaffyDirection::Ltr,
        },
        flex_wrap: match style.wrap {
            FlexWrap::NoWrap => TaffyFlexWrap::NoWrap,
            FlexWrap::Wrap => TaffyFlexWrap::Wrap,
            FlexWrap::WrapReverse => TaffyFlexWrap::WrapReverse,
        },
        align_items: match style.align {
            AlignItems::Start => TaffyAlignItems::START,
            AlignItems::Center => TaffyAlignItems::CENTER,
            AlignItems::End => TaffyAlignItems::END,
            AlignItems::Stretch => TaffyAlignItems::STRETCH,
        },
        align_self: match style.align_self {
            AlignSelf::Auto => None,
            AlignSelf::Start => Some(TaffyAlignSelf::START),
            AlignSelf::Center => Some(TaffyAlignSelf::CENTER),
            AlignSelf::End => Some(TaffyAlignSelf::END),
            AlignSelf::Stretch => Some(TaffyAlignSelf::STRETCH),
        },
        justify_content: match style.justify {
            JustifyContent::Start => AlignContent::START,
            JustifyContent::Center => AlignContent::CENTER,
            JustifyContent::End => AlignContent::END,
            JustifyContent::SpaceBetween => AlignContent::SPACE_BETWEEN,
            JustifyContent::SpaceAround => AlignContent::SPACE_AROUND,
            JustifyContent::SpaceEvenly => AlignContent::SPACE_EVENLY,
        },
        overflow: TaffyPoint {
            x: overflow,
            y: overflow,
        },
        gap: TaffySize {
            width: px(style.gap_x.unwrap_or(style.gap)),
            height: px(style.gap_y.unwrap_or(style.gap)),
        },
        align_content: style
            .align_content
            .map(|align| match align {
                JustifyContent::Start => AlignContent::START,
                JustifyContent::Center => AlignContent::CENTER,
                JustifyContent::End => AlignContent::END,
                JustifyContent::SpaceBetween => AlignContent::SPACE_BETWEEN,
                JustifyContent::SpaceAround => AlignContent::SPACE_AROUND,
                JustifyContent::SpaceEvenly => AlignContent::SPACE_EVENLY,
            })
            .unwrap_or_default(),
        aspect_ratio: style
            .aspect_ratio
            .filter(|ratio| ratio.is_finite() && *ratio > 0.0),
        margin: TaffyRect {
            left: LengthPercentageAuto::length(finite_or_zero(style.margin.left)),
            right: LengthPercentageAuto::length(finite_or_zero(style.margin.right)),
            top: LengthPercentageAuto::length(finite_or_zero(style.margin.top)),
            bottom: LengthPercentageAuto::length(finite_or_zero(style.margin.bottom)),
        },
        padding: TaffyRect {
            left: px(style.padding.left),
            right: px(style.padding.right),
            top: px(style.padding.top),
            bottom: px(style.padding.bottom),
        },
        size: TaffySize {
            width: match style.width_pct {
                Some(frac) if frac.is_finite() => Dimension::percent(frac.max(0.0)),
                _ => dimension(style.width),
            },
            height: match style.height_pct {
                Some(frac) if frac.is_finite() => Dimension::percent(frac.max(0.0)),
                _ => dimension(style.height),
            },
        },
        min_size: TaffySize {
            width: bounded(style.min_width),
            height: bounded(style.min_height),
        },
        max_size: TaffySize {
            width: bounded(style.max_width),
            height: bounded(style.max_height),
        },
        position: match style.position {
            Position::Relative => taffy::Position::Relative,
            Position::Absolute => taffy::Position::Absolute,
        },
        inset: TaffyRect {
            left: inset(style.inset.left),
            right: inset(style.inset.right),
            top: inset(style.inset.top),
            bottom: inset(style.inset.bottom),
        },
        flex_grow: style.flex_grow.max(0.0),
        flex_shrink: style.flex_shrink.max(0.0),
        flex_basis: dimension(style.flex_basis),
        grid_template_columns: columns,
        grid_template_rows: rows,
        grid_column: grid_line(style.grid_column),
        grid_row: grid_line(style.grid_row),
        ..TaffyStyle::default()
    }
}

/// Maps one [`GridTrack`] to a single-track `taffy` template component.
fn grid_component(track: GridTrack) -> GridTemplateComponent<String> {
    let max: MaxTrackSizingFunction = match track {
        GridTrack::Auto => MaxTrackSizingFunction::AUTO,
        GridTrack::Px(value) => MaxTrackSizingFunction::from_length(value.max(0.0)),
        GridTrack::Percent(value) => MaxTrackSizingFunction::from_percent(value.max(0.0)),
        GridTrack::Fr(value) => MaxTrackSizingFunction::from_fr(value.max(0.0)),
    };
    let sized: TrackSizingFunction = minmax(MinTrackSizingFunction::AUTO, max);
    GridTemplateComponent::Single(sized)
}

/// Maps one [`GridPlacement`] to a `taffy` start line plus span.
fn grid_line(placement: GridPlacement) -> Line<TaffyGridPlacement<String>> {
    let start = match placement.line {
        Some(line) => TaffyGridPlacement::Line(line.into()),
        None => TaffyGridPlacement::Auto,
    };
    let end = match placement.span {
        Some(span) => TaffyGridPlacement::Span(span.max(1)),
        None => TaffyGridPlacement::Auto,
    };
    Line { start, end }
}

/// Resolves a leaf that has no measured text through its own style sizes.
pub(super) fn leaf_output(input: LayoutInput, style: &TaffyStyle) -> LayoutOutput {
    compute_leaf_layout(
        input,
        style,
        |_calc, _basis| 0.0,
        |_known, _available| TaffySize::ZERO,
    )
}

/// Root style: a node without an explicit axis fills the viewport on that axis.
pub(super) fn root_style(node: &Node, viewport: Size) -> TaffyStyle {
    let root_direction = match node.layout.text_direction {
        Direction::Inherit => Direction::Ltr,
        explicit => explicit,
    };
    let mut style = to_taffy_style(&node.layout, node.visible, root_direction);
    if node.layout.width.is_none() {
        style.size.width = Dimension::length(viewport.width.max(0.0));
    }
    if node.layout.height.is_none() {
        style.size.height = Dimension::length(viewport.height.max(0.0));
    }
    style
}

fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

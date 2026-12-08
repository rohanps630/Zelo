//! Incremental flexbox layout engine with a clean trait boundary ready for `taffy` v0.16.

use serde::{Deserialize, Serialize};

use crate::arena::{Arena, DirtyFlags, NodeId, PhaseError};
use crate::geometry::{Edges, Rect, Size};

/// Flex container primary axis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlexDirection {
    #[default]
    Column,
    Row,
}

/// Cross-axis alignment inside a flex container.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlignItems {
    #[default]
    Start,
    Center,
    Stretch,
}

/// Flexbox layout properties stored directly on each retained [`crate::Node`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct LayoutStyle {
    pub direction: FlexDirection,
    pub align: AlignItems,
    pub padding: Edges,
    pub gap: f32,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub flex_grow: f32,
}

/// Computes incremental flexbox layout across `root`, skipping clean subtrees whose
/// available bounds did not change.
pub fn compute_layout(arena: &mut Arena, root: NodeId, viewport: Size) -> Result<(), PhaseError> {
    layout_node(
        arena,
        root,
        Rect::new(0.0, 0.0, viewport.width, viewport.height),
        true,
    )
}

fn layout_node(
    arena: &mut Arena,
    id: NodeId,
    available: Rect,
    force_parent_resized: bool,
) -> Result<(), PhaseError> {
    let Some(node_snapshot) = arena.get(id).cloned() else {
        return Ok(());
    };

    if !node_snapshot.visible {
        if let Some(node) = arena.get_mut(id)? {
            node.prev_bounds = node.bounds;
            node.bounds = Rect::ZERO;
        }
        return Ok(());
    }

    let style = node_snapshot.layout;
    let width = style.width.unwrap_or(available.width).max(0.0);
    let height = style.height.unwrap_or(available.height).max(0.0);
    let new_bounds = Rect::new(available.x, available.y, width, height);

    let bounds_changed = new_bounds != node_snapshot.bounds;
    let needs_layout =
        force_parent_resized || bounds_changed || node_snapshot.dirty.contains(DirtyFlags::LAYOUT);

    if !needs_layout {
        return Ok(());
    }

    if let Some(node) = arena.get_mut(id)? {
        node.prev_bounds = node.bounds;
        node.bounds = new_bounds;
    }

    let children = node_snapshot.children;
    if children.is_empty() {
        return Ok(());
    }

    let inner_x = new_bounds.x + style.padding.left;
    let inner_y = new_bounds.y + style.padding.top;
    let inner_w = (new_bounds.width - style.padding.horizontal()).max(0.0);
    let inner_h = (new_bounds.height - style.padding.vertical()).max(0.0);

    let visible_children: Vec<(NodeId, LayoutStyle)> = children
        .iter()
        .filter_map(|&cid| {
            let child = arena.get(cid)?;
            if child.visible {
                Some((cid, child.layout))
            } else {
                None
            }
        })
        .collect();

    if visible_children.is_empty() {
        return Ok(());
    }

    let total_gap = style.gap * (visible_children.len().saturating_sub(1) as f32);
    let mut fixed_main = 0.0_f32;
    let mut total_grow = 0.0_f32;

    for (_, cstyle) in &visible_children {
        let fixed = match style.direction {
            FlexDirection::Row => cstyle.width,
            FlexDirection::Column => cstyle.height,
        };
        if let Some(v) = fixed {
            fixed_main += v;
        } else if cstyle.flex_grow > 0.0 {
            total_grow += cstyle.flex_grow;
        } else {
            // Default intrinsic fallback for unspecified flexible children.
            total_grow += 1.0;
        }
    }

    let main_avail = match style.direction {
        FlexDirection::Row => inner_w,
        FlexDirection::Column => inner_h,
    };
    let remaining_main = (main_avail - fixed_main - total_gap).max(0.0);

    let mut cursor = match style.direction {
        FlexDirection::Row => inner_x,
        FlexDirection::Column => inner_y,
    };

    for (cid, cstyle) in visible_children {
        let child_main = match style.direction {
            FlexDirection::Row => cstyle.width,
            FlexDirection::Column => cstyle.height,
        }
        .unwrap_or_else(|| {
            let weight = if cstyle.flex_grow > 0.0 {
                cstyle.flex_grow
            } else {
                1.0
            };
            if total_grow > 0.0 {
                remaining_main * (weight / total_grow)
            } else {
                0.0
            }
        });

        let (cx, cy, cw, ch) = match style.direction {
            FlexDirection::Row => {
                let ch = match style.align {
                    AlignItems::Stretch => cstyle.height.unwrap_or(inner_h),
                    AlignItems::Start | AlignItems::Center => cstyle.height.unwrap_or(inner_h),
                };
                let cy = match style.align {
                    AlignItems::Center => inner_y + ((inner_h - ch) * 0.5).max(0.0),
                    AlignItems::Start | AlignItems::Stretch => inner_y,
                };
                (cursor, cy, child_main, ch)
            }
            FlexDirection::Column => {
                let cw = match style.align {
                    AlignItems::Stretch => cstyle.width.unwrap_or(inner_w),
                    AlignItems::Start | AlignItems::Center => cstyle.width.unwrap_or(inner_w),
                };
                let cx = match style.align {
                    AlignItems::Center => inner_x + ((inner_w - cw) * 0.5).max(0.0),
                    AlignItems::Start | AlignItems::Stretch => inner_x,
                };
                (cx, cursor, cw, child_main)
            }
        };

        layout_node(arena, cid, Rect::new(cx, cy, cw, ch), bounds_changed)?;
        cursor += child_main + style.gap;
    }

    Ok(())
}

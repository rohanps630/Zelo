//! Catalog event helpers (pure-move extraction from `events.rs` for
//! the per-file LOC ratchet): overlay targeting, label lookup, and
//! keyboard stepping for splits/scrollbars.

use zelo_core::{NodeId, Point, Rect};
use zelo_kit::{ScrollState, SplitState};

use super::{MENU_ITEMS, labels, rebuild_if};
use crate::app::{Cx, Update};

/// True when `label` belongs to an open overlay panel rather than the page.
pub(super) fn is_overlay_target(label: &str) -> bool {
    labels::SELECT_OPTIONS.contains(&label)
        || label == labels::PALETTE_FIELD
        || label.starts_with(super::palette::ROW_PREFIX)
        || MENU_ITEMS
            .iter()
            .any(|item| !item.is_divider() && item.label == label)
}

/// True when `point` lies inside the visible node carrying `label`.
pub(super) fn over_box(cx: &Cx<'_>, label: &str, point: Point) -> bool {
    cx.bounds_of(label)
        .is_some_and(|bounds| bounds.contains(point))
}

/// Node carrying `label`, if it is mounted.
pub(super) fn node_label(cx: &Cx<'_>, label: &str) -> Option<NodeId> {
    cx.arena
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .map(|(id, _)| id)
}

/// Slider value under `point`, using the same 8px thumb inset as the widget.
pub(super) fn slider_ratio(bounds: Rect, point: Point) -> f32 {
    let inner = (bounds.width - 16.0).max(1.0);
    ((point.x - bounds.x - 8.0) / inner).clamp(0.0, 1.0)
}

/// Nudges a split ratio from the keyboard, or pins it to an edge with Home/End.
pub(super) fn step_split(split: &mut SplitState, direction: i32) -> Update {
    let next = match direction {
        i32::MIN => 0.15,
        i32::MAX => 0.85,
        d if d > 0 => split.ratio() + 0.02,
        _ => split.ratio() - 0.02,
    };
    rebuild_if(split.set_ratio(next))
}

/// Scrolls a scrollable region from the keyboard.
pub(super) fn step_bar(state: &mut ScrollState, direction: i32) -> Update {
    let page = state.viewport_height() * 0.5;
    match direction {
        i32::MIN => rebuild_if(state.scroll_to_start()),
        i32::MAX => rebuild_if(state.scroll_to_end()),
        d if d <= -10 => rebuild_if(state.scroll_by(-page)),
        d if d >= 10 => rebuild_if(state.scroll_by(page)),
        d if d > 0 => rebuild_if(state.scroll_by(40.0)),
        _ => rebuild_if(state.scroll_by(-40.0)),
    }
}

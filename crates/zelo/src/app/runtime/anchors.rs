//! Anchored overlay resolution after layout (ADR 0010): measure each
//! anchored overlay, clamp it beside its anchor, and re-run layout once
//! per changed frame — all inside `LayoutFlush`, before paint.

use zelo_core::{DirtyFlags, NodeKey, OverlaySide, Point, Rect, Size, effective_bounds};
use zelo_cpu::{EngineMeasure, RenderBackend};

use super::Runtime;
use crate::app::App;

use std::collections::HashMap;
use zelo_core::{Arena, NodeId};

/// Retained anchor index (P2-07): the anchored-overlay list and the
/// key → node resolution, rebuilt only when the arena's structure or
/// layout epoch changes — a settled frame walks no arena and allocates
/// nothing once warm.
#[derive(Debug, Default)]
pub(super) struct AnchorIndex {
    /// `(structure_epoch, layout_epoch)` the index was built at.
    built: Option<(u64, u64)>,
    anchors: Vec<(NodeId, NodeKey, OverlaySide)>,
    keys: HashMap<NodeKey, Option<NodeId>>,
}

impl AnchorIndex {
    /// Rebuilds the index from `arena` unless its epochs are unchanged;
    /// the vectors keep their capacity, so a refresh after warm-up
    /// allocates nothing.
    pub(super) fn refresh(&mut self, arena: &Arena) {
        let stamp = (arena.structure_epoch(), arena.layout_epoch());
        if self.built == Some(stamp) {
            return;
        }
        self.anchors.clear();
        self.keys.clear();
        for (id, node) in arena.iter() {
            if let Some(anchor) = node.anchor() {
                self.keys.insert(anchor.key, None);
                self.anchors.push((id, anchor.key, anchor.side));
            }
        }
        // Retain entries only for referenced keys, even on very large
        // trees. The common no-overlay case needs no key map at all.
        let mut unresolved = self.keys.len();
        if unresolved > 0 {
            for (id, node) in arena.iter() {
                if let Some(key) = node.key
                    && let Some(slot) = self.keys.get_mut(&key)
                    && slot.is_none()
                {
                    *slot = Some(id);
                    unresolved -= 1;
                    if unresolved == 0 {
                        break;
                    }
                }
            }
        }
        self.built = Some(stamp);
    }

    /// The live node carrying `key` (resolved without scanning the arena).
    pub(super) fn node(&self, key: NodeKey) -> Option<NodeId> {
        self.keys.get(&key).copied().flatten()
    }
}

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Resolves every anchored overlay's clamped position for this frame.
    ///
    /// No-ops when nothing is anchored. At most two recomputes run, and
    /// only while a clamped position keeps changing (open, resize, or a
    /// moving anchor); a settled overlay costs this scan only.
    /// Resolves every anchored overlay's clamped position for this frame;
    /// returns `true` when a relayout failed (R11: the frame is then a
    /// failed transaction and paints nothing).
    pub(super) fn resolve_anchors(&mut self) -> bool {
        let Some(root) = self.root else {
            return false;
        };
        // P2-07: a settled frame reads the retained index instead of
        // scanning the arena for anchors and for every anchor key.
        self.anchor_index.refresh(&self.arena);
        if self.anchor_index.anchors.is_empty() {
            return false;
        }
        for _ in 0..2 {
            let mut changed = false;
            for index in 0..self.anchor_index.anchors.len() {
                let (id, key, side) = self.anchor_index.anchors[index];
                let Some(anchor_id) = self.anchor_index.node(key) else {
                    continue;
                };
                let Some(anchor_bounds) = effective_bounds(&self.arena, anchor_id) else {
                    continue;
                };
                let Some(node) = self.arena.get(id) else {
                    continue;
                };
                if node.bounds.is_empty() {
                    continue;
                }
                // P2-11: both positions in the same coordinate space —
                // the anchor resolves through `effective_bounds`, so the
                // parent origin carries its own and every ancestor's
                // paint offset too, never bare layout bounds.
                let parent_origin = node
                    .parent
                    .and_then(|parent| effective_bounds(&self.arena, parent))
                    .map(|bounds| (bounds.x, bounds.y))
                    .unwrap_or((0.0, 0.0));
                let size = Size::new(node.bounds.width, node.bounds.height);
                let desired = place_overlay(side, anchor_bounds, size, self.viewport);
                let local = Point::new(desired.x - parent_origin.0, desired.y - parent_origin.1);
                let current = (
                    node.layout.inset.left.unwrap_or(0.0),
                    node.layout.inset.top.unwrap_or(0.0),
                );
                if (current.0 - local.x).abs() > 0.5 || (current.1 - local.y).abs() > 0.5 {
                    if let Ok(Some(node)) = self.arena.get_mut(id) {
                        node.layout.inset.left = Some(local.x);
                        node.layout.inset.top = Some(local.y);
                    }
                    let _ = self.arena.mark_dirty(id, DirtyFlags::LAYOUT);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
            let mut measure = EngineMeasure::new(
                self.renderer.resources().text_engine_mut(),
                self.scale_factor,
            );
            self.layout.set_measure_scale(self.scale_factor);
            let laid_out = self.layout.compute_with_measure(
                &mut self.arena,
                root,
                self.viewport,
                &mut measure,
            );
            let _ = self.note("layout", laid_out);
            if let Some(error) = self.layout.take_layout_error() {
                self.note_diagnostic(format!("layout: {error}"));
                return true;
            }
            self.last_layout = Some((self.viewport, self.scale_factor, self.arena.layout_epoch()));
        }
        false
    }
    /// Turns the debug hover inspector on or off (debug builds only,
    /// Task 10): while on, the hovered node's bounds get a 1px magenta
    /// outline plus a `role · key-hash · w×h` label after the app paint.
    /// Also enabled at startup by `ZELO_DEBUG_HOVER=1`.
    #[cfg(debug_assertions)]
    pub fn set_debug_hover(&mut self, on: bool) {
        self.debug_hover = on;
        self.needs_redraw = true;
        if let Some(root) = self.root {
            let _ = self.arena.mark_dirty(root, zelo_core::DirtyFlags::PAINT);
        }
    }

    /// Whether the debug hover inspector is on (debug builds only).
    #[cfg(debug_assertions)]
    #[must_use]
    pub fn debug_hover(&self) -> bool {
        self.debug_hover
    }

    /// Full layout passes run so far (anchor resolution counts these).
    #[must_use]
    pub fn layout_passes(&self) -> u64 {
        self.layout.pass_count()
    }
}

/// Clamped overlay position for one side, mirroring
/// `zelo_kit::placement` rules: flip to the opposite side when the
/// preferred side has no room, then clamp inside the viewport.
fn place_overlay(side: OverlaySide, anchor: Rect, size: Size, viewport: Size) -> Point {
    const GAP: f32 = 4.0;
    let below = Point::new(anchor.x, anchor.bottom() + GAP);
    let above = Point::new(anchor.x, anchor.y - GAP - size.height);
    let right = Point::new(anchor.right() + GAP, anchor.y);
    let left = Point::new(anchor.x - GAP - size.width, anchor.y);
    let preferred = match side {
        OverlaySide::Below => {
            if below.y + size.height > viewport.height && above.y >= 0.0 {
                above
            } else {
                below
            }
        }
        OverlaySide::Above => {
            if above.y < 0.0 && below.y + size.height <= viewport.height {
                below
            } else {
                above
            }
        }
        OverlaySide::Right => {
            if right.x + size.width > viewport.width && left.x >= 0.0 {
                left
            } else {
                right
            }
        }
        OverlaySide::Left => {
            if left.x < 0.0 && right.x + size.width <= viewport.width {
                right
            } else {
                left
            }
        }
    };
    let max_x = (viewport.width - size.width).max(0.0);
    let max_y = (viewport.height - size.height).max(0.0);
    Point::new(preferred.x.clamp(0.0, max_x), preferred.y.clamp(0.0, max_y))
}

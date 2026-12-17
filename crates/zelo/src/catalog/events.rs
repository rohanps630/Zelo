//! Catalog event handling: presses, drags, wheel scrolling, and keyboard control.
//!
//! Hover and press are owned by the runtime, so this module only resolves what a
//! press *means*: it never keeps a hover snapshot of its own. A press focuses the
//! control it landed on (the runtime then dispatches `Activate` on release), and a
//! press on a `Slider`-role control — the split handles and the scrollbar thumbs —
//! starts a drag, because those controls never take a pointer activation.

use zelo_core::{Arena, Key, KeyChord, Point, Rect, SemanticRole};
use zelo_kit::{OverlayKind, SplitOrientation};

use super::helpers::{is_overlay_target, node_label, over_box, slider_ratio, step_bar, step_split};
use super::page::PageId;
use super::{Catalog, Drag, labels, rebuild_if, util::focus_label};
use crate::app::{AppEvent, Cx, Update};

impl Catalog {
    pub(super) fn handle_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        // Phase 7 system events (theme/a11y/DnD) live in system_events.rs.
        if let Some(update) = self.system_event(&event) {
            return update;
        }
        match event.clone() {
            AppEvent::KeyDown { key } if key.key == Key::Escape => {
                self.escape_overlay(&mut *cx.arena)
            }
            AppEvent::Dismiss { .. } => self.escape_overlay(&mut *cx.arena),
            AppEvent::Activate {
                node,
                label: Some(label),
                ..
            } => {
                self.record_anchor(&label, cx.arena.get(node).map(|target| target.bounds));
                self.activate_label(&label, cx)
            }
            AppEvent::PointerDown { position, .. } => self.press_at(position, cx),
            AppEvent::PointerMoved(position) => self.move_to(position, cx),
            // R05: cancels end app-owned drags too, never committing.
            AppEvent::PointerUp { .. }
            | AppEvent::PointerCancel { .. }
            | AppEvent::FocusChanged(false) => self.end_drag(),
            AppEvent::Resized { .. } => self.resized(&mut *cx.arena),
            AppEvent::Scroll { delta_y, .. } => self.wheel(delta_y, cx),
            AppEvent::KeyDown { key } => self.key_down(key, cx),
            AppEvent::KeyRepeat { key } => {
                if self.focused_field(cx).is_some() {
                    self.type_into_focus(&AppEvent::KeyRepeat { key }, cx)
                } else {
                    Update::None
                }
            }
            AppEvent::Step {
                label, direction, ..
            } => self.step_by(label.as_deref().unwrap_or_default(), direction),
            AppEvent::Text(_) | AppEvent::ImePreedit { .. } => self.type_into_focus(&event, cx),
            AppEvent::ContextMenu { position, .. } => {
                rebuild_if(self.context_menu.open_at(position))
            }
            _ => Update::None,
        }
    }

    /// Resolves a press: dismisses a transient layer, focuses a control, or starts a drag.
    fn press_at(&mut self, position: Point, cx: &mut Cx<'_>) -> Update {
        self.last_pointer = position;
        if self.dialog_open {
            return self.press_inside_modal(position, cx);
        }
        let Some((_, node)) = cx.hit_key(position) else {
            let closed = self.select_open || self.menu_open;
            self.close_transient(&mut *cx.arena);
            let had_focus = cx.focused_label().is_some();
            cx.focus_node(None);
            return rebuild_if(closed || had_focus);
        };
        let Some(target) = cx.arena.get(node) else {
            return Update::None;
        };
        let role = target.role;
        let label = target.label.clone().unwrap_or_default();
        let bounds = target.bounds;
        let focusable = target.focusable && !target.disabled;
        let parent_bounds = target
            .parent
            .and_then(|parent| cx.arena.get(parent))
            .map(|parent| parent.bounds);
        if !is_overlay_target(&label) {
            self.close_transient(&mut *cx.arena);
        }
        self.record_anchor(&label, Some(bounds));
        match role {
            SemanticRole::TextInput => {
                let index = cx.hit_test_text(node, position);
                let clicks = cx.clicks();
                if let Some(index) = index {
                    match label.as_str() {
                        labels::FILTER => self.filter.pointer_down(index, clicks),
                        labels::INPUT => self.input.pointer_down(index, clicks),
                        labels::BUTTON_TEXT_FIELD => self.btn_text.pointer_down(index, clicks),
                        labels::PALETTE_FIELD => self.palette_query.pointer_down(index, clicks),
                        labels::SAMPLE_TEXT => self.pg_sample.pointer_down(index, clicks),
                        labels::BADGE_TEXT => self.pg_badge.pointer_down(index, clicks),
                        labels::TOAST_MSG => self.pg_toast.pointer_down(index, clicks),
                        labels::OV_NAME | "Full name" => self.ov_name.pointer_down(index, clicks),
                        labels::OV_EMAIL | "Email" => self.ov_email.pointer_down(index, clicks),
                        _ => self.area.pointer_down(index, clicks),
                    }
                }
                cx.focus_node(Some(node));
            }
            SemanticRole::Slider => {
                self.start_drag(&label, bounds, parent_bounds, position);
                if focusable {
                    cx.focus_node(Some(node));
                }
            }
            _ => {
                if focusable {
                    cx.focus_node(Some(node));
                }
            }
        }
        Update::Rebuild
    }

    /// A press while a modal is open stays inside it; a press on the scrim dismisses it.
    fn press_inside_modal(&mut self, position: Point, cx: &mut Cx<'_>) -> Update {
        let hit = cx.hit_key(position).map(|(_, node)| node);
        let on_scrim = hit.is_none_or(|node| {
            cx.arena
                .get(node)
                .is_some_and(|target| target.role == SemanticRole::Dialog)
        });
        if on_scrim {
            self.dialog_open = false;
            if self.overlays.top_kind() == Some(OverlayKind::Dialog) {
                let _ = self.overlays.close_top_restoring(&mut *cx.arena);
            }
            return Update::Rebuild;
        }
        let focusable = hit.is_some_and(|node| {
            cx.arena
                .get(node)
                .is_some_and(|target| target.focusable && !target.disabled)
        });
        if focusable {
            cx.focus_node(hit);
        }
        Update::Rebuild
    }

    /// Continues an active drag, a text selection, or the tooltip's hover test.
    fn move_to(&mut self, position: Point, cx: &mut Cx<'_>) -> Update {
        self.last_pointer = position;
        match self.drag {
            Drag::CodeResize => {
                let (start_h, start_y) = self.code_drag_start;
                let next = (start_h + (position.y - start_y)).clamp(48.0, 360.0);
                if (next - self.code_panel.height).abs() > 0.5 {
                    self.code_panel.height = next;
                    return Update::Rebuild;
                }
                return Update::None;
            }
            Drag::Slider => {
                let ratio = slider_ratio(self.drag_rect, position);
                if (ratio - self.slider).abs() > 0.002 {
                    self.slider = ratio;
                    return Update::Rebuild;
                }
                return Update::None;
            }
            Drag::SplitOuter => {
                let moved = self.split_outer.pointer_move(
                    SplitOrientation::Horizontal,
                    self.drag_rect,
                    position,
                );
                return rebuild_if(moved);
            }
            Drag::SplitInner => {
                let moved = self.split_inner.pointer_move(
                    SplitOrientation::Vertical,
                    self.drag_rect,
                    position,
                );
                return rebuild_if(moved);
            }
            Drag::SplitSidebar => {
                let moved =
                    self.split
                        .pointer_move(SplitOrientation::Horizontal, self.drag_rect, position);
                return rebuild_if(moved);
            }
            Drag::PageScrollbar => {
                let moved = self.stage_scroll.pointer_move(self.drag_rect, position);
                return rebuild_if(moved);
            }
            Drag::SidebarScrollbar => {
                let moved = self.sidebar_scroll.pointer_move(self.drag_rect, position);
                return rebuild_if(moved);
            }
            Drag::ScrollViewBar => {
                let moved = self.scroll_view.pointer_move(self.drag_rect, position);
                return rebuild_if(moved);
            }
            Drag::ListScrollbar => {
                let moved = self.list_scroll.pointer_move(self.drag_rect, position);
                if moved {
                    self.list.scroll_to_offset(self.list_scroll.offset());
                }
                return rebuild_if(moved);
            }
            Drag::None => {}
        }

        // Only shape and hit-test text while a press is really extending a selection.
        let dragging = if self.input.is_dragging() {
            Some(labels::INPUT)
        } else if self.area.is_dragging() {
            Some(labels::AREA)
        } else {
            None
        };
        if let Some(label) = dragging
            && let Some(node) = node_label(cx, label)
            && let Some(index) = cx.hit_test_text(node, position)
        {
            let moved = match label {
                labels::INPUT => self.input.pointer_drag(index),
                _ => self.area.pointer_drag(index),
            };
            if moved {
                return Update::Rebuild;
            }
        }

        let over_target = cx
            .hit_label(position)
            .is_some_and(|(label, _)| label == labels::TOOLTIP_TARGET);
        if over_target && let Some(anchor) = cx.bounds_of(labels::TOOLTIP_TARGET) {
            self.tooltip_anchor = anchor;
        }
        if over_target != self.tooltip {
            self.tooltip = over_target;
            return Update::Rebuild;
        }
        Update::None
    }

    /// Starts dragging the `Slider`-role control under the pointer.
    fn start_drag(&mut self, label: &str, bounds: Rect, parent: Option<Rect>, position: Point) {
        let container = parent.unwrap_or(bounds);
        match label {
            labels::SLIDER => {
                self.drag = Drag::Slider;
                self.drag_rect = bounds;
                self.slider = slider_ratio(bounds, position);
            }
            labels::SPLIT_OUTER => {
                self.drag = Drag::SplitOuter;
                self.drag_rect = container;
                self.split_outer.pointer_down();
            }
            labels::SPLIT_INNER => {
                self.drag = Drag::SplitInner;
                self.drag_rect = container;
                self.split_inner.pointer_down();
            }
            labels::SIDEBAR_DIVIDER => {
                self.drag = Drag::SplitSidebar;
                self.drag_rect = container;
                self.split.pointer_down();
            }
            labels::PAGE_SCROLLBAR => {
                self.drag = Drag::PageScrollbar;
                self.drag_rect = bounds;
                self.stage_scroll.pointer_down(bounds, position);
            }
            labels::SIDEBAR_SCROLLBAR => {
                self.drag = Drag::SidebarScrollbar;
                self.drag_rect = bounds;
                self.sidebar_scroll.pointer_down(bounds, position);
            }
            labels::SCROLL_VIEW_BAR => {
                self.drag = Drag::ScrollViewBar;
                self.drag_rect = bounds;
                self.scroll_view.pointer_down(bounds, position);
            }
            labels::LIST_SCROLLBAR => {
                self.drag = Drag::ListScrollbar;
                self.drag_rect = bounds;
                self.list_scroll.pointer_down(bounds, position);
                self.list.scroll_to_offset(self.list_scroll.offset());
            }
            labels::CODE_RESIZE => {
                self.drag = Drag::CodeResize;
                self.drag_rect = bounds;
                self.code_drag_start = (self.code_panel.height, position.y);
            }
            _ => {}
        }
    }

    /// Ends every drag and text selection a release or a lost window implies.
    fn end_drag(&mut self) -> Update {
        self.input.pointer_up();
        self.area.pointer_up();
        self.filter.pointer_up();
        let drag = std::mem::take(&mut self.drag);
        let changed = match drag {
            Drag::SplitOuter => self.split_outer.pointer_up(),
            Drag::SplitInner => self.split_inner.pointer_up(),
            Drag::SplitSidebar => self.split.pointer_up(),
            Drag::PageScrollbar => self.stage_scroll.pointer_up(),
            Drag::SidebarScrollbar => self.sidebar_scroll.pointer_up(),
            Drag::ScrollViewBar => self.scroll_view.pointer_up(),
            Drag::ListScrollbar => self.list_scroll.pointer_up(),
            Drag::None | Drag::Slider | Drag::CodeResize => false,
        };
        rebuild_if(changed)
    }

    /// A resize drops transient layers so no anchor can outlive its trigger.
    fn resized(&mut self, arena: &mut Arena) -> Update {
        self.tooltip = false;
        self.drag = Drag::None;
        let closed = self.select_open || self.menu_open;
        self.close_transient(arena);
        rebuild_if(closed)
    }

    /// Wheel routing: the sidebar, then a page's own scroller, then the stage.
    fn wheel(&mut self, delta: f32, cx: &Cx<'_>) -> Update {
        let metrics = self.metrics;
        let over_sidebar = if metrics.compact {
            self.sidebar_open
        } else {
            self.last_pointer.x <= metrics.sidebar_w
        };
        if over_sidebar {
            return rebuild_if(self.sidebar_scroll.scroll_by(delta));
        }
        if over_box(cx, labels::CODE_SNIPPET, self.last_pointer) {
            let max_scroll = (self.code_panel.content_h - self.code_panel.height).max(0.0);
            let next = (self.code_panel.scroll + delta).clamp(0.0, max_scroll);
            let changed = (next - self.code_panel.scroll).abs() > f32::EPSILON;
            self.code_panel.scroll = next;
            return rebuild_if(changed);
        }
        match self.page {
            PageId::VirtualList if over_box(cx, labels::VIRTUAL_LIST, self.last_pointer) => {
                let before = self.list.offset();
                self.list.scroll_by(delta);
                rebuild_if(self.list.offset() != before)
            }
            PageId::Table if over_box(cx, labels::TABLE, self.last_pointer) => {
                rebuild_if(self.table.scroll.scroll_by(delta))
            }
            PageId::ScrollView if over_box(cx, labels::SCROLL_VIEW, self.last_pointer) => {
                rebuild_if(self.scroll_view.scroll_by(delta))
            }
            _ => rebuild_if(self.stage_scroll.scroll_by(delta)),
        }
    }

    /// Raw keys reaching the app: text fields and table rows still own their
    /// arrows. Range controls (slider/splits/scrollbars) never arrive here —
    /// the runtime turns their arrows into [`AppEvent::Step`] (see `step_by`).
    fn key_down(&mut self, key: KeyChord, cx: &mut Cx<'_>) -> Update {
        // Palette owns arrows/Enter while open; other keys fall through
        // to the palette field below.
        if self.palette_open {
            match key.key {
                Key::ArrowDown => return rebuild_if(self.palette_move(1)),
                Key::ArrowUp => return rebuild_if(self.palette_move(-1)),
                Key::Enter => {
                    if let Some(page) = self.palette_active() {
                        self.palette_open = false;
                        return rebuild_if(self.open_page(page));
                    }
                    return Update::None;
                }
                _ => {}
            }
        }
        if self.focused_field(cx).is_some() {
            return self.type_into_focus(&AppEvent::KeyDown { key }, cx);
        }
        let Some(label) = cx.focused_label().clone() else {
            return Update::None;
        };
        let Some(index) = label
            .strip_prefix(labels::TABLE_ROW_PREFIX)
            .and_then(|rest| rest.parse::<usize>().ok())
        else {
            return Update::None;
        };
        self.step_row(index, key.key, cx)
    }

    /// Runtime-dispatched arrow stepping for the focused range control.
    fn step_by(&mut self, label: &str, direction: i32) -> Update {
        // Framework roving moves table focus and reports the new row
        // here; selection follows (T28).
        if let Some(rest) = label.strip_prefix(labels::TABLE_ROW_PREFIX)
            && let Ok(index) = rest.parse::<usize>()
        {
            self.table.select(Some(index));
            return Update::Rebuild;
        }
        // Rows are labelled by their first cell (T28e): match on it in
        // the sorted order the widget paints.
        if let Some(index) = self
            .sorted_rows()
            .iter()
            .position(|row| row.first().is_some_and(|first| first == label))
        {
            self.table.select(Some(index));
            return Update::Rebuild;
        }
        match label {
            labels::STATEFUL_RANGE => {
                let changed = match direction {
                    i32::MIN => self.stateful_range.set(self.stateful_range.min()),
                    i32::MAX => self.stateful_range.set(self.stateful_range.max()),
                    d => self.stateful_range.step_by(d.signum()),
                };
                rebuild_if(changed)
            }
            labels::STATEFUL_COLOR => {
                let next = match direction {
                    i32::MIN => 0.0,
                    i32::MAX => 360.0,
                    d => self.stateful_color.hue() + 4.0 * d.signum() as f32,
                };
                rebuild_if(self.stateful_color.set_hue(next))
            }
            // Phase 5 (F3): saturation/value sliders step like hue.
            labels::SATURATION => {
                let next = match direction {
                    i32::MIN => 0.0,
                    i32::MAX => 1.0,
                    d => self.stateful_color.saturation() + 0.05 * d.signum() as f32,
                };
                rebuild_if(self.stateful_color.set_saturation(next))
            }
            labels::VALUE => {
                let next = match direction {
                    i32::MIN => 0.0,
                    i32::MAX => 1.0,
                    d => self.stateful_color.value() + 0.05 * d.signum() as f32,
                };
                rebuild_if(self.stateful_color.set_value(next))
            }
            labels::CODE_RESIZE => {
                // Down grows (like dragging the handle down), even though
                // slider steps treat Down as decreasing.
                let next = match direction {
                    i32::MIN => 48.0,
                    i32::MAX => 360.0,
                    d => self.code_panel.height - 12.0 * d.signum() as f32,
                };
                rebuild_if({
                    let clamped = next.clamp(48.0, 360.0);
                    let changed = (clamped - self.code_panel.height).abs() > f32::EPSILON;
                    self.code_panel.height = clamped;
                    changed
                })
            }
            labels::SLIDER => self.step_slider(direction),
            labels::SPLIT_OUTER => step_split(&mut self.split_outer, direction),
            labels::SPLIT_INNER => step_split(&mut self.split_inner, direction),
            labels::SIDEBAR_DIVIDER => step_split(&mut self.split, direction),
            labels::PAGE_SCROLLBAR => step_bar(&mut self.stage_scroll, direction),
            labels::SIDEBAR_SCROLLBAR => step_bar(&mut self.sidebar_scroll, direction),
            labels::SCROLL_VIEW_BAR => step_bar(&mut self.scroll_view, direction),
            labels::LIST_SCROLLBAR => {
                let update = step_bar(&mut self.list_scroll, direction);
                self.list.scroll_to_offset(self.list_scroll.offset());
                update
            }
            _ => Update::None,
        }
    }

    /// Moves the slider by one step, or to either end.
    fn step_slider(&mut self, direction: i32) -> Update {
        let next = if direction == i32::MIN {
            0.0
        } else if direction == i32::MAX {
            1.0
        } else {
            (self.slider + 0.05 * direction.signum() as f32).clamp(0.0, 1.0)
        };
        if (next - self.slider).abs() <= f32::EPSILON {
            return Update::None;
        }
        self.slider = next;
        Update::Rebuild
    }

    /// Walks table selection with the arrow keys and keeps the ring on the row.
    fn step_row(&mut self, index: usize, key: Key, cx: &mut Cx<'_>) -> Update {
        let last = self.table_rows.len().saturating_sub(1);
        let next = match key {
            Key::ArrowDown => (index + 1).min(last),
            Key::ArrowUp => index.saturating_sub(1),
            Key::Home => 0,
            Key::End => last,
            _ => return Update::None,
        };
        self.table.select(Some(next));
        let next_label = format!("{}{next}", labels::TABLE_ROW_PREFIX);
        let _ = focus_label(cx, &next_label);
        Update::Rebuild
    }

    /// Records the bounds an overlay anchors to, before it mounts.
    fn record_anchor(&mut self, label: &str, bounds: Option<Rect>) {
        let Some(bounds) = bounds else {
            return;
        };
        if label == labels::OPEN_MENU {
            self.menu_anchor = bounds;
        } else if label == labels::OPEN_POPOVER {
            self.popover_anchor = bounds;
        } else if label == labels::OPEN_CONTEXT {
            self.context_anchor = bounds;
        } else if label == labels::SELECT_PLACEHOLDER || labels::SELECT_OPTIONS.contains(&label) {
            self.select_anchor = bounds;
        }
    }

    /// Closes an open dropdown or command menu and its stack entry,
    /// returning focus to the control that opened it.
    fn close_transient(&mut self, arena: &mut Arena) {
        self.palette_open = false;
        self.context_menu.close();
        self.popover.close();
        if !(self.select_open || self.menu_open) {
            return;
        }
        self.select_open = false;
        self.menu_open = false;
        if self.overlays.top_kind() == Some(OverlayKind::Menu) {
            let _ = self.overlays.close_top_restoring(arena);
        }
    }
}

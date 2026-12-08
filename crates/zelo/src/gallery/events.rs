//! Gallery event handling: hover, press, focus, clicks, scrolling, and typing.
//!
//! Hover and press are tracked by the runtime, so this module only resolves what
//! a press *means*: it never keeps its own hover snapshot.

use zelo_core::{Key, NodeId, Rect, SemanticRole};
use zelo_kit::OverlayKind;

use crate::app::{AppEvent, Cx, Update};

use super::{AREA_HINT, Gallery};

impl Gallery {
    pub(super) fn handle_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        match event.clone() {
            AppEvent::KeyDown { key } if key.key == Key::Escape => self.dismiss_top_overlay(),
            AppEvent::Activate {
                node,
                label: Some(label),
                ..
            } => self.activate_control(&label, node, cx),
            AppEvent::PointerDown { position, .. } => self.press_at(position, cx),
            AppEvent::PointerMoved(position) => self.move_to(position, cx),
            AppEvent::PointerUp { .. } => {
                self.dragging_slider = false;
                self.input.pointer_up();
                self.area.pointer_up();
                Update::None
            }
            AppEvent::FocusChanged(false) => {
                self.dragging_slider = false;
                self.input.pointer_up();
                self.area.pointer_up();
                Update::None
            }
            AppEvent::Resized { .. } => {
                self.tooltip_visible = false;
                if self.select_open || self.menu_open {
                    self.select_open = false;
                    self.menu_open = false;
                    self.overlays.close_all();
                    Update::Rebuild
                } else {
                    Update::None
                }
            }
            AppEvent::Scroll { delta_y, .. } => match self.tab {
                2 => self.scroll_list(delta_y),
                1 => self.scroll_containers(delta_y, cx),
                _ => Update::None,
            },
            AppEvent::KeyDown { key } if self.slider_has_focus(cx) => self.step_slider(key.key),
            AppEvent::Text(_) | AppEvent::ImePreedit { .. } | AppEvent::KeyDown { .. } => {
                self.type_into_focus(&event, cx)
            }
            _ => Update::None,
        }
    }

    /// Anchors a trigger and runs its activation.
    ///
    /// Keyboard and assistive activation reach the very same reducer the pointer
    /// uses, so `Space` on a focused `Checkbox` or `Switch` toggles it exactly
    /// as a click does, and `Enter` on a focused `Menu` opens it in place.
    fn activate_control(&mut self, label: &str, node: NodeId, cx: &Cx<'_>) -> Update {
        let bounds = cx.arena.get(node).map(|target| target.bounds);
        self.anchor_for(label, bounds);
        self.activate(label)
    }

    /// Records the anchor bounds of a `Menu` or `Select` trigger before it opens.
    fn anchor_for(&mut self, label: &str, bounds: Option<Rect>) {
        let Some(bounds) = bounds else {
            return;
        };
        if label == "Menu" {
            self.menu_anchor = bounds;
        } else if matches!(label, "Select" | "Choose…") {
            self.select_anchor = bounds;
        }
    }

    /// Closes the top-most overlay, mirroring it back onto the gallery's own flags.
    fn dismiss_top_overlay(&mut self) -> Update {
        let kind = self.overlays.top_kind();
        if !self.overlays.handle_escape() {
            return Update::None;
        }
        match kind {
            Some(OverlayKind::Dialog) => self.dialog_open = false,
            Some(OverlayKind::Menu) => {
                self.select_open = false;
                self.menu_open = false;
            }
            Some(OverlayKind::Toast) | None => self.toast_message = None,
        }
        Update::Rebuild
    }

    fn press_at(&mut self, position: zelo_core::Point, cx: &mut Cx<'_>) -> Update {
        self.last_pointer = position;
        // A press outside the command menu dismisses it; a press on a command
        // stays open until PointerUp fires AppEvent::Activate.
        if self.menu_open {
            let on_command = cx
                .hit_label(position)
                .is_some_and(|(label, _)| Self::is_menu_command(&label));
            if !on_command {
                self.menu_open = false;
                self.overlays.close_top();
                return Update::Rebuild;
            }
        }

        if self.dialog_open {
            let Some((_, node)) = cx.hit_label(position) else {
                // A press on the scrim dismisses the dialog.
                self.dialog_open = false;
                self.overlays.close_top();
                return Update::Rebuild;
            };
            let is_dialog = cx
                .arena
                .get(node)
                .is_some_and(|target| target.role == SemanticRole::Dialog);
            if is_dialog {
                self.dialog_open = false;
                self.overlays.close_top();
                return Update::Rebuild;
            }
            cx.focus_node(Some(node));
            return Update::Rebuild;
        }

        let Some((label, node)) = cx.hit_label(position) else {
            if self.select_open {
                self.select_open = false;
                self.overlays.close_top();
                return Update::Rebuild;
            }
            // A press on empty space drops focus, so no ring is left behind.
            let had_focus = cx.focused_label.is_some();
            cx.focus_node(None);
            return if had_focus {
                Update::Rebuild
            } else {
                Update::None
            };
        };

        if self.select_open
            && !matches!(
                label.as_str(),
                "Select" | "Choose…" | "Option A" | "Option B" | "Option C"
            )
        {
            self.select_open = false;
            self.overlays.close_top();
        }

        let role = cx.arena.get(node).map(|target| target.role);
        let is_text_input = role == Some(SemanticRole::TextInput);
        if is_text_input {
            if let Some(index) = cx.hit_test_text(node, position) {
                let clicks = cx.clicks;
                let edit = if label == AREA_HINT {
                    &mut self.area
                } else {
                    &mut self.input
                };
                edit.pointer_down(index, clicks);
            }
            cx.focus_node(Some(node));
            return Update::Rebuild;
        }

        let bounds = cx.arena.get(node).map(|target| target.bounds);
        if label == "Slider"
            && let Some(bounds) = bounds
        {
            self.dragging_slider = true;
            self.slider_bounds = bounds;
            self.slider = slider_ratio(bounds, position);
            self.progress = self.slider;
            cx.focus_node(Some(node));
            return Update::Rebuild;
        }
        self.anchor_for(&label, bounds);
        cx.focus_node(Some(node));
        Update::Rebuild
    }

    fn move_to(&mut self, position: zelo_core::Point, cx: &mut Cx<'_>) -> Update {
        self.last_pointer = position;
        if self.dragging_slider && !self.slider_bounds.is_empty() {
            let ratio = slider_ratio(self.slider_bounds, position);
            if (ratio - self.slider).abs() > 0.002 {
                self.slider = ratio;
                self.progress = ratio;
                return Update::Rebuild;
            }
            return Update::None;
        }

        // Only shape/hit-test text while actively drag-selecting (never on hover).
        let dragging_text = cx.arena.focused().and_then(|focused| {
            let node = cx.arena.get(focused)?;
            if node.role != SemanticRole::TextInput {
                return None;
            }
            let multiline = node.label.as_deref() == Some(AREA_HINT);
            let dragging = if multiline {
                self.area.is_dragging()
            } else {
                self.input.is_dragging()
            };
            dragging.then_some((focused, multiline))
        });
        if let Some((focused, multiline)) = dragging_text
            && let Some(index) = cx.hit_test_text(focused, position)
        {
            let edit = if multiline {
                &mut self.area
            } else {
                &mut self.input
            };
            if edit.pointer_drag(index) {
                return Update::Rebuild;
            }
        }

        // The CPU badge is a label, not a control, so its hint is resolved here;
        // hovering a real control is already tracked by the runtime.
        let over_badge = cx
            .hit_label(position)
            .is_some_and(|(label, _)| label == "CPU");
        if over_badge && let Some(anchor) = cx.bounds_of("CPU") {
            self.tooltip_anchor = anchor;
        }
        if over_badge != self.tooltip_visible {
            self.tooltip_visible = over_badge;
            return Update::Rebuild;
        }
        Update::None
    }

    fn slider_has_focus(&self, cx: &Cx<'_>) -> bool {
        cx.arena
            .focused()
            .and_then(|id| cx.arena.get(id))
            .is_some_and(|node| node.role == SemanticRole::Slider)
    }

    /// Adjusts the focused slider from keyboard arrow, Home, and End keys.
    fn step_slider(&mut self, key: Key) -> Update {
        let next = match key {
            Key::ArrowLeft | Key::ArrowDown => (self.slider - 0.05).clamp(0.0, 1.0),
            Key::ArrowRight | Key::ArrowUp => (self.slider + 0.05).clamp(0.0, 1.0),
            Key::Home => 0.0,
            Key::End => 1.0,
            _ => return Update::None,
        };
        if (next - self.slider).abs() <= f32::EPSILON {
            return Update::None;
        }
        self.slider = next;
        self.progress = next;
        Update::Rebuild
    }

    fn scroll_containers(&mut self, delta: f32, cx: &Cx<'_>) -> Update {
        let over_scroller = cx
            .bounds_of("Scroll view box")
            .is_some_and(|bounds| bounds.contains(self.last_pointer))
            || cx
                .hovered_label
                .as_deref()
                .is_some_and(|label| label.starts_with("Scrolled row"));
        if !over_scroller || !self.scroll.scroll_by(delta) {
            return Update::None;
        }
        Update::Rebuild
    }

    fn type_into_focus(&mut self, event: &AppEvent, cx: &mut Cx<'_>) -> Update {
        let arena_focus = cx.arena.focused().and_then(|focus| {
            let node = cx.arena.get(focus)?;
            if node.role == SemanticRole::TextInput {
                Some(node.label.as_deref() == Some(AREA_HINT))
            } else {
                None
            }
        });
        let Some(multiline) = arena_focus else {
            return Update::None;
        };
        let edit = if multiline {
            &mut self.area
        } else {
            &mut self.input
        };

        match event {
            AppEvent::Text(text) => edit.insert(text),
            AppEvent::ImePreedit { cursor } => edit.set_preedit(None, *cursor),
            AppEvent::KeyDown { key } if key.key == Key::Enter && multiline => edit.insert("\n"),
            AppEvent::KeyDown { key } if key.key == Key::Enter => return Update::None,
            AppEvent::KeyDown { key } if key.key == Key::Backspace => {
                if key.modifiers.alt || key.modifiers.ctrl {
                    edit.delete_word_backward();
                } else {
                    edit.backspace();
                }
            }
            AppEvent::KeyDown { key } if key.key == Key::Delete => edit.delete_forward(),
            AppEvent::KeyDown { key } if key.key == Key::ArrowLeft => {
                if key.modifiers.meta {
                    edit.move_line_start(key.modifiers.shift);
                } else if key.modifiers.alt || key.modifiers.ctrl {
                    edit.move_word_left(key.modifiers.shift);
                } else {
                    edit.move_left(key.modifiers.shift);
                }
            }
            AppEvent::KeyDown { key } if key.key == Key::ArrowRight => {
                if key.modifiers.meta {
                    edit.move_line_end(key.modifiers.shift);
                } else if key.modifiers.alt || key.modifiers.ctrl {
                    edit.move_word_right(key.modifiers.shift);
                } else {
                    edit.move_right(key.modifiers.shift);
                }
            }
            AppEvent::KeyDown { key } if key.key == Key::ArrowUp && multiline => {
                edit.move_line_up(key.modifiers.shift);
            }
            AppEvent::KeyDown { key } if key.key == Key::ArrowDown && multiline => {
                edit.move_line_down(key.modifiers.shift);
            }
            AppEvent::KeyDown { key } if key.key == Key::Home => {
                edit.move_line_start(key.modifiers.shift);
            }
            AppEvent::KeyDown { key } if key.key == Key::End => {
                edit.move_line_end(key.modifiers.shift);
            }
            AppEvent::KeyDown { key }
                if key.key == Key::Character('a') && (key.modifiers.meta || key.modifiers.ctrl) =>
            {
                edit.select_all();
            }
            AppEvent::KeyDown { key }
                if key.key == Key::Character('c') && (key.modifiers.meta || key.modifiers.ctrl) =>
            {
                if let Some(copied) = edit.copy_text() {
                    let _ = cx.clipboard.set(&copied);
                }
                return Update::None;
            }
            AppEvent::KeyDown { key }
                if key.key == Key::Character('x') && (key.modifiers.meta || key.modifiers.ctrl) =>
            {
                let Some(cut) = edit.cut_text() else {
                    return Update::None;
                };
                let _ = cx.clipboard.set(&cut);
            }
            AppEvent::KeyDown { key }
                if key.key == Key::Character('v') && (key.modifiers.meta || key.modifiers.ctrl) =>
            {
                let Ok(pasted) = cx.clipboard.get() else {
                    return Update::None;
                };
                if pasted.is_empty() {
                    return Update::None;
                }
                edit.paste(&pasted);
            }
            AppEvent::KeyDown { key }
                if key.key == Key::Character('z') && (key.modifiers.meta || key.modifiers.ctrl) =>
            {
                if key.modifiers.shift {
                    edit.redo();
                } else {
                    edit.undo();
                }
            }
            _ => return Update::None,
        }
        Update::Rebuild
    }
}

/// Slider value under `position`, using the same 8px thumb inset as the widget.
fn slider_ratio(bounds: zelo_core::Rect, position: zelo_core::Point) -> f32 {
    let inner = (bounds.width - 16.0).max(1.0);
    ((position.x - bounds.x - 8.0) / inner).clamp(0.0, 1.0)
}

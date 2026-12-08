//! Gallery event handling: hover, press, focus, clicks, scrolling, and typing.

use zelo_core::{Key, SemanticRole, focus_next, focus_prev, set_focus};

use crate::app::{AppEvent, Cx, Update};

use super::Gallery;

impl Gallery {
    pub(super) fn handle_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        match event.clone() {
            AppEvent::KeyDown { key } if key.key == Key::Escape => {
                if self.overlays.handle_escape() {
                    if self.dialog_open {
                        self.dialog_open = false;
                    } else if self.select_open {
                        self.select_open = false;
                    } else {
                        self.toast_message = None;
                    }
                    return Update::Rebuild;
                }
                Update::None
            }
            AppEvent::KeyDown { key } if key.key == Key::Tab => {
                let scope = if self.dialog_open {
                    cx.arena
                        .iter()
                        .find(|(_, node)| node.visible && node.role == SemanticRole::Dialog)
                        .map(|(id, _)| id)
                        .or_else(|| cx.arena.root())
                } else {
                    cx.arena.root()
                };
                if let Some(root) = scope {
                    let current = cx.arena.focused();
                    let next = if key.modifiers.shift {
                        focus_prev(cx.arena, root, current).ok().flatten()
                    } else {
                        focus_next(cx.arena, root, current).ok().flatten()
                    };
                    self.focused_input = next.and_then(|id| {
                        let node = cx.arena.get(id)?;
                        (node.role == SemanticRole::TextInput)
                            .then(|| node.label.as_deref() == Some("Write something longer…"))
                    });
                }
                Update::Rebuild
            }
            AppEvent::KeyDown { key }
                if matches!(key.key, Key::Enter | Key::Space) && self.focused_input.is_none() =>
            {
                if let Some(label) = cx.focused_label.as_deref() {
                    self.activate(label)
                } else {
                    Update::None
                }
            }
            AppEvent::PointerDown { position, .. } => {
                // The pressed fill is resolved before the click so the rebuild
                // that follows already paints the pressed state.
                self.pressed_label = Self::hover_label(cx.arena, position);
                if self.dialog_open {
                    if let Some((label, node)) = Self::label_of(cx.arena, position) {
                        let is_dialog = cx
                            .arena
                            .get(node)
                            .is_some_and(|n| n.role == SemanticRole::Dialog);
                        return if is_dialog {
                            self.dialog_open = false;
                            self.overlays.close_top();
                            Update::Rebuild
                        } else {
                            self.activate(&label)
                        };
                    }
                    // A press on the scrim dismisses the dialog.
                    self.dialog_open = false;
                    self.overlays.close_top();
                    return Update::Rebuild;
                }

                if let Some((label, node)) = Self::label_of(cx.arena, position) {
                    if self.select_open
                        && !matches!(
                            label.as_str(),
                            "Select" | "Choose…" | "Option A" | "Option B" | "Option C"
                        )
                    {
                        self.select_open = false;
                        self.overlays.close_top();
                    }
                    let is_text_input = cx
                        .arena
                        .get(node)
                        .is_some_and(|n| n.role == SemanticRole::TextInput);
                    self.focused_input =
                        is_text_input.then(|| label.as_str() == "Write something longer…");
                    if label == "Slider"
                        && let Some(bounds) = cx.arena.get(node).map(|node| node.bounds)
                    {
                        self.dragging_slider = true;
                        self.slider_bounds = bounds;
                        let inner = (bounds.width - 16.0).max(1.0);
                        let ratio = ((position.x - bounds.x - 8.0) / inner).clamp(0.0, 1.0);
                        self.slider = ratio;
                        self.progress = ratio;
                        let _ = set_focus(cx.arena, Some(node));
                        return Update::Rebuild;
                    }
                    if matches!(label.as_str(), "Select" | "Choose…")
                        && let Some(bounds) = cx.arena.get(node).map(|node| node.bounds)
                    {
                        self.select_anchor = bounds;
                    }
                    let _ = set_focus(cx.arena, Some(node));
                    let update = self.activate(&label);
                    if update == Update::None {
                        return Update::Rebuild;
                    }
                    return update;
                }

                self.focused_input = None;
                if self.select_open {
                    self.select_open = false;
                    self.overlays.close_top();
                    return Update::Rebuild;
                }
                // A press on empty space drops focus, so no ring is left behind.
                let had_focus = cx.arena.focused().is_some();
                let _ = set_focus(cx.arena, None);
                if had_focus {
                    Update::Rebuild
                } else {
                    Update::None
                }
            }
            AppEvent::PointerMoved(position) => {
                if self.dragging_slider && !self.slider_bounds.is_empty() {
                    let inner = (self.slider_bounds.width - 16.0).max(1.0);
                    let ratio = ((position.x - self.slider_bounds.x - 8.0) / inner).clamp(0.0, 1.0);
                    if (ratio - self.slider).abs() > 0.002 {
                        self.slider = ratio;
                        self.progress = ratio;
                        return Update::Rebuild;
                    }
                    return Update::None;
                }
                // Hovering rebuilds only when the hovered control actually
                // changes, never on every pixel of pointer movement.
                let hovered = Self::hover_label(cx.arena, position);
                if hovered == self.hovered_label {
                    return Update::None;
                }
                self.hovered_label = hovered;
                Update::Rebuild
            }
            AppEvent::PointerUp { .. } => {
                self.dragging_slider = false;
                if self.pressed_label.take().is_some() {
                    Update::Rebuild
                } else {
                    Update::None
                }
            }
            AppEvent::FocusChanged(false) => {
                self.dragging_slider = false;
                let changed =
                    self.hovered_label.take().is_some() | self.pressed_label.take().is_some();
                if changed {
                    Update::Rebuild
                } else {
                    Update::None
                }
            }
            AppEvent::Resized { .. } => {
                if self.select_open {
                    self.select_open = false;
                    self.overlays.close_top();
                    Update::Rebuild
                } else {
                    Update::None
                }
            }
            AppEvent::Scroll { delta_y, .. } => self.scroll_list(delta_y),
            AppEvent::Text(_) | AppEvent::ImePreedit { .. } | AppEvent::KeyDown { .. } => {
                self.type_into_focus(&event, cx)
            }
            _ => Update::None,
        }
    }

    fn type_into_focus(&mut self, event: &AppEvent, cx: &mut Cx<'_>) -> Update {
        let arena_focus = cx.arena.focused().and_then(|focus| {
            let node = cx.arena.get(focus)?;
            if node.role == SemanticRole::TextInput {
                Some(node.label.as_deref() == Some("Write something longer…"))
            } else {
                None
            }
        });
        let Some(multiline) = self.focused_input.or(arena_focus) else {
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
            AppEvent::KeyDown { key } if key.key == Key::Backspace => edit.backspace(),
            AppEvent::KeyDown { key } if key.key == Key::Delete => edit.delete_forward(),
            AppEvent::KeyDown { key } if key.key == Key::ArrowLeft => {
                edit.move_left(key.modifiers.shift);
            }
            AppEvent::KeyDown { key } if key.key == Key::ArrowRight => {
                edit.move_right(key.modifiers.shift);
            }
            AppEvent::KeyDown { key } if key.key == Key::Home => edit.move_line_start(false),
            AppEvent::KeyDown { key } if key.key == Key::End => edit.move_line_end(false),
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

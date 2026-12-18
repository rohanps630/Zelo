//! Platform adapters: winit events, frames, titles, IME anchors, and AccessKit.

use std::time::Instant;

use accesskit::ActionRequest;

use super::{App, AppEvent, Runtime, Update};
use zelo_core::{
    KeyChord, NodeId, Point, Rect, SemanticRole, TextHitRequest, TextHitTest, caret_rect,
};
use zelo_cpu::RenderBackend;
use zelo_platform::{CursorIcon, PlatformApp, PlatformEvent, WakeCallback};

impl<A: App, R: RenderBackend> PlatformApp for Runtime<A, R> {
    fn set_waker(&mut self, waker: WakeCallback) {
        self.wakeups.set_waker(waker);
    }

    fn on_event(&mut self, event: PlatformEvent) -> bool {
        let handled = match event {
            PlatformEvent::Resized { size, scale_factor } => {
                self.set_viewport(size, scale_factor);
                self.surface_valid = false;
                let update = self.dispatch(AppEvent::Resized { size, scale_factor });
                let _ = self.apply(update);
                true
            }
            PlatformEvent::PointerMoved(position) => {
                self.update_cursor(position);
                let update = self.dispatch(AppEvent::PointerMoved(position));
                self.apply(update)
            }
            PlatformEvent::PointerDown { button, position } => {
                let context = if button == zelo_platform::PointerButton::Secondary {
                    zelo_core::hit_interactive_key(self.arena(), position).map(|(key, node)| {
                        AppEvent::ContextMenu {
                            position,
                            key,
                            node,
                        }
                    })
                } else {
                    None
                };
                let mut update = self.dispatch(AppEvent::PointerDown { button, position });
                if let Some(event) = context
                    && self.dispatch(event) == Update::Rebuild
                {
                    update = Update::Rebuild;
                }
                self.apply(update)
            }
            PlatformEvent::PointerUp { button, position } => {
                let update = self.dispatch(AppEvent::PointerUp { button, position });
                self.apply(update)
            }
            PlatformEvent::PointerCancel { position } => {
                // P0-02: a cancelled gesture releases its press without
                // activating the control under the pointer.
                let update = self.dispatch(AppEvent::PointerCancel { position });
                self.apply(update)
            }
            PlatformEvent::Scroll { delta_x, delta_y } => {
                let update = self.dispatch(AppEvent::Scroll { delta_x, delta_y });
                self.apply(update)
            }
            PlatformEvent::KeyDown {
                key,
                modifiers,
                repeat,
            } => {
                let chord = KeyChord::with_modifiers(key, modifiers);
                if repeat {
                    self.handle_key_repeat(chord)
                } else {
                    self.handle_key(chord, true)
                }
            }
            PlatformEvent::KeyUp { key, modifiers } => {
                self.handle_key(KeyChord::with_modifiers(key, modifiers), false)
            }
            PlatformEvent::ImePreedit { text, cursor } => {
                let update = self.dispatch(AppEvent::ImePreedit { text, cursor });
                self.apply(update)
            }
            PlatformEvent::TextCommitted(text) => {
                let update = self.dispatch(AppEvent::Text(text));
                self.apply(update)
            }
            PlatformEvent::FocusChanged(focused) => {
                // J8 blink pause/restart lives in `dispatch` so the
                // harness `send` path behaves identically.
                let update = self.dispatch(AppEvent::FocusChanged(focused));
                self.apply(update)
            }
            PlatformEvent::Wakeup => self.drain_wakeups(),
            PlatformEvent::TimerFired => self.fire_due_timers(),
            PlatformEvent::ThemeChanged(dark) => {
                let update = self.dispatch(AppEvent::ThemeChanged(dark));
                self.apply(update)
            }
            PlatformEvent::FileDropped(path) => {
                let update = self.dispatch(AppEvent::FileDropped(path));
                self.apply(update)
            }
            PlatformEvent::HoveredFile(path) => {
                let update = self.dispatch(AppEvent::HoveredFile(path));
                self.apply(update)
            }
            PlatformEvent::HoveredFileCancelled => {
                let update = self.dispatch(AppEvent::HoveredFileCancelled);
                self.apply(update)
            }
            PlatformEvent::AccessibilityChanged(settings) => {
                // J7: Reduce Motion drives the motion registry here so
                // every app benefits without handling the event; views
                // reading `cx.accessibility()` rebuild on the change.
                let changed = self.display != settings;
                self.display = settings;
                self.set_reduced_motion(settings.reduce_motion);
                let update = self.dispatch(AppEvent::AccessibilityChanged(settings));
                let applied = self.apply(update);
                if changed && !applied {
                    self.needs_rebuild = true;
                    self.needs_redraw = true;
                }
                applied || changed
            }
            PlatformEvent::PointerLeft => {
                let update = self.dispatch(AppEvent::PointerLeft);
                self.apply(update)
            }
            PlatformEvent::Shutdown => {
                let update = self.dispatch(AppEvent::Shutdown);
                let applied = self.apply(update);
                // Terminal: results queued before the final event must
                // not deliver after it (Phase 7a lifecycle contract).
                self.shutdown();
                applied
            }
            PlatformEvent::CloseRequested => {
                // Return value means ALLOW-CLOSE for this event only;
                // the app vetoes via `cx.cancel_close()` (T22a).
                self.close_vetoed = false;
                let update = self.dispatch(AppEvent::CloseRequested);
                let _ = self.apply(update);
                return !self.close_vetoed;
            }
        };
        handled || self.needs_redraw || self.motion.is_active()
    }

    fn render(&mut self, physical_width: u32, physical_height: u32, scale_factor: f32) -> &[u8] {
        self.render_with_status(physical_width, physical_height, scale_factor)
            .1
    }

    fn render_with_status(
        &mut self,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> (bool, &[u8]) {
        let scale = scale_factor.max(1.0);
        let size = zelo_core::Size::new(
            physical_width as f32 / scale,
            physical_height as f32 / scale,
        );
        self.set_viewport(size, scale);
        self.frame(physical_width, physical_height);
        let presentable = self.surface_valid();
        (presentable, self.renderer().surface().pixels())
    }

    fn take_title_update(&mut self) -> Option<String> {
        let title = self.app().title()?;
        if self.applied_title.as_ref() == Some(&title) {
            return None;
        }
        self.applied_title = Some(title.clone());
        Some(title)
    }

    fn cursor_icon(&self) -> CursorIcon {
        self.cursor_icon
    }

    fn ime_cursor_area(&mut self) -> Option<Rect> {
        // F07/V05: publish IME state only from a committed, presented frame.
        if !self.recovery.presentation_current() {
            return None;
        }
        let focused = self.arena.focused()?;
        // Snapshot the node's fields first: the shaping engine below is
        // borrowed mutably from the renderer, disjoint from the arena.
        let node = {
            let node = self.arena.get(focused)?;
            if node.role != SemanticRole::TextInput || node.bounds.is_empty() {
                return None;
            }
            ImeNode {
                bounds: node.bounds,
                padding: node.layout.padding,
                text: node.text.clone().unwrap_or_default(),
                // P2-10: the IME anchor sits on the active caret — the
                // range's start for a backward selection, its end
                // otherwise — never always the normalized start.
                caret: node.selection.map_or_else(
                    || node.text.as_ref().map_or(0, String::len),
                    |(start, end)| if node.selection_backward { start } else { end },
                ),
                font_size: node.font_size,
                weight: node.font_weight,
                family: node.font_family,
                font_style: node.font_style,
                wrap: node.wrap,
            }
        };
        let scale = self.scale_factor;
        let engine = self.renderer.resources().text_engine_mut();
        ime_area(&node, engine, scale)
    }

    fn wants_animation(&self) -> bool {
        self.wants_paint_frame()
    }

    fn next_timer_deadline(&self) -> Option<Instant> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            // Absolute deadline from the queue's single clock (T23a) —
            // recomputing `now + remaining` here would double-count the
            // wall time already synced into the queue.
            Runtime::next_timer_deadline(self)
        }
        #[cfg(target_arch = "wasm32")]
        {
            // No std clock on the web target; the rAF loop drives timers.
            let _ = self;
            None
        }
    }

    fn access_tree(&self, scale_factor: f32) -> Option<accesskit::TreeUpdate> {
        // F07/V05: never expose state the visual surface did not present.
        if !self.recovery.presentation_current() {
            return None;
        }
        let root = self.root()?;
        Some(zelo_paint::access::build_tree_update(
            self.arena(),
            root,
            scale_factor,
            self.arena().focused(),
        ))
    }

    fn startup_failure(&self) -> Option<String> {
        self.startup_failure_reason()
    }

    fn frame_committed(&self) -> bool {
        self.recovery.is_committed()
    }

    fn frame_presented(&mut self) {
        self.mark_frame_presented();
    }

    fn note_runtime_error(&mut self, message: &str) -> bool {
        if self.last_error.is_none() {
            self.note_diagnostic(message.to_owned());
        }
        self.needs_redraw = true;
        true
    }

    fn on_menu_action(&mut self, action: zelo_core::ActionId) -> bool {
        // J3: the default Edit menu items replay as the exact key chords
        // the text-edit fallback handles (Cmd/Ctrl+Z/X/C/V/A), once —
        // the menu accelerator already consumed the physical keypress,
        // so no double handling is possible.
        if let Some(chord) = edit_menu_chord(action.name()) {
            return self.handle_key(chord, true);
        }
        let update = self.dispatch_action(action);
        self.apply(update)
    }

    fn on_access_action(&mut self, request: ActionRequest) -> bool {
        let target = NodeId::from_raw(request.target_node.0);
        match request.action {
            // Assistive technology runs the same activation path as `Enter`/`Space`,
            // so a disabled control is ignored here exactly as it is there.
            accesskit::Action::Click => self.activate_node(target),
            accesskit::Action::Focus => self.focus_access_node(target),
            accesskit::Action::Increment => self.step_access_node(target, 1),
            accesskit::Action::Decrement => self.step_access_node(target, -1),
            accesskit::Action::Expand => self.expand_access_node(target, true),
            accesskit::Action::Collapse => self.expand_access_node(target, false),
            accesskit::Action::SetTextSelection => {
                self.set_selection_access_node(target, request.data)
            }
            _ => false,
        }
    }
}

/// Chord for a default Edit-menu action id (Phase 7/J3), if it is one.
fn edit_menu_chord(name: &str) -> Option<KeyChord> {
    use zelo_core::{Key, Modifiers};
    let primary = Modifiers::primary();
    let chord = match name {
        "edit.undo" => KeyChord::with_modifiers(Key::Character('z'), primary),
        "edit.redo" => KeyChord::with_modifiers(Key::Character('z'), primary.with_shift()),
        "edit.cut" => KeyChord::with_modifiers(Key::Character('x'), primary),
        "edit.copy" => KeyChord::with_modifiers(Key::Character('c'), primary),
        "edit.paste" => KeyChord::with_modifiers(Key::Character('v'), primary),
        "edit.select-all" => KeyChord::with_modifiers(Key::Character('a'), primary),
        _ => return None,
    };
    Some(chord)
}

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Applies an AccessKit `SetTextSelection` request (T24e): the
    /// character indices become byte offsets into the target node's
    /// text and dispatch as [`AppEvent::SetTextSelection`]. Requests
    /// without selection data, addressing any node other than the
    /// target (single-run text model), or aimed at a disabled,
    /// invisible, or non-text-input node are refused.
    pub(crate) fn set_selection_access_node(
        &mut self,
        node: NodeId,
        data: Option<accesskit::ActionData>,
    ) -> bool {
        let Some(accesskit::ActionData::SetTextSelection(selection)) = data else {
            return false;
        };
        let target = accesskit::NodeId(node.raw());
        if selection.anchor.node != target || selection.focus.node != target {
            return false;
        }
        // P1-10: the ancestor chain decides too — a field under a
        // disabled or hidden ancestor refuses the request exactly as
        // dispatch does.
        let Some((key, label, text)) = self.arena.get(node).and_then(|target| {
            (zelo_core::is_effectively_visible(&self.arena, node)
                && target.role == SemanticRole::TextInput)
                .then(|| (target.key, target.label.clone(), target.text.clone()))
        }) else {
            return false;
        };
        let Some(text) = text else {
            return false;
        };
        let anchor = character_to_byte(&text, selection.anchor.character_index);
        let focus = character_to_byte(&text, selection.focus.character_index);
        let update = self.dispatch(AppEvent::SetTextSelection {
            node,
            key,
            label,
            anchor,
            focus,
        });
        self.apply(update)
    }
}

/// Byte offset of character `character_index` in `text`, clamped to
/// the text length when the index runs past the end.
fn character_to_byte(text: &str, character_index: usize) -> usize {
    text.char_indices()
        .nth(character_index)
        .map(|(byte, _char)| byte)
        .unwrap_or(text.len())
}

/// Caret rect of the focused text input, in logical pixels.
///
/// The native IME anchors its candidate window here, so a CJK or emoji
/// composition popup opens right next to the text being edited instead of in
/// the window corner.
/// Snapshot of the focused field's IME-relevant node state.
struct ImeNode {
    bounds: Rect,
    padding: zelo_core::Edges,
    text: String,
    caret: usize,
    font_size: f32,
    weight: zelo_core::FontWeight,
    family: zelo_core::FontFamily,
    font_style: zelo_core::FontStyle,
    wrap: bool,
}

fn ime_area(node: &ImeNode, hit_test: &mut dyn TextHitTest, scale: f32) -> Option<Rect> {
    // Real caret geometry from the shaping engine (T26): the origin
    // already carries the field's horizontal scroll (the kit encodes it
    // into the well's left padding). Falls back to the approximation
    // only when the engine has no caret geometry for this run.
    let origin = Point::new(
        node.bounds.x + node.padding.left,
        node.bounds.y + node.padding.top,
    );
    let inner_w = (node.bounds.width - node.padding.horizontal()).max(1.0);
    let request = TextHitRequest::new(&node.text, node.font_size, origin, origin)
        .weight(node.weight)
        .family(node.family)
        .font_style(node.font_style)
        .max_width(node.wrap.then_some(inner_w))
        .dpr(scale);
    if let Some(rect) = hit_test.caret_rect_for(&request, node.caret) {
        return Some(rect);
    }
    Some(caret_rect(
        &node.text,
        node.caret,
        node.bounds,
        node.font_size,
        node.padding,
    ))
}

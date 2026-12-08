//! Platform adapters: winit events, frames, titles, IME anchors, and AccessKit.

use std::time::Instant;

use accesskit::ActionRequest;

use super::{App, AppEvent, Runtime, Update};
use zelo_core::{Arena, KeyChord, NodeId, Rect, SemanticRole, caret_rect};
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
            PlatformEvent::LiveResizeChanged(_) => false,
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
            PlatformEvent::Scroll { delta_x, delta_y } => {
                let update = self.dispatch(AppEvent::Scroll { delta_x, delta_y });
                self.apply(update)
            }
            PlatformEvent::KeyDown {
                key,
                modifiers,
                repeat: _,
            } => self.handle_key(KeyChord::with_modifiers(key, modifiers), true),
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
            PlatformEvent::CloseRequested => false,
        };
        handled || self.needs_redraw || self.motion.is_active()
    }

    fn render(&mut self, physical_width: u32, physical_height: u32, scale_factor: f32) -> &[u8] {
        let scale = scale_factor.max(1.0);
        let size = zelo_core::Size::new(
            physical_width as f32 / scale,
            physical_height as f32 / scale,
        );
        self.set_viewport(size, scale);
        self.frame(physical_width, physical_height);
        self.renderer().surface().pixels()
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

    fn ime_cursor_area(&self) -> Option<Rect> {
        let focused = self.arena().focused()?;
        ime_area(self.arena(), focused)
    }

    fn wants_animation(&self) -> bool {
        self.needs_redraw
            || self.motion.is_active()
            || !self.arena().iter().all(|(_, node)| node.dirty.is_empty())
    }

    fn next_timer_deadline(&self) -> Option<Instant> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Runtime::next_timer_in(self).map(|remaining| Instant::now() + remaining)
        }
        #[cfg(target_arch = "wasm32")]
        {
            // No std clock on the web target; the rAF loop drives timers.
            let _ = self;
            None
        }
    }

    fn access_tree(&self, scale_factor: f32) -> Option<accesskit::TreeUpdate> {
        let root = self.root()?;
        Some(zelo_paint::access::build_tree_update(
            self.arena(),
            root,
            scale_factor,
            self.arena().focused(),
        ))
    }

    fn on_menu_action(&mut self, action: zelo_core::ActionId) -> bool {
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
            _ => false,
        }
    }
}

/// Caret rect of the focused text input, in logical pixels.
///
/// The native IME anchors its candidate window here, so a CJK or emoji
/// composition popup opens right next to the text being edited instead of in
/// the window corner.
fn ime_area(arena: &Arena, focused: NodeId) -> Option<Rect> {
    let node = arena.get(focused)?;
    if node.role != SemanticRole::TextInput || node.bounds.is_empty() {
        return None;
    }
    let caret = node.selection.map_or_else(
        || node.text.as_ref().map_or(0, String::len),
        |(start, _)| start,
    );
    let text = node.text.as_deref().unwrap_or("");
    Some(caret_rect(
        text,
        caret,
        node.bounds,
        node.font_size,
        node.layout.padding,
    ))
}

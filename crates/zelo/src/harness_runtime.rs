//! Bridges the ergonomic runtime onto the headless agent driver.

use zelo_core::{Arena, Key, KeyChord, Modifiers, Point, Size};
use zelo_cpu::{RenderBackend, SurfaceBuffer};
use zelo_harness::HarnessTarget;
use zelo_platform::PointerButton;

use crate::app::{App, AppEvent, PresentScope, RESUME_DT, Runtime};

impl<A: App, R: RenderBackend> HarnessTarget for Runtime<A, R> {
    fn pointer_move(&mut self, position: Point) {
        let _ = self.send(AppEvent::PointerMoved(position));
    }

    fn pointer_down(&mut self, position: Point) {
        let _ = self.send(AppEvent::PointerDown {
            button: PointerButton::Primary,
            position,
        });
    }

    fn pointer_up(&mut self, position: Point) {
        let _ = self.send(AppEvent::PointerUp {
            button: PointerButton::Primary,
            position,
        });
    }

    fn pointer_down_button(&mut self, button: PointerButton, position: Point) {
        // Mirror the native platform path: a secondary press on a control
        // also raises ContextMenu after the PointerDown dispatch.
        let context = if button == PointerButton::Secondary {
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
        let _ = self.send(AppEvent::PointerDown { button, position });
        if let Some(event) = context {
            let _ = self.send(event);
        }
    }

    fn pointer_up_button(&mut self, button: PointerButton, position: Point) {
        let _ = self.send(AppEvent::PointerUp { button, position });
    }

    fn pointer_cancel(&mut self, position: Point) {
        let _ = self.send(AppEvent::PointerCancel { position });
    }

    fn scroll(&mut self, delta_x: f32, delta_y: f32) {
        let _ = self.send(AppEvent::Scroll { delta_x, delta_y });
    }

    fn key_down(&mut self, key: Key, modifiers: Modifiers) {
        let _ = self.handle_key(KeyChord::with_modifiers(key, modifiers), true);
    }

    fn key_up(&mut self, key: Key, modifiers: Modifiers) {
        let _ = self.handle_key(KeyChord::with_modifiers(key, modifiers), false);
    }

    fn key_repeat(&mut self, key: Key, modifiers: Modifiers) {
        let _ = self.handle_key_repeat(KeyChord::with_modifiers(key, modifiers));
    }

    fn ime_preedit(&mut self, text: Option<String>, cursor: Option<(usize, usize)>) {
        let _ = self.send(AppEvent::ImePreedit { text, cursor });
    }

    fn window_focus(&mut self, focused: bool) {
        let _ = self.send(AppEvent::FocusChanged(focused));
    }

    fn theme_change(&mut self, dark: bool) {
        let _ = self.send(AppEvent::ThemeChanged(dark));
    }

    fn close_request(&mut self) -> bool {
        zelo_platform::PlatformApp::on_event(self, zelo_platform::PlatformEvent::CloseRequested)
    }

    fn access_action(&mut self, label: &str, action: zelo_harness::AccessActionKind) -> bool {
        use accesskit::{Action, ActionData, ActionRequest, TextPosition, TextSelection, TreeId};
        let Some(node) = self
            .arena()
            .iter()
            .find(|(_, n)| n.visible && n.label.as_deref() == Some(label))
            .map(|(id, _)| id)
        else {
            return false;
        };
        let access_id = zelo_paint::access::access_node_id(node);
        let (action, data) = match action {
            zelo_harness::AccessActionKind::Click => (Action::Click, None),
            zelo_harness::AccessActionKind::Focus => (Action::Focus, None),
            zelo_harness::AccessActionKind::Increment => (Action::Increment, None),
            zelo_harness::AccessActionKind::Decrement => (Action::Decrement, None),
            zelo_harness::AccessActionKind::Expand => (Action::Expand, None),
            zelo_harness::AccessActionKind::Collapse => (Action::Collapse, None),
            zelo_harness::AccessActionKind::SetTextSelection { anchor, focus } => (
                Action::SetTextSelection,
                Some(ActionData::SetTextSelection(TextSelection {
                    anchor: TextPosition {
                        node: access_id,
                        character_index: anchor,
                    },
                    focus: TextPosition {
                        node: access_id,
                        character_index: focus,
                    },
                })),
            ),
        };
        let request = ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: access_id,
            data,
        };
        zelo_platform::PlatformApp::on_access_action(self, request)
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let chord = KeyChord::with_modifiers(key, modifiers);
        let _ = self.handle_key(chord, true);
        let _ = self.handle_key(chord, false);
    }

    fn text(&mut self, text: &str) {
        let _ = self.send(AppEvent::Text(text.to_owned()));
    }

    fn resize(&mut self, size: Size, scale_factor: f32) {
        self.set_viewport(size, scale_factor);
        let _ = self.send(AppEvent::Resized { size, scale_factor });
    }

    /// Registers the bundled font on the backend before the first frame.
    fn register_bundled_font(&mut self) {
        self.use_bundled_font();
    }

    fn last_error(&self) -> Option<&str> {
        self.last_error()
    }

    fn diagnostics(&self) -> &[zelo_core::Diagnostic] {
        self.diagnostics()
    }

    fn last_dirty(&self) -> &[zelo_core::Rect] {
        self.last_dirty().as_slice()
    }

    fn access_summary(&self) -> Option<zelo_paint::access::AccessSummary> {
        use zelo_platform::PlatformApp as _;
        let scale = self.scale_factor();
        self.access_tree(scale)
            .map(|update| zelo_paint::access::summarize(&update))
    }

    /// Applies the requested device-pixel ratio before the first headless frame.
    fn set_scale_factor(&mut self, scale_factor: f32) {
        self.set_viewport(self.viewport(), scale_factor);
    }

    fn frame(&mut self) -> bool {
        let viewport = self.viewport();
        let scale = self.scale_factor();
        let width = (viewport.width * scale).round().max(1.0) as u32;
        let height = (viewport.height * scale).round().max(1.0) as u32;
        // Headless frames run on a fixed virtual clock, so a scripted run is
        // byte-for-byte reproducible instead of depending on wall time.
        Runtime::frame_with_dt(self, width, height, RESUME_DT);
        // V05: headless frames have no physical presenter; the rendered
        // pixels are the presented surface, so confirm the transaction.
        self.mark_frame_presented();
        // R12/F06: the frame painted when the runtime says something must
        // be presented — a background-only full repaint leaves the dirty
        // list empty — or while a failed layout or render still requests
        // its bounded retry, so the harness never settles mid-recovery.
        self.last_present() != PresentScope::None || self.recovery_pending()
    }

    fn recovery_pending(&self) -> bool {
        self.layout_retry_pending() || self.render_retry_pending()
    }

    fn terminal_frame_error(&self) -> Option<String> {
        self.terminal_frame_failure()
    }

    fn arena(&self) -> &Arena {
        Runtime::arena(self)
    }

    fn surface(&self) -> &SurfaceBuffer {
        self.renderer().surface()
    }

    fn settle(&mut self) {
        self.clear_dirty();
    }
}

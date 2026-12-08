//! Top-layer overlay stack with click-outside dismissal and keyboard focus trapping.

use zelo_core::{
    Arena, NodeId, PhaseError, Point, focus_next, hit_test, next_focusable, set_focus,
};

use crate::El;

/// What kind of overlay is on the top layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayKind {
    Dialog,
    Menu,
    Toast,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OverlayState {
    kind: OverlayKind,
    dismiss_on_click_outside: bool,
    trap_focus: bool,
    dismiss_on_escape: bool,
    node: Option<NodeId>,
}

/// Stack of top-layer overlays (dialogs, menus, toasts) painted above the base tree.
///
/// Overlays mount as out-of-flow children appended after the base tree, so they
/// paint last and win hit-testing without disturbing the layout of the page.
#[derive(Debug, Default)]
pub struct OverlayHost {
    stack: Vec<OverlayState>,
}

impl OverlayHost {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Pushes a modal dialog that traps focus and closes on click-outside/Escape.
    pub fn open_dialog(&mut self) {
        self.push(OverlayKind::Dialog, true, true, true);
    }

    /// Pushes a menu/dropdown that dismisses on click-outside and Escape.
    pub fn open_menu(&mut self) {
        self.push(OverlayKind::Menu, true, false, true);
    }

    /// Pushes a non-interactive toast that stays until dismissed by the app.
    pub fn open_toast(&mut self) {
        self.push(OverlayKind::Toast, false, false, false);
    }

    fn push(&mut self, kind: OverlayKind, outside: bool, trap: bool, escape: bool) {
        self.stack.push(OverlayState {
            kind,
            dismiss_on_click_outside: outside,
            trap_focus: trap,
            dismiss_on_escape: escape,
            node: None,
        });
    }

    /// Closes the top overlay, returning `true` if one was open.
    pub fn close_top(&mut self) -> bool {
        self.stack.pop().is_some()
    }

    /// Closes every overlay.
    pub fn close_all(&mut self) {
        self.stack.clear();
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        !self.stack.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.stack.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    #[must_use]
    pub fn top_kind(&self) -> Option<OverlayKind> {
        self.stack.last().map(|state| state.kind)
    }

    /// True when the top overlay is a modal focusing scope.
    #[must_use]
    pub fn traps_focus(&self) -> bool {
        self.stack.last().is_some_and(|state| state.trap_focus)
    }

    /// Closes the top overlay on `Escape`, returning `true` if it closed.
    pub fn handle_escape(&mut self) -> bool {
        if self
            .stack
            .last()
            .is_some_and(|state| state.dismiss_on_escape)
        {
            return self.stack.pop().is_some();
        }
        false
    }

    /// Node id of the top overlay after mounting.
    #[must_use]
    pub fn top_node(&self) -> Option<NodeId> {
        self.stack.last().and_then(|state| state.node)
    }

    /// Mounts every open overlay as a top-layer child of `root`.
    ///
    /// The builder returns the overlay's content element; it must be an overlay
    /// layer (full-bleed absolute), so the base layout is unaffected.
    pub fn mount_into(
        &mut self,
        arena: &mut Arena,
        root: NodeId,
        mut build: impl FnMut(OverlayKind) -> Option<El>,
    ) -> Result<usize, PhaseError> {
        let mut mounted = 0usize;
        for state in &mut self.stack {
            state.node = None;
            let Some(content) = build(state.kind) else {
                continue;
            };
            let id = content.overlay().mount(arena)?;
            arena.append_child(root, id)?;
            state.node = Some(id);
            mounted += 1;
        }
        Ok(mounted)
    }

    /// True when a pointer press at `point` landed outside the top dismissible overlay.
    #[must_use]
    pub fn should_dismiss_at(&self, arena: &Arena, point: Point) -> bool {
        let Some(state) = self.stack.last() else {
            return false;
        };
        if !state.dismiss_on_click_outside {
            return false;
        }
        let Some(node) = state.node else {
            return false;
        };
        // A press on the scrim (the layer itself, not its content) counts as
        // outside, and the scrim absorbs it so clicks never leak to the page.
        match hit_test(arena, node, point) {
            None => true,
            Some(hit) => hit == node,
        }
    }

    /// Advances focus inside the top overlay, wrapping within its own subtree.
    pub fn focus_next_in_overlay(
        &self,
        arena: &mut Arena,
        current: Option<NodeId>,
    ) -> Result<Option<NodeId>, PhaseError> {
        let Some(state) = self.stack.last() else {
            return Ok(None);
        };
        let Some(node) = state.node else {
            return Ok(None);
        };
        if !state.trap_focus {
            return Ok(next_focusable(arena, node, current));
        }
        let next = focus_next(arena, node, current)?;
        if next.is_some() {
            return Ok(next);
        }
        set_focus(arena, None)?;
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::col;
    use zelo_core::{FramePhase, LayoutStyle, Node, Size, compute_layout};

    fn page() -> Result<(Arena, NodeId, NodeId), PhaseError> {
        let mut arena = Arena::new();
        let root = col()
            .w(400.0)
            .h(300.0)
            .bg(zelo_core::Color::WHITE)
            .mount(&mut arena)?;
        let button = Node {
            layout: LayoutStyle {
                width: Some(120.0),
                height: Some(32.0),
                ..LayoutStyle::default()
            },
            focusable: true,
            ..Node::default()
        };
        let button = arena.insert(button)?;
        arena.append_child(root, button)?;
        Ok((arena, root, button))
    }

    #[test]
    fn dialog_traps_focus_and_dismisses_outside() -> Result<(), PhaseError> {
        let (mut arena, root, button) = page()?;
        let mut overlays = OverlayHost::new();
        overlays.open_dialog();
        assert!(overlays.traps_focus());

        let mounted = overlays.mount_into(&mut arena, root, |kind| {
            assert_eq!(kind, OverlayKind::Dialog);
            Some(
                col().overlay().center().child(
                    col()
                        .bg(zelo_core::Color::WHITE)
                        .w(200.0)
                        .h(120.0)
                        .child(crate::button("OK")),
                ),
            )
        })?;
        assert_eq!(mounted, 1);
        let overlay = overlays.top_node();
        assert!(overlay.is_some());

        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(400.0, 300.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;
        arena.transition_phase(FramePhase::InputMutation)?;

        // The dialog covers the centre; the page button is still below it in z-order.
        assert!(!overlays.should_dismiss_at(&arena, Point::new(200.0, 150.0)));
        assert!(overlays.should_dismiss_at(&arena, Point::new(5.0, 5.0)));

        // Focus traversal stays inside the overlay subtree.
        let next = overlays.focus_next_in_overlay(&mut arena, None)?;
        assert!(next.is_some());
        assert_ne!(next, Some(button));

        assert!(overlays.handle_escape());
        assert!(!overlays.is_open());
        Ok(())
    }

    #[test]
    fn toasts_ignore_outside_clicks_and_escape() {
        let mut overlays = OverlayHost::new();
        overlays.open_toast();
        assert_eq!(overlays.top_kind(), Some(OverlayKind::Toast));
        assert!(!overlays.handle_escape());
        overlays.open_menu();
        assert_eq!(overlays.top_kind(), Some(OverlayKind::Menu));
        assert!(overlays.handle_escape());
        assert_eq!(overlays.top_kind(), Some(OverlayKind::Toast));
        assert!(overlays.close_top());
        assert!(overlays.is_empty());
    }
}

//! Top-layer overlay stack with click-outside dismissal and keyboard focus trapping.

use zelo_core::{
    Arena, NodeId, NodeKey, PhaseError, Point, can_hold_focus, focus_next, hit_test,
    next_focusable, set_focus,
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
    /// Control that opened this layer; focus returns here when it closes.
    trigger: Option<NodeKey>,
}

/// Stack of top-layer overlays (dialogs, menus, toasts) painted above the base tree.
///
/// Overlays mount as out-of-flow children appended after the base tree, so they
/// paint last and win hit-testing without disturbing the layout of the page.
#[derive(Debug, Default)]
pub struct OverlayHost {
    stack: Vec<OverlayState>,
    /// Trigger of the most recently closed overlay, for focus restoration.
    last_closed: Option<NodeKey>,
}

impl OverlayHost {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Pushes a modal dialog that traps focus and closes on click-outside/Escape.
    pub fn open_dialog(&mut self) {
        self.push(OverlayKind::Dialog, true, true, true, None);
    }

    /// Pushes a dialog that returns focus to `trigger` when it closes.
    pub fn open_dialog_for(&mut self, trigger: NodeKey) {
        self.push(OverlayKind::Dialog, true, true, true, Some(trigger));
    }

    /// Pushes a menu/dropdown that dismisses on click-outside and Escape.
    pub fn open_menu(&mut self) {
        self.push(OverlayKind::Menu, true, false, true, None);
    }

    /// Pushes a menu that returns focus to `trigger` when it closes.
    pub fn open_menu_for(&mut self, trigger: NodeKey) {
        self.push(OverlayKind::Menu, true, false, true, Some(trigger));
    }

    /// Pushes a non-interactive toast that stays until dismissed by the app.
    pub fn open_toast(&mut self) {
        self.push(OverlayKind::Toast, false, false, false, None);
    }

    fn push(
        &mut self,
        kind: OverlayKind,
        outside: bool,
        trap: bool,
        escape: bool,
        trigger: Option<NodeKey>,
    ) {
        // A rebuild loop opening overlays must not grow the stack without bound.
        if self.stack.len() >= 32 {
            return;
        }
        self.stack.push(OverlayState {
            kind,
            dismiss_on_click_outside: outside,
            trap_focus: trap,
            dismiss_on_escape: escape,
            node: None,
            trigger,
        });
    }

    /// Closes the top overlay, returning `true` if one was open.
    pub fn close_top(&mut self) -> bool {
        let closed = self.stack.pop();
        self.last_closed = closed.as_ref().and_then(|state| state.trigger);
        closed.is_some()
    }

    /// Closes the top overlay and restores focus to the control that opened it.
    pub fn close_top_restoring(&mut self, arena: &mut Arena) -> bool {
        let closed = self.close_top();
        if closed {
            let _ = restore_trigger_focus(arena, self.last_closed);
            self.last_closed = None;
        }
        closed
    }

    /// Closes every overlay.
    pub fn close_all(&mut self) {
        self.stack.clear();
        self.last_closed = None;
    }

    /// Restores focus to the trigger of the top overlay, if it has one.
    pub fn restore_focus(&self, arena: &mut Arena) -> bool {
        self.stack
            .last()
            .and_then(|state| state.trigger)
            .is_some_and(|key| restore_trigger_focus(arena, Some(key)))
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
            let closed = self.stack.pop();
            self.last_closed = closed.as_ref().and_then(|state| state.trigger);
            return closed.is_some();
        }
        false
    }

    /// Escape that also returns focus to the overlay's trigger.
    pub fn handle_escape_restoring(&mut self, arena: &mut Arena) -> bool {
        let closed = self.handle_escape();
        if closed {
            let _ = restore_trigger_focus(arena, self.last_closed);
            self.last_closed = None;
        }
        closed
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
            let next = next_focusable(arena, node, current);
            if next.is_some() {
                set_focus(arena, next)?;
            }
            return Ok(next);
        }
        let next = focus_next(arena, node, current)?;
        if next.is_some() {
            return Ok(next);
        }
        set_focus(arena, None)?;
        Ok(None)
    }
}

/// Focuses the still-mounted control carrying `key`, if any.
fn restore_trigger_focus(arena: &mut Arena, key: Option<NodeKey>) -> bool {
    let Some(key) = key else {
        return false;
    };
    // An ancestor can be hidden or disabled even when the trigger's own
    // flags look fine; `set_focus` would then clear all focus while the
    // caller reports success. Filter with the same ancestor-aware gate.
    let target = arena
        .iter()
        .find(|(id, node)| node.key == Some(key) && can_hold_focus(arena, *id))
        .map(|(id, _)| id);
    target.is_some() && set_focus(arena, target).is_ok()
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
    fn closing_an_overlay_restores_focus_to_its_trigger() -> Result<(), PhaseError> {
        use zelo_core::NodeKey;

        let (mut arena, root, button) = page()?;
        let key = NodeKey::of("open-overlay");
        if let Some(node) = arena.get_mut(button)? {
            node.key = Some(key);
        }
        set_focus(&mut arena, Some(button))?;

        let mut overlays = OverlayHost::new();
        overlays.open_dialog_for(key);
        let mounted = overlays.mount_into(&mut arena, root, |_| {
            Some(col().overlay().child(crate::button("OK")))
        })?;
        assert_eq!(mounted, 1);

        // Focus moves into the modal and is lost when it closes; the host puts
        // it back on the exact control that opened the layer.
        set_focus(&mut arena, None)?;
        assert!(overlays.close_top_restoring(&mut arena));
        assert_eq!(arena.focused(), Some(button));
        Ok(())
    }

    #[test]
    fn escape_and_restore_focus_paths_return_focus_to_the_trigger() -> Result<(), PhaseError> {
        use zelo_core::NodeKey;

        let (mut arena, root, button) = page()?;
        let key = NodeKey::of("open-menu");
        if let Some(node) = arena.get_mut(button)? {
            node.key = Some(key);
        }

        // Escape variant: restores exactly like close_top_restoring.
        let mut overlays = OverlayHost::new();
        overlays.open_menu_for(key);
        overlays.mount_into(&mut arena, root, |_| {
            Some(col().overlay().child(crate::button("Act")))
        })?;
        set_focus(&mut arena, None)?;
        assert!(overlays.handle_escape_restoring(&mut arena));
        assert_eq!(arena.focused(), Some(button));

        // restore_focus on the still-open top overlay.
        set_focus(&mut arena, None)?;
        overlays.open_menu_for(key);
        assert!(overlays.restore_focus(&mut arena));
        assert_eq!(arena.focused(), Some(button));

        // A trigger that no longer resolves leaves focus untouched (false).
        set_focus(&mut arena, None)?;
        overlays.close_all();
        let mut orphaned = OverlayHost::new();
        orphaned.open_menu_for(NodeKey::of("gone"));
        assert!(!orphaned.restore_focus(&mut arena));
        assert_eq!(arena.focused(), None);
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

    #[test]
    fn a_non_trapping_overlay_advances_real_focus() -> Result<(), PhaseError> {
        let (mut arena, root, _) = page()?;
        let mut overlays = OverlayHost::new();
        overlays.open_menu_for(NodeKey::of("menu"));
        overlays.mount_into(&mut arena, root, |kind| {
            assert_eq!(kind, OverlayKind::Menu);
            Some(col().overlay().child(crate::button("Action")))
        })?;
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(400.0, 300.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;
        arena.transition_phase(FramePhase::InputMutation)?;

        let next = overlays.focus_next_in_overlay(&mut arena, None)?;
        assert!(next.is_some(), "a menu has a focusable action");
        assert_eq!(
            arena.focused(),
            next,
            "the returned node actually holds focus"
        );
        Ok(())
    }

    #[test]
    fn restoring_an_inert_trigger_keeps_the_current_focus() -> Result<(), PhaseError> {
        let (mut arena, root, trigger) = page()?;
        let key = NodeKey::of("trigger");
        if let Some(node) = arena.get_mut(trigger)? {
            node.key = Some(key);
        }
        let other = arena.insert(Node {
            focusable: true,
            label: Some("other".to_owned()),
            ..Node::default()
        })?;
        arena.append_child(root, other)?;
        let wrapper = arena.insert(Node::default())?;
        arena.append_child(root, wrapper)?;
        arena.append_child(wrapper, trigger)?;
        set_focus(&mut arena, Some(other))?;

        if let Some(node) = arena.get_mut(wrapper)? {
            node.disabled = true;
        }
        assert!(
            !restore_trigger_focus(&mut arena, Some(key)),
            "a disabled ancestor makes the trigger inert"
        );
        assert_eq!(arena.focused(), Some(other), "existing focus is untouched");
        Ok(())
    }
}

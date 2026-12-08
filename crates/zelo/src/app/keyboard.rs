//! Keyboard navigation and the one activation path shared by every input source.
//!
//! `Tab` and `Shift+Tab` traverse focus in the runtime instead of in every app,
//! trapping it inside an open [`SemanticRole::Dialog`] and skipping invisible or
//! disabled nodes. `Enter` and `Space` on the focused control resolve to the
//! same activation the pointer and assistive technology use.
//!
//! [`SemanticRole::Dialog`]: zelo_core::SemanticRole::Dialog

use zelo_core::{
    Arena, DirtyFlags, Key, KeyChord, NodeId, Overflow, Position, SemanticRole, focus_next,
    focus_prev,
};

use super::{App, AppEvent, Runtime, Update};
use zelo_cpu::RenderBackend;

/// Scope that traps `Tab`: the first visible dialog, else the view root.
///
/// While a modal is open the pointer cannot reach the page behind it, so the
/// keyboard must not tab into it either.
#[must_use]
pub(super) fn focus_scope(arena: &Arena) -> Option<NodeId> {
    let dialog = arena
        .iter()
        .find(|(_, node)| node.visible && node.role == SemanticRole::Dialog)
        .map(|(id, _)| id);
    dialog.or_else(|| arena.root())
}

/// Moves focus by one Tab stop inside the trapping scope.
///
/// Returns `true` when focus actually moved, so the runtime rebuilds and
/// repaints exactly when a focus ring has to move.
pub(super) fn traverse(arena: &mut Arena, reverse: bool) -> bool {
    let Some(scope) = focus_scope(arena) else {
        return false;
    };
    let current = arena.focused();
    let moved = if reverse {
        focus_prev(arena, scope, current)
    } else {
        focus_next(arena, scope, current)
    };
    matches!(moved, Ok(Some(_)))
}

/// Node that `chord` activates, when it is an activation key.
///
/// Enter and Space activate the focused control; a text field keeps them for
/// typing, so a textarea never loses a newline or a space to activation.
#[must_use]
pub(super) fn activation_target(arena: &Arena, chord: KeyChord) -> Option<NodeId> {
    if !matches!(chord.key, Key::Enter | Key::Space) || chord.modifiers.any() {
        return None;
    }
    let focused = arena.focused()?;
    let node = arena.get(focused)?;
    (node.visible && !node.disabled && node.role != SemanticRole::TextInput).then_some(focused)
}

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Handles a key press or release, including keymap, focus traversal, and activation.
    ///
    /// App-bound keymap chords run first so shortcuts like `Ctrl+Tab` always
    /// reach the app; plain `Tab`/`Shift+Tab` traverse focus, and `Enter`/`Space`
    /// run the same activation path as pointer clicks and assistive technology.
    pub(crate) fn handle_key(&mut self, chord: KeyChord, pressed: bool) -> bool {
        if !pressed {
            let update = self.dispatch(AppEvent::KeyUp { key: chord });
            return self.apply(update);
        }
        let focus = self.arena.focused();
        if !self.keymap.is_empty()
            && let Some(action) = self.keymap.resolve(&self.arena, focus, chord)
        {
            let update = self.dispatch_action(action);
            return self.apply(update);
        }
        if chord.key == Key::Tab
            && !chord.modifiers.ctrl
            && !chord.modifiers.alt
            && !chord.modifiers.meta
        {
            return self.traverse_focus(chord.modifiers.shift);
        }
        if let Some(target) = activation_target(&self.arena, chord) {
            return self.activate_node(target);
        }
        let update = self.dispatch(AppEvent::KeyDown { key: chord });
        self.apply(update)
    }

    /// Moves focus by one Tab stop, trapping it inside an open dialog.
    fn traverse_focus(&mut self, reverse: bool) -> bool {
        let moved = traverse(&mut self.arena, reverse);
        if moved {
            self.needs_rebuild = true;
            self.needs_redraw = true;
            self.scroll_focused_into_view();
        }
        moved
    }

    /// Keeps the newly focused control inside every clipping ancestor.
    ///
    /// Focus traversal owns this adjustment so a view never hand-computes how
    /// far a scroll layer must shift to reveal the focused row.
    fn scroll_focused_into_view(&mut self) {
        let Some(focused) = self.arena.focused() else {
            return;
        };
        let Some(bounds) = self.arena.get(focused).map(|node| node.bounds) else {
            return;
        };
        let mut ancestors = Vec::new();
        let mut cursor = self.arena.get(focused).and_then(|node| node.parent);
        while let Some(id) = cursor {
            ancestors.push(id);
            cursor = self.arena.get(id).and_then(|node| node.parent);
        }
        for id in ancestors {
            let Some(node) = self.arena.get(id) else {
                continue;
            };
            if node.bounds.is_empty()
                || !matches!(
                    node.layout.overflow,
                    Overflow::Hidden | Overflow::Clip | Overflow::Scroll
                )
            {
                continue;
            }
            let clip = node.bounds;
            let shift = if bounds.y < clip.y {
                clip.y - bounds.y
            } else if bounds.bottom() > clip.bottom() {
                clip.bottom() - bounds.bottom()
            } else {
                0.0
            };
            if shift == 0.0 {
                continue;
            }
            let children = node.children.clone();
            for child in children {
                let Some(layer) = self.arena.get(child) else {
                    continue;
                };
                if layer.layout.position != Position::Absolute {
                    continue;
                }
                let top = layer.layout.inset.top.unwrap_or(0.0) + shift;
                if let Ok(Some(layer)) = self.arena.get_mut(child) {
                    layer.layout.inset.top = Some(top);
                }
                let _ = self
                    .arena
                    .mark_dirty(child, DirtyFlags::LAYOUT.union(DirtyFlags::PAINT));
                break;
            }
        }
    }

    /// Moves focus to `node` when assistive technology requests `Action::Focus`.
    pub(crate) fn focus_access_node(&mut self, node: NodeId) -> bool {
        let Some(target) = self.arena.get(node) else {
            return false;
        };
        if !target.visible || !target.focusable || target.disabled {
            return false;
        }
        if self.arena.focused() == Some(node) {
            return false;
        }
        let focused = zelo_core::set_focus(&mut self.arena, Some(node));
        if self.note("set_focus", focused).is_none() {
            return false;
        }
        self.needs_rebuild = true;
        self.needs_redraw = true;
        true
    }

    /// Runs the one activation path shared by pointer clicks, `Enter`/`Space`, and AccessKit.
    ///
    /// A disabled, invisible, or unkeyed node is never activated, so a screen
    /// reader and the keyboard both leave an inert control alone.
    pub(crate) fn activate_node(&mut self, node: NodeId) -> bool {
        let Some(target) = self.arena.get(node) else {
            return false;
        };
        if target.disabled || !target.visible {
            return false;
        }
        let Some(key) = target.key else {
            return false;
        };
        self.activate_with_action(node, key, target.label.clone())
    }

    /// Runs the activation path, then routes a declarative [`ActionId`] if set.
    ///
    /// Both paths stay available: `AppEvent::Activate` carries the identity of
    /// what was pressed, while `.action(id)` delivers the typed command to the
    /// same `App::on_action` the keymap uses.
    pub(crate) fn activate_with_action(
        &mut self,
        node: NodeId,
        key: zelo_core::NodeKey,
        label: Option<String>,
    ) -> bool {
        let action = self.arena.get(node).and_then(|target| target.action);
        let mut update = self.dispatch(AppEvent::Activate { node, key, label });
        if let Some(action) = action
            && self.dispatch_action(action) == Update::Rebuild
        {
            update = Update::Rebuild;
        }
        self.apply(update)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_core::{FramePhase, LayoutStyle, Node, Size, compute_layout};

    /// Column of controls: an enabled button, a disabled button, and an input.
    fn column() -> Result<(Arena, NodeId, Vec<NodeId>), zelo_core::PhaseError> {
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            layout: LayoutStyle {
                height: Some(200.0),
                width: Some(200.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let mut controls = Vec::new();
        for (index, role, disabled) in [
            (0, SemanticRole::Button, false),
            (1, SemanticRole::Button, true),
            (2, SemanticRole::TextInput, false),
        ] {
            let node = arena.insert(Node {
                role,
                focusable: true,
                disabled,
                label: Some(format!("Control {index}")),
                layout: LayoutStyle {
                    height: Some(30.0),
                    ..LayoutStyle::default()
                },
                ..Node::default()
            })?;
            arena.append_child(root, node)?;
            controls.push(node);
        }
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(200.0, 200.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;
        arena.transition_phase(FramePhase::InputMutation)?;
        Ok((arena, root, controls))
    }

    /// Page controls plus a modal dialog holding its own buttons, laid out.
    fn page_with_dialog() -> Result<(Arena, Vec<NodeId>, Vec<NodeId>), zelo_core::PhaseError> {
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            layout: LayoutStyle {
                height: Some(400.0),
                width: Some(300.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let mut page = Vec::new();
        for label in ["Light", "Containers"] {
            let node = arena.insert(Node {
                role: SemanticRole::Button,
                focusable: true,
                label: Some(label.to_owned()),
                layout: LayoutStyle {
                    height: Some(30.0),
                    ..LayoutStyle::default()
                },
                ..Node::default()
            })?;
            arena.append_child(root, node)?;
            page.push(node);
        }
        let dialog = arena.insert(Node {
            role: SemanticRole::Dialog,
            label: Some("Delete everything?".to_owned()),
            layout: LayoutStyle {
                height: Some(150.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        arena.append_child(root, dialog)?;
        let mut modal = Vec::new();
        for label in ["Close", "Confirm"] {
            let node = arena.insert(Node {
                role: SemanticRole::Button,
                focusable: true,
                label: Some(label.to_owned()),
                layout: LayoutStyle {
                    height: Some(30.0),
                    ..LayoutStyle::default()
                },
                ..Node::default()
            })?;
            arena.append_child(dialog, node)?;
            modal.push(node);
        }

        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(300.0, 400.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;
        arena.transition_phase(FramePhase::InputMutation)?;
        Ok((arena, page, modal))
    }

    #[test]
    fn tab_traps_focus_inside_an_open_dialog() -> Result<(), zelo_core::PhaseError> {
        let (mut page_only, root, controls) = column()?;
        assert_eq!(focus_scope(&page_only), Some(root));
        assert!(traverse(&mut page_only, false));
        assert_eq!(page_only.focused(), Some(controls[0]));
        assert!(traverse(&mut page_only, true));
        assert_eq!(
            page_only.focused(),
            Some(controls[2]),
            "reverse traversal wraps to the last enabled stop"
        );

        // With a modal open, every Tab stop stays inside it.
        let (mut arena, page, modal) = page_with_dialog()?;
        let scope = focus_scope(&arena);
        assert_eq!(
            scope.and_then(|scope| arena.get(scope).map(|node| node.label.clone())),
            Some(Some("Delete everything?".to_owned()))
        );
        for _ in 0..5 {
            assert!(traverse(&mut arena, false));
            let focused = arena.focused();
            assert!(
                !focused.is_some_and(|focused| page.contains(&focused)),
                "focus never leaves the modal"
            );
        }
        assert_eq!(arena.focused(), Some(modal[0]), "focus wraps inside it");
        Ok(())
    }

    #[test]
    fn enter_and_space_activate_only_an_enabled_control() -> Result<(), zelo_core::PhaseError> {
        let (mut arena, _, controls) = column()?;
        let (button, disabled, input) = (controls[0], controls[1], controls[2]);

        zelo_core::set_focus(&mut arena, Some(button))?;
        assert_eq!(
            activation_target(&arena, KeyChord::new(Key::Enter)),
            Some(button)
        );
        assert_eq!(
            activation_target(&arena, KeyChord::new(Key::Space)),
            Some(button)
        );
        assert_eq!(
            activation_target(&arena, KeyChord::primary(Key::Enter)),
            None,
            "a modified key belongs to the keymap"
        );
        assert_eq!(activation_target(&arena, KeyChord::new(Key::Tab)), None);

        // A text field keeps Enter and Space for typing.
        zelo_core::set_focus(&mut arena, Some(input))?;
        assert_eq!(activation_target(&arena, KeyChord::new(Key::Space)), None);
        assert_eq!(activation_target(&arena, KeyChord::new(Key::Enter)), None);

        // A disabled control can never take focus, let alone activation.
        zelo_core::set_focus(&mut arena, Some(disabled))?;
        assert_eq!(arena.focused(), None);
        assert_eq!(activation_target(&arena, KeyChord::new(Key::Enter)), None);
        Ok(())
    }
}

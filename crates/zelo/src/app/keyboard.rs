//! Keyboard navigation and the one activation path shared by every input source.
//!
//! `Tab` and `Shift+Tab` traverse focus in the runtime instead of in every app,
//! trapping it inside an open [`SemanticRole::Dialog`] and skipping invisible or
//! disabled nodes. `Enter` and `Space` on the focused control resolve to the
//! same activation the pointer and assistive technology use.
//!
//! [`SemanticRole::Dialog`]: zelo_core::SemanticRole::Dialog

use zelo_core::{Arena, Key, KeyChord, NodeId, SemanticRole};

mod roving;

use roving::dismiss_scope;
#[cfg(test)]
use roving::focus_scope;

use super::{App, AppEvent, Runtime};
use zelo_cpu::RenderBackend;

/// Moves focus by one Tab stop inside the trapping scope.
///
/// Returns `true` when focus actually moved, so the runtime rebuilds and
/// repaints exactly when a focus ring has to move.
#[cfg(test)]
pub(super) fn traverse(arena: &mut Arena, reverse: bool) -> bool {
    let Some(scope) = focus_scope(arena) else {
        return false;
    };
    let stops = roving::collect_tab_stops(arena, scope);
    if stops.is_empty() {
        return false;
    }
    let current = arena.focused();
    let pos = current.and_then(|cur| stops.iter().position(|id| *id == cur));
    let next = match pos {
        Some(index) => {
            if reverse {
                stops[(index + stops.len() - 1) % stops.len()]
            } else {
                stops[(index + 1) % stops.len()]
            }
        }
        None => {
            if reverse {
                *stops.last().unwrap_or(&scope)
            } else {
                stops[0]
            }
        }
    };
    if Some(next) == current {
        return matches!(zelo_core::set_focus(arena, Some(next)), Ok(()));
    }
    matches!(zelo_core::set_focus(arena, Some(next)), Ok(()))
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

/// Node + relative step `chord` requests, when it is an arrow/page/home/end
/// key on a focused `Slider`/`Tab` control. Directions: arrows `±1`
/// (right/up increase), PageDown/PageUp `±10`, End/Home `i32::MAX`/`MIN`.
#[must_use]
pub(super) fn step_target(arena: &Arena, chord: KeyChord) -> Option<(NodeId, i32)> {
    if chord.modifiers.ctrl || chord.modifiers.alt || chord.modifiers.meta {
        return None;
    }
    let direction = match chord.key {
        Key::ArrowRight | Key::ArrowUp => 1,
        Key::ArrowLeft | Key::ArrowDown => -1,
        Key::PageDown => 10,
        Key::PageUp => -10,
        Key::End => i32::MAX,
        Key::Home => i32::MIN,
        _ => return None,
    };
    let focused = arena.focused()?;
    let node = arena.get(focused)?;
    let operable = node.visible
        && !node.disabled
        && matches!(node.role, SemanticRole::Slider | SemanticRole::Tab);
    operable.then_some((focused, direction))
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
        if chord.key == Key::Escape
            && !chord.modifiers.ctrl
            && !chord.modifiers.alt
            && !chord.modifiers.meta
            && let Some((scope, key)) = dismiss_scope(&self.arena)
        {
            let update = self.dispatch(AppEvent::Dismiss { node: scope, key });
            return self.apply(update);
        }
        if let Some(handled) = self.handle_roving(chord) {
            return handled;
        }
        if let Some(target) = activation_target(&self.arena, chord) {
            return self.activate_node(target);
        }
        if let Some((target, direction)) = step_target(&self.arena, chord) {
            let (key, label) = self
                .arena
                .get(target)
                .map_or((None, None), |node| (node.key, node.label.clone()));
            let update = self.dispatch(AppEvent::Step {
                node: target,
                key,
                label,
                direction,
            });
            return self.apply(update);
        }
        let update = self.dispatch(AppEvent::KeyDown { key: chord });
        self.apply(update)
    }

    /// Handles a held-key repeat (T22c): keymap chords, Tab traversal,
    /// and range stepping repeat; Enter/Space activation never does.
    pub(crate) fn handle_key_repeat(&mut self, chord: KeyChord) -> bool {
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
        if let Some(handled) = self.handle_roving(chord) {
            return handled;
        }
        if let Some((target, direction)) = step_target(&self.arena, chord) {
            let (key, label) = self
                .arena
                .get(target)
                .map_or((None, None), |node| (node.key, node.label.clone()));
            let update = self.dispatch(AppEvent::Step {
                node: target,
                key,
                label,
                direction,
            });
            return self.apply(update);
        }
        let update = self.dispatch(AppEvent::KeyRepeat { key: chord });
        self.apply(update)
    }

    /// Moves focus by one Tab stop, trapping it inside an open dialog.
    fn traverse_focus(&mut self, reverse: bool) -> bool {
        self.traverse_roving(reverse)
    }

    /// Steps a range control for AccessKit Increment/Decrement (T24b):
    /// the same `AppEvent::Step` the keyboard produces.
    pub(crate) fn step_access_node(&mut self, node: NodeId, direction: i32) -> bool {
        let Some((key, label, operable)) = self.arena.get(node).map(|target| {
            (
                target.key,
                target.label.clone(),
                target.visible && !target.disabled,
            )
        }) else {
            return false;
        };
        if !operable {
            return false;
        }
        let update = self.dispatch(AppEvent::Step {
            node,
            key,
            label,
            direction,
        });
        self.apply(update)
    }

    /// Expand/Collapse for AccessKit (T24c): activates the node only
    /// when the requested state differs from the current one, so an
    /// Expand on an expanded node is a no-op.
    pub(crate) fn expand_access_node(&mut self, node: NodeId, expand: bool) -> bool {
        let differs = self
            .arena
            .get(node)
            .is_some_and(|target| target.expanded == Some(!expand));
        if differs {
            self.activate_node(node)
        } else {
            false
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
    /// Exactly one reducer runs per activation: a node declaring `.action(..)`
    /// routes to `App::on_action` only; any other keyed node raises
    /// `AppEvent::Activate`. A disabled or invisible node never activates.
    pub(crate) fn activate_node(&mut self, node: NodeId) -> bool {
        let Some(target) = self.arena.get(node) else {
            return false;
        };
        if target.disabled || !target.visible {
            return false;
        }
        let action = target.action;
        let key = target.key;
        let label = target.label.clone();
        match (action, key) {
            (Some(action), _) => {
                let update = self.dispatch_action(action);
                self.apply(update)
            }
            (None, Some(key)) => {
                let update = self.dispatch(AppEvent::Activate { node, key, label });
                self.apply(update)
            }
            (None, None) => false,
        }
    }

    /// Pointer-release activation with the same one-reducer rule as
    /// [`Self::activate_node`]: typed action if declared, else `Activate`.
    pub(crate) fn activate_with_action(
        &mut self,
        node: NodeId,
        key: zelo_core::NodeKey,
        label: Option<String>,
    ) -> bool {
        match self.arena.get(node).and_then(|target| target.action) {
            Some(action) => {
                let update = self.dispatch_action(action);
                self.apply(update)
            }
            None => {
                let update = self.dispatch(AppEvent::Activate { node, key, label });
                self.apply(update)
            }
        }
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

    #[test]
    fn arrow_keys_step_only_focused_range_and_selection_controls()
    -> Result<(), zelo_core::PhaseError> {
        let mut arena = Arena::new();
        let slider = arena.insert(zelo_core::Node {
            role: SemanticRole::Slider,
            focusable: true,
            ..zelo_core::Node::default()
        })?;
        let button = arena.insert(zelo_core::Node {
            role: SemanticRole::Button,
            focusable: true,
            ..zelo_core::Node::default()
        })?;
        zelo_core::set_focus(&mut arena, Some(slider))?;
        assert_eq!(
            step_target(&arena, KeyChord::new(Key::ArrowRight)),
            Some((slider, 1))
        );
        assert_eq!(
            step_target(&arena, KeyChord::new(Key::ArrowDown)),
            Some((slider, -1))
        );
        assert_eq!(
            step_target(&arena, KeyChord::new(Key::PageDown)),
            Some((slider, 10))
        );
        assert_eq!(
            step_target(&arena, KeyChord::new(Key::End)),
            Some((slider, i32::MAX))
        );
        assert_eq!(
            step_target(&arena, KeyChord::new(Key::Home)),
            Some((slider, i32::MIN))
        );
        assert_eq!(
            step_target(&arena, KeyChord::primary(Key::ArrowRight)),
            None,
            "modified arrows belong to the keymap"
        );

        // A focused plain button keeps its arrows for the app.
        zelo_core::set_focus(&mut arena, Some(button))?;
        assert_eq!(step_target(&arena, KeyChord::new(Key::ArrowRight)), None);
        Ok(())
    }
}

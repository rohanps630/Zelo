//! Keyboard navigation and the one activation path shared by every input source.
//!
//! `Tab` and `Shift+Tab` traverse focus in the runtime instead of in every app,
//! trapping it inside an open [`SemanticRole::Dialog`] and skipping invisible or
//! disabled nodes. `Enter` and `Space` on the focused control resolve to the
//! same activation the pointer and assistive technology use.
//!
//! [`SemanticRole::Dialog`]: zelo_core::SemanticRole::Dialog

use zelo_core::{Arena, Key, KeyChord, NodeId, SemanticRole};

mod activation;
mod roving;

use roving::dismiss_scope;
#[cfg(test)]
use roving::focus_scope;

use super::{App, AppEvent, Runtime};
use zelo_cpu::RenderBackend;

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
    (zelo_core::is_effectively_visible(arena, focused) && node.role != SemanticRole::TextInput)
        .then_some(focused)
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
    let operable = zelo_core::is_effectively_visible(arena, focused)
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
        let Some((key, label)) = self
            .arena
            .get(node)
            .map(|target| (target.key, target.label.clone()))
        else {
            return false;
        };
        if !zelo_core::is_effectively_visible(&self.arena, node) {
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
        if !zelo_core::can_hold_focus(&self.arena, node) {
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
    /// Exactly one reducer runs per activation: an element message
    /// (`El::on_press`) goes to `App::on_message` and rebuilds, a node declaring
    /// `.action(..)` routes to `App::on_action`, and any other keyed node raises
    /// `AppEvent::Activate`. A disabled or invisible node never activates.
    pub(crate) fn activate_node(&mut self, node: NodeId) -> bool {
        let Some(target) = self.arena.get(node) else {
            return false;
        };
        let key = target.key;
        let label = target.label.clone();
        self.activate_with(node, key, label)
    }

    /// Pointer-release activation with the same one-reducer rule as
    /// [`Self::activate_node`]; the pointer path already resolved `key`/`label`.
    pub(crate) fn activate_with_action(
        &mut self,
        node: NodeId,
        key: zelo_core::NodeKey,
        label: Option<String>,
    ) -> bool {
        self.activate_with(node, Some(key), label)
    }
}

#[cfg(test)]
#[path = "keyboard/tests.rs"]
mod tests;

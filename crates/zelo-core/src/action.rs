//! Typed action identifiers and a focus-scoped key-binding map.

use std::fmt;

use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use crate::arena::{Arena, NodeId};
use crate::input::{KeyChord, Modifiers};

/// Stable identifier for an application action, unique per name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ActionId(&'static str);

impl ActionId {
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for ActionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// Typed action value that maps onto its own [`ActionId`].
pub trait Action {
    fn id(&self) -> ActionId;
}

/// One scoped binding: `None` is global, `Some(node)` only fires inside that subtree.
type Binding = (Option<NodeId>, ActionId);

/// Key-binding map resolving chords against the focused node's ancestor chain.
///
/// A binding scoped to the focused node wins over one scoped to an ancestor,
/// which in turn wins over a global binding, so overlays and editors can shadow
/// application shortcuts without touching global state.
#[derive(Debug)]
pub struct Keymap {
    bindings: FxHashMap<KeyChord, SmallVec<[Binding; 2]>>,
    /// Runtime-detected primary modifier (see [`Self::set_primary`]).
    /// Defaults to the compile-time [`Modifiers::primary`].
    primary: Modifiers,
}

impl Default for Keymap {
    fn default() -> Self {
        Self {
            bindings: FxHashMap::default(),
            primary: Modifiers::primary(),
        }
    }
}

impl Keymap {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Overrides the primary modifier resolved chords are matched
    /// against. Frontends that learn the platform at runtime (a Mac
    /// browser, where the compile-time const says Ctrl) set this before
    /// the app binds its shortcuts: [`KeyChord::primary`] bindings are
    /// retargeted to `primary`, explicit chords are untouched.
    pub fn set_primary(&mut self, primary: Modifiers) {
        self.primary = primary;
    }

    /// The primary modifier this keymap currently resolves against.
    #[must_use]
    pub fn primary(&self) -> Modifiers {
        self.primary
    }

    /// Binds `chord` inside `scope` (or globally when `scope` is [`None`]).
    pub fn bind(&mut self, scope: Option<NodeId>, chord: KeyChord, action: ActionId) {
        let chord = if chord.modifiers == Modifiers::primary() {
            KeyChord {
                modifiers: self.primary,
                ..chord
            }
        } else {
            chord
        };
        let entries = self.bindings.entry(chord).or_default();
        if let Some(slot) = entries.iter_mut().find(|(bound, _)| *bound == scope) {
            slot.1 = action;
        } else {
            entries.push((scope, action));
        }
    }

    /// Binds a typed [`Action`] value inside `scope`.
    pub fn bind_action<A: Action>(&mut self, scope: Option<NodeId>, chord: KeyChord, action: A) {
        self.bind(scope, chord, action.id());
    }

    /// Removes every binding owned by `scope` (called when a subtree unmounts).
    pub fn unbind_scope(&mut self, scope: NodeId) {
        for entries in self.bindings.values_mut() {
            entries.retain(|(bound, _)| *bound != Some(scope));
        }
        self.bindings.retain(|_, entries| !entries.is_empty());
    }

    /// Number of bound chords.
    #[must_use]
    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    /// Resolves `chord`, bubbling from `focus` up through its ancestors to the global scope.
    #[must_use]
    pub fn resolve(
        &self,
        arena: &Arena,
        focus: Option<NodeId>,
        chord: KeyChord,
    ) -> Option<ActionId> {
        let entries = self.bindings.get(&chord)?;

        let mut cursor = focus;
        let mut depth = 0usize;
        while let Some(node) = cursor {
            if let Some((_, action)) = entries.iter().find(|(bound, _)| *bound == Some(node)) {
                return Some(*action);
            }
            depth += 1;
            if depth > 1024 {
                break;
            }
            cursor = arena.get(node).and_then(|n| n.parent);
        }

        entries
            .iter()
            .find(|(bound, _)| bound.is_none())
            .map(|(_, action)| *action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::Node;
    use crate::input::{Key, Modifiers};

    const TOGGLE: ActionId = ActionId::new("toggle");
    const CLOSE: ActionId = ActionId::new("close");
    const QUIT: ActionId = ActionId::new("quit");

    #[test]
    fn keymap_bubbles_from_focus_to_globe() -> Result<(), crate::arena::PhaseError> {
        let mut arena = Arena::new();
        let root = arena.insert(Node::default())?;
        let dialog = arena.insert(Node::default())?;
        let button = arena.insert(Node::default())?;
        arena.append_child(root, dialog)?;
        arena.append_child(dialog, button)?;

        let mut keymap = Keymap::new();
        let escape = KeyChord::new(Key::Escape);
        keymap.bind(None, escape, QUIT);
        keymap.bind(Some(dialog), escape, CLOSE);

        // The dialog shadows the global binding while focus is inside it.
        assert_eq!(keymap.resolve(&arena, Some(button), escape), Some(CLOSE));
        assert_eq!(keymap.resolve(&arena, Some(root), escape), Some(QUIT));

        // A chord with no scoped binding falls through to the global one.
        let toggle = KeyChord::with_modifiers(Key::Character('d'), Modifiers::CTRL);
        keymap.bind(None, toggle, TOGGLE);
        assert_eq!(keymap.resolve(&arena, Some(button), toggle), Some(TOGGLE));
        assert_eq!(keymap.resolve(&arena, None, escape), Some(QUIT));

        // Unmounting the dialog drops its scoped binding.
        keymap.unbind_scope(dialog);
        assert_eq!(keymap.resolve(&arena, Some(button), escape), Some(QUIT));
        Ok(())
    }

    #[test]
    fn primary_override_retargets_primary_bindings() -> Result<(), crate::arena::PhaseError> {
        // Runtime-detected primary (e.g. Cmd in a Mac browser, where the
        // compile-time const says Ctrl): chords bound as primary() must
        // resolve against the override, not the const.
        let arena = Arena::new();
        let override_primary = if Modifiers::primary().meta {
            Modifiers::CTRL
        } else {
            Modifiers::META
        };
        let mut keymap = Keymap::new();
        keymap.set_primary(override_primary);
        assert_eq!(keymap.primary(), override_primary);
        keymap.bind(None, KeyChord::primary(Key::Character('k')), TOGGLE);

        let overridden = KeyChord::with_modifiers(Key::Character('k'), override_primary);
        let const_chord = KeyChord::primary(Key::Character('k'));
        assert_eq!(keymap.resolve(&arena, None, overridden), Some(TOGGLE));
        assert_eq!(
            keymap.resolve(&arena, None, const_chord),
            None,
            "the compile-time chord no longer fires under the override"
        );

        // Explicit non-primary chords are untouched by the override: an
        // app that bound Alt+Q on purpose keeps Alt+Q. (A chord exactly
        // equal to the compile-time primary is indistinguishable from
        // primary() and always retargets — that is the documented seam.)
        let explicit = KeyChord::with_modifiers(Key::Character('q'), Modifiers::ALT);
        keymap.bind(None, explicit, CLOSE);
        assert_eq!(
            keymap.resolve(&arena, None, explicit),
            Some(CLOSE),
            "explicit chords resolve as bound"
        );
        Ok(())
    }

    #[test]
    fn typed_actions_bind_through_the_action_trait() -> Result<(), crate::arena::PhaseError> {
        #[derive(Debug)]
        struct Toggle;

        impl Action for Toggle {
            fn id(&self) -> ActionId {
                TOGGLE
            }
        }

        let mut arena = Arena::new();
        let root = arena.insert(Node::default())?;
        let mut keymap = Keymap::new();
        let chord = KeyChord::with_modifiers(Key::Space, Modifiers::META);
        keymap.bind_action(Some(root), chord, Toggle);
        assert_eq!(keymap.resolve(&arena, Some(root), chord), Some(TOGGLE));
        assert_eq!(TOGGLE.name(), "toggle");
        assert_eq!(TOGGLE.to_string(), "toggle");
        Ok(())
    }
}

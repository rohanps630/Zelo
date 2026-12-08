//! Typed keys, modifier state, and key chords shared by keymaps and platform adapters.

use serde::{Deserialize, Serialize};

/// Logical key independent of the physical keyboard layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Key {
    /// A printable character produced by the active layout.
    Character(char),
    Enter,
    Tab,
    Escape,
    Backspace,
    Delete,
    Insert,
    Space,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
    PageUp,
    PageDown,
    /// Function key `F1`..=`F24`.
    Function(u8),
}

impl Key {
    /// Maps a logical character onto a key, collapsing whitespace control codes.
    #[must_use]
    pub fn from_char(c: char) -> Self {
        match c {
            '\n' | '\r' => Self::Enter,
            '\t' => Self::Tab,
            ' ' => Self::Space,
            other => Self::Character(other),
        }
    }

    /// True when the key produces text in an editable field.
    #[must_use]
    pub fn is_textual(self) -> bool {
        matches!(self, Self::Character(_) | Self::Space)
    }
}

/// Keyboard modifier state attached to a key event or chord.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        shift: false,
        ctrl: false,
        alt: false,
        meta: false,
    };
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };
    pub const ALT: Self = Self {
        alt: true,
        ..Self::NONE
    };
    pub const META: Self = Self {
        meta: true,
        ..Self::NONE
    };

    #[must_use]
    pub const fn any(self) -> bool {
        self.shift || self.ctrl || self.alt || self.meta
    }

    #[must_use]
    pub const fn with_shift(mut self) -> Self {
        self.shift = true;
        self
    }

    #[must_use]
    pub const fn with_ctrl(mut self) -> Self {
        self.ctrl = true;
        self
    }

    #[must_use]
    pub const fn with_alt(mut self) -> Self {
        self.alt = true;
        self
    }

    #[must_use]
    pub const fn with_meta(mut self) -> Self {
        self.meta = true;
        self
    }
}

/// A key press plus the exact modifier set required to match it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyChord {
    pub key: Key,
    pub modifiers: Modifiers,
}

impl KeyChord {
    /// Chord matching `key` with no modifiers held.
    #[must_use]
    pub const fn new(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::NONE,
        }
    }

    /// Chord matching `key` with exactly `modifiers` held.
    #[must_use]
    pub const fn with_modifiers(key: Key, modifiers: Modifiers) -> Self {
        Self { key, modifiers }
    }
}

impl From<Key> for KeyChord {
    fn from(key: Key) -> Self {
        Self::new(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_compare_by_key_and_exact_modifiers() {
        let plain = KeyChord::new(Key::Character('s'));
        let save = KeyChord::with_modifiers(Key::Character('s'), Modifiers::META);
        assert_ne!(plain, save);
        assert_eq!(
            KeyChord::with_modifiers(Key::Enter, Modifiers::SHIFT),
            KeyChord::with_modifiers(Key::Enter, Modifiers::SHIFT)
        );
        assert!(Modifiers::CTRL.with_shift().ctrl && Modifiers::CTRL.with_shift().shift);
    }

    #[test]
    fn characters_map_onto_logical_keys() {
        assert_eq!(Key::from_char('\n'), Key::Enter);
        assert_eq!(Key::from_char(' '), Key::Space);
        assert_eq!(Key::from_char('j'), Key::Character('j'));
        assert!(Key::Character('j').is_textual());
        assert!(!Key::Escape.is_textual());
    }
}

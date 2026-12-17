//! Mapping from `winit` input types onto platform-agnostic Zelo events.
#![cfg(not(target_arch = "wasm32"))]

use winit::event::{MouseButton, Touch, TouchPhase};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};
use winit::window::CursorIcon as WinitCursorIcon;
use zelo_core::{Key, Modifiers, Point};

use crate::{CursorIcon, PlatformEvent, PointerButton};

/// Maps a winit touch report onto a platform pointer event at `scale`.
/// Returns the event and the logical point (the backend also tracks it as
/// the cursor position for subsequent mouse-style reporting).
#[must_use]
pub fn map_touch(touch: &Touch, scale: f32) -> (PlatformEvent, Point) {
    let point = Point::new(
        touch.location.x as f32 / scale,
        touch.location.y as f32 / scale,
    );
    let event = match touch.phase {
        TouchPhase::Started => PlatformEvent::PointerDown {
            button: PointerButton::Primary,
            position: point,
        },
        TouchPhase::Moved => PlatformEvent::PointerMoved(point),
        TouchPhase::Ended => PlatformEvent::PointerUp {
            button: PointerButton::Primary,
            position: point,
        },
        // A cancelled touch is not a release: it must never activate the
        // control under the finger (P0-02).
        TouchPhase::Cancelled => PlatformEvent::PointerCancel { position: point },
    };
    (event, point)
}

/// First-touch tracker (T37e): only the first active touch id drives
/// the pointer; other simultaneous touches are ignored until it ends.
#[derive(Debug, Default)]
pub struct TouchTracker {
    active: Option<u64>,
}

impl TouchTracker {
    /// Routes `touch` if it owns the pointer slot (claiming it on
    /// Started, releasing on Ended/Cancelled); `None` = ignore.
    pub fn accept(&mut self, touch: &Touch, scale: f32) -> Option<(PlatformEvent, Point)> {
        if self.accept_id(touch.id, touch.phase) {
            Some(map_touch(touch, scale))
        } else {
            None
        }
    }

    /// Ownership decision for one touch id/phase (the pure core of
    /// [`Self::accept`], unit-tested directly).
    pub fn accept_id(&mut self, id: u64, phase: TouchPhase) -> bool {
        match phase {
            TouchPhase::Started => {
                if self.active.is_some() {
                    return false;
                }
                self.active = Some(id);
                true
            }
            TouchPhase::Moved => self.active == Some(id),
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if self.active != Some(id) {
                    return false;
                }
                self.active = None;
                true
            }
        }
    }

    /// Currently tracked touch id, if any.
    #[must_use]
    pub const fn active_id(&self) -> Option<u64> {
        self.active
    }
}

/// Decides whether a key event's text commits as typed text (T11a).
///
/// Commits non-empty, non-control text unless a plain shortcut chord is
/// held (Cmd/Meta, or Ctrl without Alt) or an IME composition is active.
/// Option-composed characters (macOS, Alt only) and AltGr characters
/// (Windows, Ctrl+Alt) commit; text input never depends on `map_key`.
#[must_use]
pub fn should_commit_text(text: Option<&str>, modifiers: Modifiers, composing: bool) -> bool {
    let Some(text) = text else {
        return false;
    };
    if text.is_empty() || text.chars().any(char::is_control) || composing {
        return false;
    }
    let plain_shortcut = modifiers.meta || (modifiers.ctrl && !modifiers.alt);
    !plain_shortcut
}

/// Maps a logical `winit` key onto a Zelo [`Key`].
#[must_use]
pub fn map_key(key: &WinitKey) -> Option<Key> {
    let mapped = match key {
        // Alphabetic characters normalize to lowercase (T11d): winit
        // reports Shift+'s' as Character("S"), which would never equal
        // a KeyChord bound to Character('s') + SHIFT. Text input goes
        // through TextCommitted, so chords can safely be case-folded.
        WinitKey::Character(text) => text
            .chars()
            .next()
            .and_then(|c| c.to_lowercase().next())
            .map(Key::from_char)?,
        WinitKey::Named(named) => match named {
            NamedKey::Enter => Key::Enter,
            NamedKey::Tab => Key::Tab,
            NamedKey::Escape => Key::Escape,
            NamedKey::Backspace => Key::Backspace,
            NamedKey::Delete => Key::Delete,
            NamedKey::Insert => Key::Insert,
            NamedKey::Space => Key::Space,
            NamedKey::ArrowLeft => Key::ArrowLeft,
            NamedKey::ArrowRight => Key::ArrowRight,
            NamedKey::ArrowUp => Key::ArrowUp,
            NamedKey::ArrowDown => Key::ArrowDown,
            NamedKey::Home => Key::Home,
            NamedKey::End => Key::End,
            NamedKey::PageUp => Key::PageUp,
            NamedKey::PageDown => Key::PageDown,
            NamedKey::F1 => Key::Function(1),
            NamedKey::F2 => Key::Function(2),
            NamedKey::F3 => Key::Function(3),
            NamedKey::F4 => Key::Function(4),
            NamedKey::F5 => Key::Function(5),
            NamedKey::F6 => Key::Function(6),
            NamedKey::F7 => Key::Function(7),
            NamedKey::F8 => Key::Function(8),
            NamedKey::F9 => Key::Function(9),
            NamedKey::F10 => Key::Function(10),
            NamedKey::F11 => Key::Function(11),
            NamedKey::F12 => Key::Function(12),
            _ => return None,
        },
        WinitKey::Dead(_) | WinitKey::Unidentified(_) => return None,
    };
    Some(mapped)
}

/// Maps `winit` modifier state onto Zelo [`Modifiers`].
#[must_use]
pub fn map_modifiers(state: ModifiersState) -> Modifiers {
    Modifiers {
        shift: state.shift_key(),
        ctrl: state.control_key(),
        alt: state.alt_key(),
        meta: state.super_key(),
    }
}

/// Maps a `winit` mouse button onto a Zelo [`PointerButton`].
#[must_use]
pub fn map_button(button: MouseButton) -> Option<PointerButton> {
    match button {
        MouseButton::Left => Some(PointerButton::Primary),
        MouseButton::Right => Some(PointerButton::Secondary),
        MouseButton::Middle => Some(PointerButton::Middle),
        _ => None,
    }
}

/// Maps a Zelo [`CursorIcon`] onto the native `winit` cursor.
#[must_use]
pub fn map_cursor(icon: CursorIcon) -> WinitCursorIcon {
    match icon {
        CursorIcon::Default => WinitCursorIcon::Default,
        CursorIcon::Pointer => WinitCursorIcon::Pointer,
        CursorIcon::Text => WinitCursorIcon::Text,
        CursorIcon::ResizeHorizontal => WinitCursorIcon::EwResize,
        CursorIcon::ResizeVertical => WinitCursorIcon::NsResize,
        CursorIcon::NotAllowed => WinitCursorIcon::NotAllowed,
        CursorIcon::Grab => WinitCursorIcon::Grab,
        CursorIcon::Grabbing => WinitCursorIcon::Grabbing,
        CursorIcon::Move => WinitCursorIcon::Move,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_keys_and_modifiers_map_through() {
        assert_eq!(
            map_key(&WinitKey::Character("j".into())),
            Some(Key::Character('j'))
        );
        assert_eq!(
            map_key(&WinitKey::Named(NamedKey::Escape)),
            Some(Key::Escape)
        );
        assert_eq!(
            map_key(&WinitKey::Named(NamedKey::F5)),
            Some(Key::Function(5))
        );
        assert_eq!(map_key(&WinitKey::Named(NamedKey::Shift)), None);

        let modifiers =
            map_modifiers(ModifiersState::SHIFT | ModifiersState::SUPER | ModifiersState::CONTROL);
        assert!(modifiers.shift && modifiers.meta && modifiers.ctrl && !modifiers.alt);

        assert_eq!(map_button(MouseButton::Left), Some(PointerButton::Primary));
        assert_eq!(map_button(MouseButton::Back), None);
    }

    fn mods(shift: bool, ctrl: bool, alt: bool, meta: bool) -> Modifiers {
        Modifiers {
            shift,
            ctrl,
            alt,
            meta,
        }
    }

    #[test]
    fn text_commit_decision_table() {
        let none = mods(false, false, false, false);
        // Plain typing commits.
        assert!(should_commit_text(Some("a"), none, false));
        // macOS Option-composed character (Alt held) commits.
        assert!(should_commit_text(
            Some("é"),
            mods(false, false, true, false),
            false
        ));
        // Windows AltGr (Ctrl+Alt) commits.
        assert!(should_commit_text(
            Some("@"),
            mods(false, true, true, false),
            false
        ));
        // Cmd+C and Ctrl+A are shortcuts, not text.
        assert!(!should_commit_text(
            Some("c"),
            mods(false, false, false, true),
            false
        ));
        assert!(!should_commit_text(
            Some("a"),
            mods(false, true, false, false),
            false
        ));
        // No text (dead key before composition) commits nothing.
        assert!(!should_commit_text(None, none, false));
        assert!(!should_commit_text(Some(""), none, false));
        // Control text (Enter/Backspace/Tab affordances) never commits.
        assert!(!should_commit_text(Some("\n"), none, false));
        assert!(!should_commit_text(Some("\u{7}"), none, false));
        // While composing, key text is suppressed (IME owns it).
        assert!(!should_commit_text(Some("a"), none, true));
        // Repeat presses commit repeated text (same decision).
        assert!(should_commit_text(Some("aaa"), none, false));
    }

    #[test]
    fn shift_chord_normalizes_to_lowercase() {
        use zelo_core::KeyChord;
        let mapped = map_key(&WinitKey::Character("S".into()));
        assert_eq!(mapped, Some(Key::Character('s')));
        let from_winit = KeyChord::with_modifiers(
            mapped.unwrap_or(Key::Escape),
            Modifiers {
                shift: true,
                ctrl: false,
                alt: false,
                meta: false,
            },
        );
        let bound = KeyChord::with_modifiers(Key::Character('s'), Modifiers::SHIFT);
        assert_eq!(
            from_winit, bound,
            "Shift+S must match a lowercase 's' chord"
        );
        assert_eq!(
            map_key(&WinitKey::Character("1".into())),
            Some(Key::Character('1'))
        );
    }

    #[test]
    fn secondary_touch_cancel_preserves_primary_owner() {
        // P0-02: a second touch cancelled never releases the owning
        // touch's pointer slot — only the owner's own cancel ends it.
        let mut tracker = TouchTracker::default();
        assert!(tracker.accept_id(1, TouchPhase::Started));
        assert!(tracker.accept_id(1, TouchPhase::Moved));
        assert!(!tracker.accept_id(2, TouchPhase::Started));
        assert!(!tracker.accept_id(2, TouchPhase::Cancelled));
        assert_eq!(tracker.active_id(), Some(1));
        assert!(tracker.accept_id(1, TouchPhase::Cancelled));
        assert_eq!(tracker.active_id(), None);
    }

    #[test]
    fn only_first_touch_owns_the_pointer() {
        // T37e: a second simultaneous touch never produces events, and
        // releasing the first frees the slot for the next touch.
        let mut tracker = TouchTracker::default();
        assert!(tracker.accept_id(1, TouchPhase::Started));
        assert!(!tracker.accept_id(2, TouchPhase::Started));
        assert!(!tracker.accept_id(2, TouchPhase::Moved));
        assert!(tracker.accept_id(1, TouchPhase::Moved));
        assert!(!tracker.accept_id(2, TouchPhase::Ended));
        assert_eq!(tracker.active_id(), Some(1));
        assert!(tracker.accept_id(1, TouchPhase::Ended));
        assert_eq!(tracker.active_id(), None);
        assert!(tracker.accept_id(2, TouchPhase::Started));
        assert!(tracker.accept_id(2, TouchPhase::Cancelled));
    }
}

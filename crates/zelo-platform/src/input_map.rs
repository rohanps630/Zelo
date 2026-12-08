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
        TouchPhase::Ended | TouchPhase::Cancelled => PlatformEvent::PointerUp {
            button: PointerButton::Primary,
            position: point,
        },
    };
    (event, point)
}

/// Maps a logical `winit` key onto a Zelo [`Key`].
#[must_use]
pub fn map_key(key: &WinitKey) -> Option<Key> {
    let mapped = match key {
        WinitKey::Character(text) => text.chars().next().map(Key::from_char)?,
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
}

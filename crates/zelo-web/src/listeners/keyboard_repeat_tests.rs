use super::{key_chord, keydown_event};
use zelo::app::AppEvent;
use zelo_core::{Key, Modifiers};

#[test]
fn dom_repeat_dispatches_key_repeat_instead_of_key_down() {
    let key = key_chord(Key::Space, false, false, false, false);
    assert!(
        matches!(keydown_event(key, false), AppEvent::KeyDown { key: actual } if actual == key)
    );
    assert!(
        matches!(keydown_event(key, true), AppEvent::KeyRepeat { key: actual } if actual == key)
    );
}

#[test]
fn repeat_preserves_the_complete_chord() {
    let key = key_chord(Key::Character('a'), true, false, true, false);
    assert!(matches!(
        keydown_event(key, true),
        AppEvent::KeyRepeat {
            key: zelo_core::KeyChord {
                key: Key::Character('a'),
                modifiers: Modifiers {
                    ctrl: true,
                    shift: true,
                    alt: false,
                    meta: false
                },
            }
        }
    ));
}

//! Phase 3(b): a typeahead character with no matching label (or in a
//! single-member group) must fall through to the app as
//! `AppEvent::KeyDown` instead of being swallowed by roving handling,
//! so app shortcuts on list-like rows still fire. A matching character
//! still moves focus and is not delivered.

use zelo::prelude::*;

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
}

fn press_char<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>, c: char) {
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Character(c), Modifiers::NONE),
    });
    frame(rt);
}

struct RecordingList {
    key_downs: Vec<char>,
}

impl App for RecordingList {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut list = El::new().role(SemanticRole::List).key("list");
        for label in ["Apple", "Banana", "Cherry"] {
            list = list.child(
                El::new()
                    .role(SemanticRole::ListItem)
                    .key(label)
                    .label(label)
                    .focusable(true)
                    .w(120.0)
                    .h(20.0),
            );
        }
        col().w(300.0).h(200.0).child(list)
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::KeyDown {
            key: KeyChord {
                key: Key::Character(c),
                ..
            },
        } = e
        {
            self.key_downs.push(c);
        }
        Update::None
    }
}

#[test]
fn unmatched_typeahead_character_reaches_app_as_key_down() {
    let mut rt = Runtime::new(RecordingList { key_downs: vec![] }, Size::new(300.0, 200.0));
    frame(&mut rt);
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Tab, Modifiers::NONE),
    });
    frame(&mut rt);
    assert_eq!(rt.focused_label(), Some("Apple".to_owned()));

    // No label starts with 'z': the key must fall through to the app.
    press_char(&mut rt, 'z');
    assert_eq!(
        rt.app().key_downs,
        vec!['z'],
        "unmatched typeahead character must reach the app as KeyDown"
    );
    assert_eq!(
        rt.focused_label(),
        Some("Apple".to_owned()),
        "unmatched typeahead must not move focus"
    );

    // 'c' matches Cherry: focus moves and the app does not see KeyDown.
    press_char(&mut rt, 'c');
    assert_eq!(
        rt.focused_label(),
        Some("Cherry".to_owned()),
        "matching typeahead character must move focus"
    );
    assert_eq!(
        rt.app().key_downs,
        vec!['z'],
        "handled typeahead character must not reach the app as KeyDown"
    );
}

struct SingleItem {
    key_downs: Vec<char>,
}

impl App for SingleItem {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let list = El::new().role(SemanticRole::List).key("list").child(
            El::new()
                .role(SemanticRole::ListItem)
                .key("Solo")
                .label("Solo")
                .focusable(true)
                .w(120.0)
                .h(20.0),
        );
        col().w(300.0).h(200.0).child(list)
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::KeyDown {
            key: KeyChord {
                key: Key::Character(c),
                ..
            },
        } = e
        {
            self.key_downs.push(c);
        }
        Update::None
    }
}

#[test]
fn single_member_typeahead_character_reaches_app_as_key_down() {
    let mut rt = Runtime::new(SingleItem { key_downs: vec![] }, Size::new(300.0, 200.0));
    frame(&mut rt);
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Tab, Modifiers::NONE),
    });
    frame(&mut rt);
    assert_eq!(rt.focused_label(), Some("Solo".to_owned()));

    press_char(&mut rt, 'x');
    assert_eq!(
        rt.app().key_downs,
        vec!['x'],
        "single-member typeahead character must fall through to KeyDown"
    );
    assert_eq!(rt.focused_label(), Some("Solo".to_owned()));
}

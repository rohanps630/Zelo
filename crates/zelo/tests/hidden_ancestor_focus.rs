//! Hiding (or disabling) an ancestor must clear focus from its
//! descendant, and Enter must not activate the now-hidden control.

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

fn key<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>, key: Key) {
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(key, Modifiers::NONE),
    });
    frame(rt);
}

#[derive(Default)]
struct HideApp {
    open: bool,
    disabled_panel: bool,
    deleted: u32,
}

impl App for HideApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::light();
        col().key("root").w(300.0).h(200.0).child(
            col()
                .key("panel")
                .visible(self.open)
                .disabled(self.disabled_panel)
                .child(button_auto(&theme, "Delete", ButtonVariant::Primary, true).key("del")),
        )
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if matches!(event, AppEvent::Activate { .. }) {
            self.deleted += 1;
            return Update::Rebuild;
        }
        Update::None
    }
}

fn focused_delete(rt: &mut Runtime<HideApp>) {
    frame(rt);
    key(rt, Key::Tab);
    assert_eq!(
        rt.focused_label(),
        Some("Delete".to_owned()),
        "Tab must focus Delete while its panel is open and enabled"
    );
}

#[test]
fn hiding_ancestor_clears_focus_and_enter_does_not_activate() {
    let mut rt = Runtime::new(
        HideApp {
            open: true,
            disabled_panel: false,
            deleted: 0,
        },
        Size::new(300.0, 200.0),
    );
    focused_delete(&mut rt);

    rt.app_mut().open = false;
    rt.rebuild();
    frame(&mut rt);
    assert_eq!(
        rt.focused_label(),
        None,
        "hiding the panel must clear focus from Delete"
    );

    key(&mut rt, Key::Enter);
    assert_eq!(
        rt.app().deleted,
        0,
        "Enter must not activate a control under a hidden ancestor"
    );
}

#[test]
fn disabled_ancestor_clears_focus_and_enter_does_not_activate() {
    let mut rt = Runtime::new(
        HideApp {
            open: true,
            disabled_panel: false,
            deleted: 0,
        },
        Size::new(300.0, 200.0),
    );
    focused_delete(&mut rt);

    rt.app_mut().disabled_panel = true;
    rt.rebuild();
    frame(&mut rt);
    assert_eq!(
        rt.focused_label(),
        None,
        "disabling the panel must clear focus from Delete"
    );

    key(&mut rt, Key::Enter);
    assert_eq!(
        rt.app().deleted,
        0,
        "Enter must not activate a control under a disabled ancestor"
    );
}

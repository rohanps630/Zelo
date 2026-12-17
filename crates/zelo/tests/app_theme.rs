//! D4: the app's theme is ambient. `Cx::theme()` returns whatever
//! `App::theme()` last returned, and the default `background()` clears to
//! that theme's `bg` instead of a hard-coded dark canvas.

use zelo::app::{App, Cx, Runtime};
use zelo::prelude::*;

#[derive(Default)]
struct ThemedApp {
    dark: bool,
    seen_in_view: Option<Theme>,
}

impl App for ThemedApp {
    fn theme(&self) -> Theme {
        if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        }
    }

    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        self.seen_in_view = Some(*cx.theme());
        let theme = *cx.theme();
        col()
            .key("root")
            .p(theme.space_md)
            .bg(theme.bg)
            .children([text("themed").fg(theme.text)])
    }
}

#[test]
fn cx_theme_matches_app_theme_inside_view() {
    let mut rt = Runtime::new(
        ThemedApp {
            dark: true,
            seen_in_view: None,
        },
        Size::new(320.0, 200.0),
    );
    rt.rebuild();
    let seen = rt.app().seen_in_view;
    assert_eq!(seen, Some(Theme::dark()));
    assert_eq!(seen, Some(rt.app().theme()));
}

#[test]
fn default_background_follows_the_overridden_theme() {
    let light = ThemedApp {
        dark: false,
        seen_in_view: None,
    };
    assert_eq!(light.theme(), Theme::light());
    assert_eq!(
        light.background(),
        Theme::light().bg,
        "the default background is the app's theme canvas, not Theme::dark().bg"
    );

    let dark = ThemedApp {
        dark: true,
        seen_in_view: None,
    };
    assert_eq!(dark.background(), Theme::dark().bg);
    assert_ne!(Theme::light().bg, Theme::dark().bg);
}

#[test]
fn runtime_ambient_theme_tracks_the_app_without_a_rebuild() {
    let mut rt = Runtime::new(
        ThemedApp {
            dark: false,
            seen_in_view: None,
        },
        Size::new(320.0, 200.0),
    );
    assert_eq!(rt.ambient_theme(), Theme::light());
    rt.app_mut().dark = true;
    assert_eq!(
        rt.ambient_theme(),
        Theme::dark(),
        "ambient_theme reads App::theme() live, no rebuild needed"
    );
}

#[test]
fn a_theme_change_is_seen_after_rebuild() {
    let mut rt = Runtime::new(
        ThemedApp {
            dark: false,
            seen_in_view: None,
        },
        Size::new(320.0, 200.0),
    );
    assert_eq!(rt.app().seen_in_view, Some(Theme::light()));

    rt.app_mut().dark = true;
    rt.rebuild();
    assert_eq!(rt.app().seen_in_view, Some(Theme::dark()));
    assert_eq!(rt.app().background(), Theme::dark().bg);
}

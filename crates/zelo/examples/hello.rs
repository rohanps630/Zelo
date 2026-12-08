//! Interactive live-window Zelo example: hover, clicks, a keyboard shortcut, and
//! a theme toggle on the CPU, with no hand-written interaction bookkeeping.

use std::process::ExitCode;

use zelo::app::{App, AppEvent, Cx, Update, run};
use zelo::platform::WindowOptions;
use zelo::prelude::*;

struct HelloApp {
    dark: bool,
    clicks: u32,
}

/// Action registered once in [`HelloApp::init`] for the primary-`R` shortcut.
const RESET: ActionId = ActionId::new("hello.reset");

impl HelloApp {
    fn new() -> Self {
        Self {
            dark: true,
            clicks: 0,
        }
    }

    fn theme(&self) -> Theme {
        if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        }
    }

    /// Label of the theme toggle: the mode it switches to.
    fn theme_label(&self) -> &'static str {
        if self.dark {
            "Light theme"
        } else {
            "Dark theme"
        }
    }

    /// The one activation reducer, shared by pointer clicks, keyboard, and AT.
    fn activate_key(&mut self, key: NodeKey) -> Update {
        if key == NodeKey::path(&["hello", "card", "actions", "click"]) {
            self.clicks = self.clicks.saturating_add(1);
        } else if key == NodeKey::path(&["hello", "card", "actions", "reset"]) {
            self.clicks = 0;
        } else if key == NodeKey::path(&["hello", "card", "actions", "theme"]) {
            self.dark = !self.dark;
        } else {
            return Update::None;
        }
        Update::Rebuild
    }
}

impl App for HelloApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        // Bound once here instead of on every rebuild, so the shortcut survives
        // any amount of state churn.
        cx.keymap
            .bind(None, KeyChord::primary(Key::Character('r')), RESET);
    }

    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = self.theme();
        let click_key = NodeKey::path(&["hello", "card", "actions", "click"]);
        let reset_key = NodeKey::path(&["hello", "card", "actions", "reset"]);
        // The runtime tracks hover and focus by NodeKey, so each button paints
        // itself from one state call instead of an app-owned `hovered` field.
        let primary = if cx.is_hovered(click_key) {
            Color::rgb(52, 118, 232)
        } else {
            Color::rgb(32, 92, 200)
        };
        let secondary = if cx.is_hovered(reset_key) {
            Color::rgb(62, 66, 78)
        } else {
            theme.surface
        };
        let subtitle = if self.clicks == 0 {
            "Click a button, Tab to one and press Enter, or press \u{2318}R to reset."
        } else {
            "Reactive layout, native text, and dirty-rect repaint all agree."
        };

        col()
            .key("hello")
            .p(32.0)
            .gap(16.0)
            .bg(theme.bg)
            .children([col()
                .key("card")
                .p(28.0)
                .gap(16.0)
                .bg(theme.surface)
                .border(1.0, theme.border)
                .radius(12.0)
                .children([
                    text("Zelo \u{2014} Native CPU UI")
                        .font_size(24.0)
                        .fg(theme.text)
                        .text_align(TextAlign::Start),
                    text(subtitle).font_size(14.0).fg(theme.text_muted),
                    row().key("actions").gap(12.0).children([
                        button("Click me")
                            .key("click")
                            .w(120.0)
                            .h(38.0)
                            .bg(primary)
                            .fg(Color::WHITE)
                            .radius(8.0),
                        button("Reset")
                            .key("reset")
                            .w(96.0)
                            .h(38.0)
                            .bg(secondary)
                            .fg(theme.text)
                            .border(1.0, theme.border)
                            .radius(8.0),
                        button(self.theme_label())
                            .key("theme")
                            .w(132.0)
                            .h(38.0)
                            .bg(theme.accent)
                            .fg(theme.accent_text)
                            .radius(8.0),
                    ]),
                ])])
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::PointerDown { position, .. } => {
                cx.focus_node(cx.hit_key(position).map(|(_, node)| node));
                Update::None
            }
            AppEvent::Activate { key, .. } => self.activate_key(key),
            _ => Update::None,
        }
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        if action != RESET {
            return Update::None;
        }
        self.clicks = 0;
        Update::Rebuild
    }

    fn background(&self) -> Color {
        self.theme().bg
    }

    fn title(&self) -> Option<String> {
        Some(format!("Zelo \u{2014} Hello ({})", self.clicks))
    }
}

fn main() -> ExitCode {
    let options = WindowOptions {
        menu_bar: None,
        title: "Zelo \u{2014} Hello".to_owned(),
        size: Size::new(760.0, 420.0),
    };
    match run(options, HelloApp::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("zelo hello error: {err}");
            ExitCode::FAILURE
        }
    }
}

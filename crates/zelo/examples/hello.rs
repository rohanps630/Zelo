//! Interactive live-window Zelo example: hover, clicks, a keyboard shortcut, and
//! a theme toggle on the CPU, with no hand-written interaction bookkeeping.
//!
//! Buttons are state-free `button_auto`s routed through `.action(..)`:
//! pointer, keyboard (Enter/Space), and assistive-technology activation
//! all funnel into the one `on_action` reducer below (the guide pattern).

use std::process::ExitCode;

use zelo::app::{App, AppEvent, Cx, Update, run};
use zelo::platform::WindowOptions;
use zelo::prelude::*;

const CLICK: ActionId = ActionId::new("hello.click");
const RESET: ActionId = ActionId::new("hello.reset");
const THEME: ActionId = ActionId::new("hello.theme");

#[derive(Default)]
struct HelloApp {
    dark: bool,
    clicks: u32,
}

impl HelloApp {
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
}

impl App for HelloApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        // Bound once here instead of on every rebuild, so the shortcut
        // survives any amount of state churn.
        self.dark = true;
        cx.keymap
            .bind(None, KeyChord::primary(Key::Character('r')), RESET);
    }

    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = self.theme();
        let subtitle = if self.clicks == 0 {
            "Click a button, Tab to one and press Enter, or press \u{2318}R to reset."
        } else {
            "Reactive layout, native text, and dirty-rect repaint all agree."
        };

        col().key("hello").p(32.0).gap(16.0).bg(theme.bg).child(
            col()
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
                        button_auto(&theme, "Click me", ButtonVariant::Primary, true).action(CLICK),
                        button_auto(&theme, "Reset", ButtonVariant::Secondary, true).action(RESET),
                        button_auto(&theme, self.theme_label(), ButtonVariant::Primary, true)
                            .action(THEME),
                    ]),
                ]),
        )
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        // No manual focus/hover bookkeeping: the runtime owns both, and
        // activation arrives through `on_action`.
        Update::None
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        match action {
            CLICK => self.clicks = self.clicks.saturating_add(1),
            RESET => self.clicks = 0,
            THEME => self.dark = !self.dark,
            _ => return Update::None,
        }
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
        app_name: Some("Zelo Hello".to_owned()),
        min_size: Some(Size::new(480.0, 360.0)),
        menu_bar: None,
        title: "Zelo \u{2014} Hello".to_owned(),
        size: Size::new(760.0, 420.0),
    };
    match run(options, HelloApp::default()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("zelo hello error: {err}");
            ExitCode::FAILURE
        }
    }
}

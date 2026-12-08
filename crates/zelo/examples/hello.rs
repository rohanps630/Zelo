//! Interactive live-window Zelo example: hover, clicks, and a theme toggle on
//! the CPU, with no hand-written interaction bookkeeping.

use std::process::ExitCode;

use zelo::app::{App, AppEvent, Cx, Update, run};
use zelo::platform::WindowOptions;
use zelo::prelude::*;

struct HelloApp {
    dark: bool,
    clicks: u32,
}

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
}

impl App for HelloApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = self.theme();
        // The runtime tracks hover and focus, so each button paints itself from
        // one state call instead of an app-owned `hovered` field.
        let primary = if cx.state_of("Click me").is_hovered() {
            Color::rgb(52, 118, 232)
        } else {
            Color::rgb(32, 92, 200)
        };
        let secondary = if cx.state_of("Reset").is_hovered() {
            Color::rgb(62, 66, 78)
        } else {
            theme.surface
        };
        let subtitle = if self.clicks == 0 {
            "Click a button to test reactive layout and native text."
        } else {
            "Reactive layout, native text, and dirty-rect repaint all agree."
        };

        col().p(32.0).gap(16.0).bg(theme.bg).children([col()
            .p(28.0)
            .gap(16.0)
            .bg(theme.surface)
            .border(1.0, theme.border)
            .radius(12.0)
            .children([
                text("Zelo — Native CPU UI")
                    .font_size(24.0)
                    .fg(theme.text)
                    .text_align(TextAlign::Start),
                text(subtitle).font_size(14.0).fg(theme.text_muted),
                row().gap(12.0).children([
                    button("Click me")
                        .w(120.0)
                        .h(38.0)
                        .bg(primary)
                        .fg(Color::WHITE)
                        .radius(8.0),
                    button("Reset")
                        .w(96.0)
                        .h(38.0)
                        .bg(secondary)
                        .fg(theme.text)
                        .border(1.0, theme.border)
                        .radius(8.0),
                    button(if self.dark {
                        "Light theme"
                    } else {
                        "Dark theme"
                    })
                    .w(132.0)
                    .h(38.0)
                    .bg(theme.accent)
                    .fg(theme.accent_text)
                    .radius(8.0),
                ]),
            ])])
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        let AppEvent::PointerDown { position, .. } = event else {
            return Update::None;
        };
        let Some((label, node)) = cx.hit_label(position) else {
            return Update::None;
        };
        cx.focus_node(Some(node));
        match label.as_str() {
            "Click me" => self.clicks = self.clicks.saturating_add(1),
            "Reset" => self.clicks = 0,
            "Light theme" | "Dark theme" => self.dark = !self.dark,
            _ => return Update::None,
        }
        Update::Rebuild
    }

    fn background(&self) -> Color {
        self.theme().bg
    }

    fn title(&self) -> Option<String> {
        Some(format!("Zelo — Hello ({})", self.clicks))
    }
}

fn main() -> ExitCode {
    let options = WindowOptions {
        title: "Zelo — Hello".to_owned(),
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

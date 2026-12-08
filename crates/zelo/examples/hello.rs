//! Interactive live-window Zelo example: hover, clicks, and a theme toggle on the CPU.

use std::process::ExitCode;

use zelo::app::{App, AppEvent, Cx, Update, run};
use zelo::platform::WindowOptions;
use zelo::prelude::*;

struct HelloApp {
    dark: bool,
    clicks: u32,
    hovered: Option<&'static str>,
}

impl HelloApp {
    fn new() -> Self {
        Self {
            dark: true,
            clicks: 0,
            hovered: None,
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
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = self.theme();
        let hovered = self.hovered;

        let primary = match hovered {
            Some("click") => Color::rgb(52, 118, 232),
            _ => Color::rgb(32, 92, 200),
        };
        let secondary = match hovered {
            Some("reset") => Color::rgb(62, 66, 78),
            _ => theme.surface,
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
        let Some(root) = cx.arena.root() else {
            return Update::None;
        };
        match event {
            AppEvent::PointerMoved(position) => {
                let next = hovered_label(cx.arena, root, position);
                if next != self.hovered {
                    self.hovered = next;
                    Update::Rebuild
                } else {
                    Update::None
                }
            }
            AppEvent::PointerDown { position, .. } => {
                match hovered_label(cx.arena, root, position) {
                    Some("click") => self.clicks = self.clicks.saturating_add(1),
                    Some("reset") => self.clicks = 0,
                    Some("theme") => self.dark = !self.dark,
                    _ => return Update::None,
                }
                Update::Rebuild
            }
            _ => Update::None,
        }
    }

    fn background(&self) -> Color {
        self.theme().bg
    }

    fn title(&self) -> Option<String> {
        Some(format!("Zelo — Hello ({})", self.clicks))
    }
}

/// Maps the label of the button under `position` onto the app's hover keys.
fn hovered_label(arena: &Arena, root: NodeId, position: Point) -> Option<&'static str> {
    let hit = hit_test(arena, root, position)?;
    let label = arena.get(hit)?.label.as_deref()?;
    match label {
        "Click me" => Some("click"),
        "Reset" => Some("reset"),
        "Light theme" | "Dark theme" => Some("theme"),
        _ => None,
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

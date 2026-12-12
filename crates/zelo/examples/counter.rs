//! Minimal Zelo app (the README example, kept compiling by CI): one button
//! wired with `El::action`, themed entirely from `Theme` tokens.
//!
//! Run with `cargo run -p zelo --example counter`.

use std::process::ExitCode;

use zelo::app::{App, AppEvent, Cx, Update, run};
use zelo::platform::WindowOptions;
use zelo::prelude::*;

/// Increment action, routed to [`Counter::on_action`] by pointer, keyboard,
/// and assistive-technology activation alike (exactly once per activation).
const ADD: ActionId = ActionId::new("counter.add");

struct Counter {
    clicks: u32,
}

impl App for Counter {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        let state = cx.state_of_key(NodeKey::path(&["counter", "add"]));
        let fill = if state.is_pressed() {
            theme.accent_active
        } else if state.is_hovered() {
            theme.accent_hover
        } else {
            theme.accent
        };
        col()
            .key("counter")
            .p(theme.space_2xl)
            .gap(theme.space_md)
            .bg(theme.bg)
            .children([
                text(format!("Clicked {} times", self.clicks))
                    .font_size(theme.font_lg)
                    .fg(theme.text),
                button("Add one")
                    .key("add")
                    .action(ADD)
                    .w(120.0)
                    .h(36.0)
                    .bg(fill)
                    .fg(theme.accent_text),
            ])
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        if action != ADD {
            return Update::None;
        }
        self.clicks = self.clicks.saturating_add(1);
        Update::Rebuild
    }

    fn background(&self) -> Color {
        Theme::dark().bg
    }
}

fn main() -> ExitCode {
    let options = WindowOptions {
        app_name: Some("Zelo Counter".to_owned()),
        min_size: Some(Size::new(420.0, 220.0)),
        menu_bar: None,
        title: "Zelo — Counter".to_owned(),
        size: Size::new(420.0, 220.0),
    };
    match run(options, Counter { clicks: 0 }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("zelo counter error: {error}");
            ExitCode::FAILURE
        }
    }
}

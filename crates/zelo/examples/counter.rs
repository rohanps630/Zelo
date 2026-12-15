//! Minimal Zelo app (the README example, kept compiling by CI): one button
//! wired with `El::action`, themed entirely from `Theme` tokens. Hover and
//! press come from `button_auto`, so the view has no interaction code of its
//! own and no fixed geometry.
//!
//! Run with `cargo run -p zelo --example counter`.

use std::process::ExitCode;

use zelo::app::{App, Cx, Update, run};
use zelo::platform::WindowOptions;
use zelo::prelude::*;

/// Increment action, routed to [`Counter::on_action`] by pointer, keyboard,
/// and assistive-technology activation alike (exactly once per activation).
const ADD: ActionId = ActionId::new("counter.add");

struct Counter {
    clicks: u32,
}

impl App for Counter {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        col()
            .p(theme.space_2xl)
            .gap(theme.space_md)
            .bg(theme.bg)
            .children([
                text(format!("Clicked {} times", self.clicks))
                    .font_size(theme.font_lg)
                    .fg(theme.text),
                button_auto(&theme, "Add one", ButtonVariant::Primary, true).action(ADD),
            ])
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
    let options = WindowOptions::new("Zelo — Counter")
        .size(420.0, 220.0)
        .min_size(420.0, 220.0);
    match run(options, Counter { clicks: 0 }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("zelo counter error: {error}");
            ExitCode::FAILURE
        }
    }
}

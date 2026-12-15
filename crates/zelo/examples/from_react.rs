//! The Zelo side of `docs/FROM_REACT.md`: the same small app as the React
//! version there — a counter button, a controlled text field, and a
//! conditional greeting — using only the current APIs (D1/D3/D5/D6).
//!
//! Run with `cargo run -p zelo --example from_react`.

use std::process::ExitCode;

use zelo::prelude::*;

/// Typed payloads a control can deliver (D1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Increment,
}

/// The whole app: counter + draft are the only state (was `useState` ×2).
#[derive(Debug)]
pub struct ReactMirrorApp {
    pub count: u32,
    pub draft: TextEdit,
}

impl ReactMirrorApp {
    #[must_use]
    pub fn new() -> Self {
        Self {
            count: 0,
            draft: TextEdit::single_line().with_label("Note"),
        }
    }
}

impl Default for ReactMirrorApp {
    fn default() -> Self {
        Self::new()
    }
}
impl App for ReactMirrorApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let greeting =
            (!self.draft.text().is_empty()).then(|| format!("Hello, {}", self.draft.text()));
        col()
            .key("root")
            .p(theme.space_xl)
            .gap(theme.space_md)
            .children([
                text(format!("Count: {}", self.count))
                    .fg(theme.text)
                    .font_size(theme.font_lg),
                button("Increment").on_press(Msg::Increment),
                self.draft.view_auto(&theme, true).w(300.0),
            ])
            .when_some(greeting, |el, message| {
                el.child(text(message).fg(theme.text_secondary))
            })
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        cx.edit_field(&mut self.draft, &event).into()
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Msg>() == Some(&Msg::Increment) {
            self.count = self.count.saturating_add(1);
        }
        Update::None // Element messages rebuild automatically (D2).
    }
}

/// Entry point; harness tests include this file as a module.
pub fn main() -> ExitCode {
    let options = WindowOptions::new("From React").size(420.0, 320.0);
    match run(options, ReactMirrorApp::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("from-react example error: {error}");
            ExitCode::FAILURE
        }
    }
}

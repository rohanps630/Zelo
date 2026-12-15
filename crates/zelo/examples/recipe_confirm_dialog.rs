//! Recipe: confirming a destructive action — a `Dialog` that traps Tab,
//! dismisses on Escape, and returns focus to the control that opened it.
//!
//! Run with `cargo run -p zelo --example recipe_confirm_dialog`.

use std::process::ExitCode;

use zelo::prelude::*;

/// Buttons in the dialog and its opener (D1 payloads).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Open,
    Confirm,
    Cancel,
}

/// One destructive action behind a confirmation dialog.
#[derive(Debug)]
pub struct ConfirmApp {
    pub dialog_open: bool,
    pub deleted: bool,
}

impl ConfirmApp {
    #[must_use]
    pub fn new() -> Self {
        Self {
            dialog_open: false,
            deleted: false,
        }
    }

    fn opener_key() -> NodeKey {
        NodeKey::path(&["root", "delete"])
    }

    /// Closes the dialog and returns focus to the opener (all close paths).
    fn close(&mut self, cx: &mut Cx<'_>) -> Update {
        self.dialog_open = false;
        let target = cx
            .arena
            .iter()
            .find(|(_, node)| node.key == Some(Self::opener_key()))
            .map(|(id, _)| id);
        cx.focus_node(target);
        Update::Rebuild
    }
}

impl Default for ConfirmApp {
    fn default() -> Self {
        Self::new()
    }
}
impl App for ConfirmApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let mut root = col()
            .key("root")
            .p(theme.space_xl)
            .gap(theme.space_md)
            .children([
                text("Settings").font_size(theme.font_lg).fg(theme.text),
                text("Your account and its data.").fg(theme.text_secondary),
            ]);
        if self.deleted {
            root = root.child(text("Account deleted.").fg(theme.danger));
        } else {
            root = root.child(button("Delete account").key("delete").on_press(Msg::Open));
        }
        if self.dialog_open {
            root = root.child(
                col()
                    .role(SemanticRole::Dialog)
                    .key("confirm")
                    .p(theme.space_lg)
                    .gap(theme.space_md)
                    .bg(theme.surface_elevated)
                    .border(1.0, theme.border_strong)
                    .radius(theme.radius_md)
                    .children([
                        text("Delete account?")
                            .font_size(theme.font_lg)
                            .fg(theme.text),
                        text("This cannot be undone.").fg(theme.text_secondary),
                        row().gap(theme.space_sm).children([
                            button("Confirm delete").on_press(Msg::Confirm),
                            button("Cancel").on_press(Msg::Cancel),
                        ]),
                    ]),
            );
        }
        root
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        // Escape inside the dialog scope arrives as Dismiss (framework).
        if matches!(event, AppEvent::Dismiss { .. }) && self.dialog_open {
            return self.close(cx);
        }
        Update::None
    }

    fn on_message(&mut self, message: WorkerMessage, cx: &mut Cx<'_>) -> Update {
        match message.downcast_ref::<Msg>() {
            Some(Msg::Open) => {
                self.dialog_open = true;
                Update::None // D2 rebuilds element messages for us.
            }
            Some(Msg::Confirm) => {
                self.deleted = true;
                self.close(cx)
            }
            Some(Msg::Cancel) => self.close(cx),
            None => Update::None,
        }
    }
}

/// Entry point; harness tests include this file as a module.
pub fn main() -> ExitCode {
    let options = WindowOptions::new("Confirm dialog").size(480.0, 360.0);
    match run(options, ConfirmApp::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("confirm example error: {error}");
            ExitCode::FAILURE
        }
    }
}

//! Recipe: form validation — two fields with required/format checks,
//! errors through `field_with`, submit disabled until valid. Errors appear
//! once a field has content or the form is submitted (Enter in a field).
//!
//! Run with `cargo run -p zelo --example recipe_form_validation`.

use std::process::ExitCode;

use zelo::prelude::*;

/// The one typed message this form emits (D1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Save,
}

/// Two-field form: name (required) and email (format), gated submit.
#[derive(Debug)]
pub struct FormApp {
    pub name: TextEdit,
    pub email: TextEdit,
    pub attempted: bool,
    pub saved: bool,
}

impl FormApp {
    #[must_use]
    pub fn new() -> Self {
        Self {
            name: TextEdit::single_line().with_label("Name"),
            email: TextEdit::single_line().with_label("Email"),
            attempted: false,
            saved: false,
        }
    }

    fn name_error(&self) -> Option<String> {
        let typed = !self.name.text().is_empty();
        (self.attempted || typed)
            .then(|| required(self.name.text()).err())
            .flatten()
    }

    fn email_error(&self) -> Option<String> {
        let typed = !self.email.text().is_empty();
        (self.attempted || typed)
            .then(|| email_basic(self.email.text()).err())
            .flatten()
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        required(self.name.text()).is_ok() && email_basic(self.email.text()).is_ok()
    }

    fn attempt(&mut self) -> Update {
        self.attempted = true;
        self.saved = self.is_valid();
        Update::Rebuild
    }
}

impl Default for FormApp {
    fn default() -> Self {
        Self::new()
    }
}
impl App for FormApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let name_error = self.name_error();
        let email_error = self.email_error();
        let mut root = col()
            .key("root")
            .p(theme.space_xl)
            .gap(theme.space_md)
            .children([
                text("Create account")
                    .font_size(theme.font_lg)
                    .fg(theme.text),
                field_with(
                    &theme,
                    "Name",
                    true,
                    self.name.view_auto(&theme, true).key("name"),
                    None,
                    name_error.as_deref(),
                ),
                field_with(
                    &theme,
                    "Email",
                    true,
                    self.email.view_auto(&theme, true).key("email"),
                    None,
                    email_error.as_deref(),
                ),
                button_auto(&theme, "Save", ButtonVariant::Primary, self.is_valid())
                    .key("save")
                    .on_press(Msg::Save),
            ]);
        if self.saved {
            root = root.child(text("Saved!").fg(theme.accent));
        }
        root
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        if matches!(event, AppEvent::KeyDown { key } if key.key == Key::Enter) {
            return self.attempt();
        }
        let name = cx.edit_field(&mut self.name, &event);
        let email = cx.edit_field(&mut self.email, &event);
        if name.changed || email.changed {
            Update::Rebuild
        } else {
            Update::None
        }
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Msg>() == Some(&Msg::Save) {
            return self.attempt();
        }
        Update::None
    }
}

/// Entry point; harness tests include this file as a module.
pub fn main() -> ExitCode {
    let options = WindowOptions::new("Form validation").size(480.0, 360.0);
    match run(options, FormApp::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("form example error: {error}");
            ExitCode::FAILURE
        }
    }
}

//! Notes: the guide app as a compiled example — a keyed text field
//! edited through `Cx::edit_text`, a keyed list, a dialog that Escape
//! dismisses through the framework, and one `Cx::after` timer.
//!
//! Run with `cargo run --example notes -p zelo`.

use zelo::app::{App, AppEvent, Cx, Update, run};
use zelo::platform::WindowOptions;
use zelo::prelude::*;

const SAVE: ActionId = ActionId::new("notes.save");
const OPEN_DIALOG: ActionId = ActionId::new("notes.open_dialog");

#[derive(Debug)]
pub struct NotesApp {
    pub draft: TextEdit,
    /// (identity, text) rows; identity keys keep focus stable on insert.
    pub notes: Vec<(u64, String)>,
    pub next_id: u64,
    pub error: Option<String>,
    pub dialog_open: bool,
    pub greeting: String,
}

impl Default for NotesApp {
    fn default() -> Self {
        Self::new()
    }
}

impl NotesApp {
    #[must_use]
    pub fn new() -> Self {
        Self {
            draft: TextEdit::single_line().with_label("Note"),
            notes: Vec::new(),
            next_id: 0,
            error: None,
            dialog_open: false,
            greeting: String::new(),
        }
    }

    fn add_note(&mut self) {
        let text = self.draft.text().trim().to_owned();
        if text.is_empty() {
            self.error = Some("Write something first".to_owned());
            return;
        }
        self.error = None;
        self.next_id += 1;
        let id = self.next_id;
        self.notes.push((id, text));
        self.draft.set_text("");
    }
}

impl App for NotesApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        // One timer: a greeting that arrives after startup.
        cx.after(std::time::Duration::from_millis(300), "greet");
    }

    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        let mut root = col()
            .key("notes")
            .p(20.0)
            .gap(12.0)
            .w(520.0)
            .child(text("Notes").font_size(22.0).fg(theme.text))
            .child(self.draft.view_auto(&theme, true).key("draft").w(320.0))
            .child(row().gap(8.0).children([
                button_auto(&theme, "Add note", ButtonVariant::Primary, true).action(SAVE),
                button_auto(&theme, "About", ButtonVariant::Secondary, true).action(OPEN_DIALOG),
            ]));
        if let Some(error) = &self.error {
            root = root.child(text(error.clone()).fg(theme.danger));
        }
        if !self.greeting.is_empty() {
            root = root.child(text(self.greeting.clone()).fg(theme.text_muted));
        }
        let mut list = col().key("list").gap(4.0);
        for (id, note) in &self.notes {
            // Keyed by stable identity: inserting at the front never
            // moves focus/state to a different logical row.
            list = list.child(text(note.clone()).key(*id).w(320.0));
        }
        root = root.child(list);
        if self.dialog_open {
            root = root.child(
                col()
                    .role(SemanticRole::Dialog)
                    .key("about")
                    .p(16.0)
                    .bg(theme.surface_elevated)
                    .border(1.0, theme.border)
                    .radius(theme.radius_md)
                    .child(text("Notes demo").fg(theme.text))
                    .child(text("Escape closes this dialog.").fg(theme.text_muted)),
            );
        }
        root
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        // Text editing by key identity only (the guide recipe).
        if cx.focused_key() == Some(NodeKey::path(&["notes", "draft"])) {
            let outcome = cx.edit_text(&mut self.draft, &event);
            if outcome.changed {
                return Update::Rebuild;
            }
        }
        if matches!(event, AppEvent::Dismiss { .. }) && self.dialog_open {
            self.dialog_open = false;
            return Update::Rebuild;
        }
        Update::None
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        match action {
            SAVE => {
                self.add_note();
                Update::Rebuild
            }
            OPEN_DIALOG => {
                self.dialog_open = true;
                Update::Rebuild
            }
            _ => Update::None,
        }
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<&str>() == Some(&"greet") {
            self.greeting = "Welcome to Notes".to_owned();
            return Update::Rebuild;
        }
        Update::None
    }
}

pub fn main() -> std::process::ExitCode {
    let options = WindowOptions {
        menu_bar: None,
        title: "Notes".to_owned(),
        size: Size::new(560.0, 420.0),
    };
    match run(options, NotesApp::new()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("notes error: {err}");
            std::process::ExitCode::FAILURE
        }
    }
}

//! Notes: the guide app as a compiled example — a text field edited
//! through `Cx::edit_field` (instance-id routing, no key path), a keyed
//! list, a dialog that Escape dismisses through the framework, and one
//! `Cx::after` timer.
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
    /// Phase 7/J13 drop-target state: a file drag is hovering, and the
    /// last dropped file's name + first line.
    pub drop_hover: bool,
    pub dropped: Option<String>,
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
            drop_hover: false,
            dropped: None,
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

    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let mut root = col()
            .key("notes")
            .p(20.0)
            .gap(12.0)
            .w(520.0)
            .child(text("Notes").font_size(22.0).fg(theme.text))
            .child(self.draft.view_auto(&theme, true).w(320.0))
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
        // J13 drop target: border/fill shift while a file drag hovers,
        // and the dropped file's name + first line land below it.
        let drop_label = if self.drop_hover {
            "Release to drop\u{2026}"
        } else {
            "Drop a text file here"
        };
        let drop_zone = col()
            .key("drop_zone")
            .p(12.0)
            .w(340.0)
            .bg(if self.drop_hover {
                theme.surface_hover
            } else {
                theme.surface
            })
            .border(1.0, theme.border_strong)
            .radius(theme.radius_md)
            .child(text(drop_label).fg(theme.text_secondary));
        root = root.child(drop_zone);
        if let Some(dropped) = &self.dropped {
            root = root.child(text(dropped.clone()).fg(theme.text_muted));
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
        // The focused field edits itself: instance-id routing means no key
        // path to keep in sync. (`focused_key` + `edit_text` still works.)
        if cx.edit_field(&mut self.draft, &event).changed {
            return Update::Rebuild;
        }
        if matches!(event, AppEvent::Dismiss { .. }) && self.dialog_open {
            self.dialog_open = false;
            return Update::Rebuild;
        }
        // J13 consumer: hover cue state, cancelled drags clear it, and a
        // drop reads the file's first line into the drop zone readout.
        match &event {
            AppEvent::HoveredFile(_) if !self.drop_hover => {
                self.drop_hover = true;
                return Update::Rebuild;
            }
            AppEvent::HoveredFileCancelled if self.drop_hover => {
                self.drop_hover = false;
                return Update::Rebuild;
            }
            AppEvent::FileDropped(path) => {
                self.drop_hover = false;
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                let first = std::fs::read_to_string(path)
                    .map(|c| {
                        c.lines()
                            .next()
                            .unwrap_or_default()
                            .chars()
                            .take(80)
                            .collect::<String>()
                    })
                    .unwrap_or_default();
                self.dropped = Some(if first.is_empty() {
                    format!("Dropped: {name}")
                } else {
                    format!("Dropped: {name} \u{2014} {first}")
                });
                return Update::Rebuild;
            }
            _ => {}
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
        app_name: Some("Notes".to_owned()),
        min_size: Some(Size::new(480.0, 360.0)),
        menu_bar: None,
        title: "Notes".to_owned(),
        size: Size::new(560.0, 420.0),
        ..WindowOptions::default()
    };
    match run(options, NotesApp::new()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("notes error: {err}");
            std::process::ExitCode::FAILURE
        }
    }
}

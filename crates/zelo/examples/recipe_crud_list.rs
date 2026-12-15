//! Recipe: a keyed CRUD list — add/edit/delete rows through typed
//! `on_press` payloads carrying the row id, with an empty state.
//!
//! Run with `cargo run -p zelo --example recipe_crud_list`.

use std::process::ExitCode;

use zelo::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: u64,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Add,
    Edit(u64),
    Delete(u64),
    SaveEdit,
    CancelEdit,
}

#[derive(Debug)]
pub struct CrudApp {
    pub rows: Vec<Row>,
    pub draft: TextEdit,
    pub editing: Option<u64>,
    next_id: u64,
}

impl CrudApp {
    #[must_use]
    pub fn new() -> Self {
        Self {
            rows: Vec::new(),
            draft: TextEdit::single_line().with_label("Todo"),
            editing: None,
            next_id: 1,
        }
    }

    fn add_from_draft(&mut self) {
        let label = self.draft.text().trim().to_owned();
        if label.is_empty() {
            return;
        }
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.rows.push(Row { id, label });
        self.draft.set_text("");
    }
}

impl Default for CrudApp {
    fn default() -> Self {
        Self::new()
    }
}
impl App for CrudApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let mut editor = row().gap(theme.space_sm).children([self
            .draft
            .view_auto(&theme, true)
            .key("draft")
            .w(260.0)]);
        editor = if self.editing.is_some() {
            editor
                .child(button("Save edit").on_press(Msg::SaveEdit))
                .child(button("Cancel edit").on_press(Msg::CancelEdit))
        } else {
            editor.child(button("Add").on_press(Msg::Add))
        };
        let mut root = col()
            .key("root")
            .p(theme.space_xl)
            .gap(theme.space_md)
            .children([
                text("Todos").font_size(theme.font_lg).fg(theme.text),
                editor,
            ]);
        if self.rows.is_empty() {
            root = root.child(text("Nothing here yet.").fg(theme.text_muted));
        }
        for item in &self.rows {
            root = root.child(
                row()
                    .key(item.id)
                    .gap(theme.space_sm)
                    .align(zelo_core::AlignItems::Center)
                    .children([
                        text(item.label.clone()).fg(theme.text),
                        button("Edit").on_press(Msg::Edit(item.id)),
                        button("Delete").on_press(Msg::Delete(item.id)),
                    ]),
            );
        }
        root
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        cx.edit_field(&mut self.draft, &event).into()
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        // Element messages rebuild automatically (D2); handlers just mutate.
        match message.downcast_ref::<Msg>() {
            Some(Msg::Add) => self.add_from_draft(),
            Some(Msg::SaveEdit) => {
                let label = self.draft.text().trim().to_owned();
                if let Some(id) = self.editing
                    && !label.is_empty()
                    && let Some(row) = self.rows.iter_mut().find(|row| row.id == id)
                {
                    row.label = label;
                }
                self.editing = None;
                self.draft.set_text("");
            }
            Some(Msg::CancelEdit) => {
                self.editing = None;
                self.draft.set_text("");
            }
            Some(Msg::Edit(id)) => {
                if let Some(row) = self.rows.iter().find(|row| row.id == *id) {
                    self.draft.set_text(row.label.clone());
                    self.editing = Some(*id);
                }
            }
            Some(Msg::Delete(id)) => {
                self.rows.retain(|row| row.id != *id);
                if self.editing == Some(*id) {
                    self.editing = None;
                    self.draft.set_text("");
                }
            }
            None => {}
        }
        Update::None
    }
}

/// Entry point; harness tests include this file as a module.
pub fn main() -> ExitCode {
    let options = WindowOptions::new("CRUD list").size(480.0, 360.0);
    match run(options, CrudApp::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("crud example error: {error}");
            ExitCode::FAILURE
        }
    }
}

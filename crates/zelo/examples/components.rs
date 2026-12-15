//! Composition without a `Component` trait (D7): the parent owns child structs,
//! each child owns its state, and every message carries its instance id. A child
//! is a plain struct with `view`/`update`, emits its own message through
//! `El::on_press`, and the parent forwards it from `on_message`.
//!
//! Run with `cargo run -p zelo --example components`.

use std::process::ExitCode;

use zelo::prelude::*;

/// A child component: owns one count.
#[derive(Debug)]
pub struct Counter {
    /// Stable instance id. Two counters share the type, never the state.
    pub id: u64,
    /// Short name used in the view and in button labels.
    pub label: &'static str,
    /// The count this instance owns.
    pub count: u32,
}

/// What a [`Counter`] can be asked to do.
///
/// The instance id travels *inside* the message, so the parent hands the same
/// message type to every counter and each one keeps to its own state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CounterMsg {
    /// Add one to the counter whose id matches.
    Increment {
        /// The counter that emitted the press.
        instance: u64,
    },
    /// Set the matching counter back to zero.
    Reset {
        /// The counter that emitted the press.
        instance: u64,
    },
}

impl Counter {
    /// A counter at zero with the given instance id and short label.
    #[must_use]
    pub fn new(id: u64, label: &'static str) -> Self {
        Self {
            id,
            label,
            count: 0,
        }
    }

    /// Builds this child's slice of the view.
    #[must_use]
    pub fn view(&self, theme: &Theme) -> El {
        col()
            .key(format!("counter-{}", self.id))
            .gap(theme.space_sm)
            .child(
                text(format!("Counter {}: {}", self.label, self.count))
                    .font_size(theme.font_lg)
                    .fg(theme.text),
            )
            .child(
                row().gap(theme.space_sm).children([
                    button_auto(
                        theme,
                        format!("Add {}", self.label),
                        ButtonVariant::Secondary,
                        true,
                    )
                    .on_press(CounterMsg::Increment { instance: self.id }),
                    button_auto(
                        theme,
                        format!("Reset {}", self.label),
                        ButtonVariant::Secondary,
                        true,
                    )
                    .on_press(CounterMsg::Reset { instance: self.id }),
                ]),
            )
    }

    /// Applies `msg` when it was addressed to this instance.
    pub fn update(&mut self, msg: &CounterMsg) {
        match msg {
            CounterMsg::Increment { instance } if *instance == self.id => {
                self.count = self.count.saturating_add(1);
            }
            CounterMsg::Reset { instance } if *instance == self.id => {
                self.count = 0;
            }
            _ => {}
        }
    }
}

/// One todo row.
#[derive(Debug)]
pub struct Todo {
    /// Stable row id, used as the reconciliation key and in the message.
    pub id: u64,
    /// Row text.
    pub text: String,
}

/// A child component: owns a list of todos.
#[derive(Debug)]
pub struct TodoList {
    /// Stable instance id.
    pub id: u64,
    /// Rows, in display order.
    pub items: Vec<Todo>,
    /// Next row id to hand out.
    pub next_id: u64,
}

/// What a [`TodoList`] can be asked to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TodoMsg {
    /// Append a row to the matching list.
    Add {
        /// The list that emitted the press.
        instance: u64,
    },
    /// Remove one row from the matching list.
    Delete {
        /// The list that emitted the press.
        instance: u64,
        /// The row to remove.
        row: u64,
    },
}

impl TodoList {
    /// A list seeded with two rows.
    #[must_use]
    pub fn new(id: u64) -> Self {
        Self {
            id,
            items: vec![
                Todo {
                    id: 1,
                    text: "Read the composition example".to_owned(),
                },
                Todo {
                    id: 2,
                    text: "Delete the right row".to_owned(),
                },
            ],
            next_id: 3,
        }
    }

    /// Builds this child's slice of the view.
    #[must_use]
    pub fn view(&self, theme: &Theme) -> El {
        let mut list = col()
            .key(format!("todo-{}", self.id))
            .gap(theme.space_sm)
            .child(text("Todo list").font_size(theme.font_lg).fg(theme.text));
        for item in &self.items {
            list = list.child(
                row().key(item.id).gap(theme.space_sm).children([
                    text(item.text.clone()).fg(theme.text),
                    button_auto(
                        theme,
                        format!("Delete {}", item.id),
                        ButtonVariant::Secondary,
                        true,
                    )
                    .on_press(TodoMsg::Delete {
                        instance: self.id,
                        row: item.id,
                    }),
                ]),
            );
        }
        list.child(
            row().child(
                button_auto(theme, "Add todo", ButtonVariant::Secondary, true)
                    .on_press(TodoMsg::Add { instance: self.id }),
            ),
        )
    }

    /// Applies `msg` when it was addressed to this instance.
    pub fn update(&mut self, msg: &TodoMsg) {
        match msg {
            TodoMsg::Add { instance } if *instance == self.id => {
                let id = self.next_id;
                self.next_id = self.next_id.saturating_add(1);
                self.items.push(Todo {
                    id,
                    text: format!("Todo {id}"),
                });
            }
            TodoMsg::Delete { instance, row } if *instance == self.id => {
                self.items.retain(|item| item.id != *row);
            }
            _ => {}
        }
    }
}

/// The parent app: owns two [`Counter`] children and one [`TodoList`].
#[derive(Debug)]
pub struct ComponentsApp {
    /// Two counters of the same type, each with its own id.
    pub counters: [Counter; 2],
    /// One todo list.
    pub todos: TodoList,
}

impl ComponentsApp {
    /// A parent with counters A and B and one seeded todo list.
    #[must_use]
    pub fn new() -> Self {
        Self {
            counters: [Counter::new(1, "A"), Counter::new(2, "B")],
            todos: TodoList::new(1),
        }
    }
}

impl Default for ComponentsApp {
    fn default() -> Self {
        Self::new()
    }
}
impl App for ComponentsApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col()
            .key("composition-root")
            .p(theme.space_xl)
            .gap(theme.space_lg)
            .bg(theme.bg)
            .child(
                text("Composition")
                    .font_size(theme.font_heading)
                    .fg(theme.text),
            )
            .child(
                row()
                    .gap(theme.space_2xl)
                    .children(self.counters.iter().map(|counter| counter.view(&theme))),
            )
            .child(self.todos.view(&theme))
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if let Some(msg) = message.downcast_ref::<CounterMsg>() {
            // Every counter sees the message; each ignores a foreign id.
            for counter in &mut self.counters {
                counter.update(msg);
            }
        } else if let Some(msg) = message.downcast_ref::<TodoMsg>() {
            self.todos.update(msg);
        }
        // Element messages rebuild automatically (D2), so `None` is enough.
        Update::None
    }
}

/// Entry point; the harness test includes this file as a module.
pub fn main() -> ExitCode {
    let options = WindowOptions::new("Zelo — Composition")
        .size(720.0, 520.0)
        .min_size(480.0, 360.0);
    match run(options, ComponentsApp::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("zelo components error: {error}");
            ExitCode::FAILURE
        }
    }
}

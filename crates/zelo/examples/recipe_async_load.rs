//! Recipe: async load states over a `TaskSlot` — idle/loading/error/empty/
//! data, with a fake fetch delivered by `after_tagged` AND by
//! `TaskSlot::spawn` (both styles); cancellation drops the late result.
//!
//! Run with `cargo run -p zelo --example recipe_async_load`.

use std::process::ExitCode;
use std::time::Duration;

use zelo::prelude::*;

/// What the screen shows: every async load is one of these five states.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadState {
    Idle,
    Loading,
    Ready(Vec<String>),
    Empty,
    Failed(String),
}

/// Buttons (element messages, D1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Load,
    SpawnLoad,
    LoadEmpty,
    Fail,
    Cancel,
}

/// The fake fetch's completion (a timer message, not an element message).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchMsg {
    Done(Result<Vec<String>, String>),
}

/// Owns one fetch at a time; `begin` supersedes, `cancel` drops late results.
#[derive(Debug)]
pub struct AsyncApp {
    pub slot: TaskSlot,
    pub state: LoadState,
}

impl AsyncApp {
    #[must_use]
    pub fn new() -> Self {
        Self {
            slot: TaskSlot::new(),
            state: LoadState::Idle,
        }
    }

    fn start_spawn(&mut self, cx: &mut Cx<'_>) {
        self.state = LoadState::Loading;
        let spawned = self.slot.spawn(cx, async {
            FetchMsg::Done(Ok(vec!["alpha".to_owned(), "beta".to_owned()]))
        });
        if let Err(code) = spawned {
            self.state = LoadState::Failed(format!("spawn failed: {}", code.code()));
        }
    }

    fn start(&mut self, cx: &mut Cx<'_>, outcome: Result<Vec<String>, String>) {
        let token = self.slot.begin();
        self.state = LoadState::Loading;
        // A real app would send from a worker with `send_tagged(&token, ..)`
        // instead; the tagged timer exercises the same stale-drop path.
        cx.after_tagged(&token, Duration::from_millis(300), FetchMsg::Done(outcome));
    }
}

impl Default for AsyncApp {
    fn default() -> Self {
        Self::new()
    }
}
impl App for AsyncApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let mut status = match &self.state {
            LoadState::Idle => text("Idle").fg(theme.text_secondary),
            LoadState::Loading => text("Loading…").fg(theme.text_secondary),
            LoadState::Ready(items) => text(format!("{} items loaded", items.len())).fg(theme.text),
            LoadState::Empty => text("Nothing returned.").fg(theme.text_muted),
            LoadState::Failed(error) => text(error.clone()).fg(theme.danger),
        };
        if let LoadState::Ready(items) = &self.state {
            let mut list = col().key("items").gap(theme.space_xs);
            for item in items {
                list = list.child(text(item.clone()).fg(theme.text));
            }
            status = status.child(list);
        }
        col()
            .key("root")
            .p(theme.space_xl)
            .gap(theme.space_md)
            .children([
                text("Async load").font_size(theme.font_lg).fg(theme.text),
                status,
                row().gap(theme.space_sm).children([
                    button("Load").on_press(Msg::Load),
                    button("Load (spawn)").on_press(Msg::SpawnLoad),
                    button("Load empty").on_press(Msg::LoadEmpty),
                    button("Fail").on_press(Msg::Fail),
                    button("Cancel").on_press(Msg::Cancel),
                ]),
            ])
    }

    fn on_message(&mut self, message: WorkerMessage, cx: &mut Cx<'_>) -> Update {
        if let Some(msg) = message.downcast_ref::<Msg>() {
            match msg {
                Msg::Load => self.start(cx, Ok(vec!["alpha".to_owned(), "beta".to_owned()])),
                Msg::SpawnLoad => self.start_spawn(cx),
                Msg::LoadEmpty => self.start(cx, Ok(Vec::new())),
                Msg::Fail => self.start(cx, Err("network unreachable".to_owned())),
                Msg::Cancel => {
                    self.slot.cancel();
                    self.state = LoadState::Idle;
                }
            }
            // Element messages rebuild automatically (D2).
            return Update::None;
        }
        if let Some(FetchMsg::Done(outcome)) = message.downcast_ref::<FetchMsg>() {
            self.state = match outcome {
                Ok(items) if items.is_empty() => LoadState::Empty,
                Ok(items) => LoadState::Ready(items.clone()),
                Err(error) => LoadState::Failed(error.clone()),
            };
            // Timer messages keep explicit semantics: rebuild by hand.
            return Update::Rebuild;
        }
        Update::None
    }
}

/// Entry point; harness tests include this file as a module.
pub fn main() -> ExitCode {
    let options = WindowOptions::new("Async load").size(480.0, 360.0);
    match run(options, AsyncApp::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("async example error: {error}");
            ExitCode::FAILURE
        }
    }
}

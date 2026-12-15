//! Recipe: three-screen navigation — `Screen` enum (from the reference
//! app), back/forward history, opener focus restore, Alt+Left/Right.
use std::process::ExitCode;
use zelo::prelude::*;

/// The three screens; discriminants double as history indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home = 0,
    Detail = 1,
    Settings = 2,
}
impl Screen {
    fn primary_key(self) -> NodeKey {
        NodeKey::path(&["root", NAMES[self as usize], LOCALS[self as usize]])
    }
}
const NAMES: [&str; 3] = ["home", "detail", "settings"];
const TITLES: [&str; 3] = ["Home", "Detail", "Settings"];
const LABELS: [&str; 3] = ["Open detail", "Open settings", "Done"];
const LOCALS: [&str; 3] = ["open-detail", "open-settings", "done"];
/// Navigation payloads; `Go` carries the opener's key for focus return.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Go(Screen, NodeKey),
    Back,
    Forward,
}
/// History plus per-screen return-focus, landed via the pending pattern.
#[derive(Debug)]
pub struct NavApp {
    pub screen: Screen,
    pub back_stack: Vec<Screen>,
    pub forward_stack: Vec<Screen>,
    return_focus: [Option<NodeKey>; 3],
    pending_focus: Option<NodeKey>,
}
impl NavApp {
    #[must_use]
    pub fn new() -> Self {
        Self {
            screen: Screen::Home,
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            return_focus: [None; 3],
            pending_focus: Some(Screen::Home.primary_key()),
        }
    }
    fn go(&mut self, to: Screen, opener: NodeKey) {
        self.return_focus[self.screen as usize] = Some(opener);
        self.back_stack.push(self.screen);
        self.forward_stack.clear();
        self.screen = to;
        self.pending_focus = Some(to.primary_key());
    }
    fn step(&mut self, backwards: bool) {
        let (from, to) = if backwards {
            (&mut self.back_stack, &mut self.forward_stack)
        } else {
            (&mut self.forward_stack, &mut self.back_stack)
        };
        let Some(target) = from.pop() else { return };
        to.push(self.screen);
        self.screen = target;
        self.pending_focus =
            Some(self.return_focus[target as usize].unwrap_or_else(|| target.primary_key()));
    }
    fn screen_view(&self, theme: &Theme) -> El {
        let i = self.screen as usize;
        let msg = match self.screen {
            Screen::Home => Msg::Go(Screen::Detail, self.screen.primary_key()),
            Screen::Detail => Msg::Go(Screen::Settings, self.screen.primary_key()),
            Screen::Settings => Msg::Back,
        };
        col().key(NAMES[i]).children([
            text(TITLES[i]).font_size(theme.font_lg).fg(theme.text),
            button(LABELS[i]).key(LOCALS[i]).on_press(msg),
        ])
    }
}

impl Default for NavApp {
    fn default() -> Self {
        Self::new()
    }
}
impl App for NavApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col()
            .key("root")
            .p(theme.space_xl)
            .gap(theme.space_md)
            .children([
                self.screen_view(&theme),
                row().key("nav").gap(theme.space_sm).children([
                    button("Back")
                        .key("nav-back")
                        .disabled(self.back_stack.is_empty())
                        .on_press(Msg::Back),
                    button("Forward")
                        .key("nav-fwd")
                        .disabled(self.forward_stack.is_empty())
                        .on_press(Msg::Forward),
                ]),
            ])
    }
    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::KeyDown { key } = event
            && key.modifiers.alt
        {
            match key.key {
                Key::ArrowLeft => {
                    self.step(true);
                    Update::Rebuild
                }
                Key::ArrowRight => {
                    self.step(false);
                    Update::Rebuild
                }
                _ => Update::None,
            }
        } else {
            Update::None
        }
    }
    fn on_tick(&mut self, _dt: f32, cx: &mut Cx<'_>) -> Update {
        // Land the pending focus once the arrived screen has mounted.
        let Some(key) = self.pending_focus else {
            return Update::None;
        };
        let target = cx
            .arena
            .iter()
            .find(|(_, node)| node.key == Some(key))
            .map(|(id, _)| id);
        let Some(target) = target else {
            return Update::None;
        };
        cx.focus_node(Some(target));
        self.pending_focus = None;
        Update::Rebuild
    }
    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        match message.downcast_ref::<Msg>() {
            Some(Msg::Go(to, opener)) => self.go(*to, *opener),
            Some(Msg::Back) => self.step(true),
            Some(Msg::Forward) => self.step(false),
            None => {}
        }
        Update::None // D2 rebuilds element messages.
    }
}
/// Entry point; harness tests include this file as a module.
pub fn main() -> ExitCode {
    let options = WindowOptions::new("Navigation").size(480.0, 360.0);
    if let Err(error) = run(options, NavApp::new()) {
        eprintln!("navigation example error: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

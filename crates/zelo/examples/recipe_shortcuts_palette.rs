//! Recipe: app-wide shortcuts (`Keymap` in `init`) plus a command palette
//! (filter, arrows, Enter, Escape), distilled from the reference app.
use std::process::ExitCode;
use zelo::prelude::*;
const OPEN_PALETTE: ActionId = ActionId::new("palette.open");
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteCommand {
    Increment,
    ResetCount,
}
const ALL_COMMANDS: [PaletteCommand; 2] = [PaletteCommand::Increment, PaletteCommand::ResetCount];
const TITLES: [&str; 2] = ["Increment count", "Reset count"];
#[must_use]
pub fn palette_commands(query: &str) -> Vec<PaletteCommand> {
    let needle = query.trim().to_lowercase();
    ALL_COMMANDS
        .into_iter()
        .filter(|c| needle.is_empty() || TITLES[*c as usize].to_lowercase().contains(&needle))
        .collect()
}
#[derive(Debug)]
pub struct PaletteApp {
    pub count: u32,
    pub palette_open: bool,
    pub query: TextEdit,
    pub active: usize,
}
impl PaletteApp {
    #[must_use]
    pub fn new() -> Self {
        Self {
            count: 0,
            palette_open: false,
            query: TextEdit::single_line().with_label("Command search"),
            active: 0,
        }
    }
    fn run(&mut self, command: PaletteCommand) -> Update {
        self.palette_open = false;
        match command {
            PaletteCommand::Increment => self.count = self.count.saturating_add(1),
            PaletteCommand::ResetCount => self.count = 0,
        }
        Update::Rebuild
    }
    fn move_active(&mut self, delta: i32) -> Update {
        let len = palette_commands(self.query.text()).len();
        let next = (self.active as i32 + delta).clamp(0, len.saturating_sub(1) as i32);
        self.active = next as usize;
        Update::Rebuild
    }
}
impl Default for PaletteApp {
    fn default() -> Self {
        Self::new()
    }
}
impl App for PaletteApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        cx.keymap
            .bind(None, KeyChord::primary(Key::Character('k')), OPEN_PALETTE);
    }
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let mut root = col()
            .key("root")
            .p(theme.space_xl)
            .gap(theme.space_md)
            .children([
                text(format!("Count: {}", self.count)).fg(theme.text),
                row().gap(theme.space_sm).children([
                    button("Increment").on_press(PaletteCommand::Increment),
                    button_auto(&theme, "Open commands", ButtonVariant::Secondary, true)
                        .action(OPEN_PALETTE),
                ]),
            ]);
        if self.palette_open {
            let rows: Vec<El> = palette_commands(self.query.text())
                .iter()
                .enumerate()
                .map(|(index, command)| {
                    let fill = if index == self.active {
                        theme.surface_hover
                    } else {
                        theme.surface
                    };
                    button(TITLES[*command as usize])
                        .key(TITLES[*command as usize])
                        .bg(fill)
                        .on_press(*command)
                })
                .collect();
            let panel = col()
                .role(SemanticRole::Dialog)
                .key("palette")
                .gap(theme.space_xs)
                .child(self.query.view_auto(&theme, true).key("query").w(320.0))
                .children(rows);
            root = root.child(panel);
        }
        root
    }
    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        if action == OPEN_PALETTE {
            self.palette_open = true;
            self.query.set_text("");
            self.active = 0;
            Update::Rebuild
        } else {
            Update::None
        }
    }
    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        match message.downcast_ref::<PaletteCommand>() {
            Some(command) => self.run(*command),
            None => Update::None,
        }
    }
    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        match &event {
            AppEvent::Dismiss { .. } if self.palette_open => {
                self.palette_open = false;
                return Update::Rebuild;
            }
            AppEvent::KeyDown { key } | AppEvent::KeyRepeat { key } if self.palette_open => {
                match key.key {
                    Key::ArrowDown => return self.move_active(1),
                    Key::ArrowUp => return self.move_active(-1),
                    Key::Enter => {
                        let commands = palette_commands(self.query.text());
                        return match commands.get(self.active).copied() {
                            Some(command) => self.run(command),
                            None => Update::None,
                        };
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if self.palette_open {
            let outcome = cx.edit_field(&mut self.query, &event);
            if outcome.changed {
                self.active = 0;
                return Update::Rebuild;
            }
        }
        Update::None
    }
}
pub fn main() -> ExitCode {
    let options = WindowOptions::new("Shortcuts palette").size(480.0, 360.0);
    if let Err(error) = run(options, PaletteApp::new()) {
        eprintln!("palette example error: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

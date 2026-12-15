//! Recipe: persisting settings — a System/Light/Dark theme choice plus a
//! text setting saved to a plain-text `key=value` file at a caller-given
//! path (std only). System follows the OS via `ThemeChanged`; load
//! failures fall back to defaults; `on_diagnostic` logs with `eprintln!`.
//! Run with `cargo run -p zelo --example recipe_settings_persist`.
use std::path::PathBuf;
use std::process::ExitCode;
use zelo::prelude::*;

/// Buttons: cycle the theme mode, or persist both settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    CycleTheme,
    Save,
}

/// Theme preference: follow the OS, or pin light/dark (B1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
    fn cycled(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }
    fn file_value(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}
/// Theme + name settings backed by one `key=value` text file.
#[derive(Debug)]
pub struct SettingsApp {
    pub path: PathBuf,
    pub mode: ThemeMode,
    pub os_dark: bool,
    pub name: TextEdit,
    pub saved: bool,
}
impl SettingsApp {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        let mut app = Self {
            path,
            mode: ThemeMode::System,
            os_dark: true,
            name: TextEdit::single_line().with_label("Name"),
            saved: false,
        };
        app.load();
        app
    }
    fn load(&mut self) {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return;
        };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key {
                "theme" => {
                    self.mode = match value {
                        "light" => ThemeMode::Light,
                        "dark" => ThemeMode::Dark,
                        _ => ThemeMode::System,
                    };
                }
                "name" => self.name.set_text(value),
                _ => {}
            }
        }
    }
    fn save(&mut self) {
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let body = format!(
            "theme={}\nname={}\n",
            self.mode.file_value(),
            self.name.text()
        );
        match std::fs::write(&self.path, body) {
            Ok(()) => self.saved = true,
            Err(error) => eprintln!("settings save failed: {error}"),
        }
    }
}
impl SettingsApp {
    /// Effective appearance for the current mode + OS report.
    #[must_use]
    pub fn effective_dark(&self) -> bool {
        match self.mode {
            ThemeMode::System => self.os_dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        }
    }
}
impl App for SettingsApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        self.os_dark = cx.prefers_dark();
    }
    fn theme(&self) -> Theme {
        Theme::for_dark(self.effective_dark())
    }
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let mut root = col()
            .key("root")
            .p(theme.space_xl)
            .gap(theme.space_md)
            .children([
                text("Settings").font_size(theme.font_lg).fg(theme.text),
                self.name.view_auto(&theme, true).key("name").w(300.0),
                row().gap(theme.space_sm).children([
                    button(format!("Theme: {}", self.mode.label())).on_press(Msg::CycleTheme),
                    button("Save").on_press(Msg::Save),
                ]),
            ]);
        if self.saved {
            root = root.child(text("Saved.").fg(theme.accent));
        }
        root
    }
    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        if let AppEvent::ThemeChanged(dark) = event {
            self.os_dark = dark;
            // Only System mode tracks the OS; pinned modes ignore it.
            return if self.mode == ThemeMode::System {
                Update::Rebuild
            } else {
                Update::None
            };
        }
        cx.edit_field(&mut self.name, &event).into()
    }
    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        // Element messages rebuild automatically (D2).
        match message.downcast_ref::<Msg>() {
            Some(Msg::CycleTheme) => self.mode = self.mode.cycled(),
            Some(Msg::Save) => self.save(),
            None => {}
        }
        Update::None
    }
    fn on_diagnostic(&mut self, diagnostic: &Diagnostic, _cx: &mut Cx<'_>) {
        eprintln!("diagnostic: {diagnostic}");
    }
}
/// Entry point; harness tests include this file as a module.
pub fn main() -> ExitCode {
    let path = PathBuf::from("settings.txt");
    let options = WindowOptions::new("Settings").size(480.0, 320.0);
    match run(options, SettingsApp::new(path)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("settings example error: {error}");
            ExitCode::FAILURE
        }
    }
}

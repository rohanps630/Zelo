//! Recipe: persisting settings — a theme toggle plus a text setting saved
//! to a plain-text `key=value` file at a caller-given path (std only, no
//! serialization dependency). Load failures fall back to defaults;
//! `on_diagnostic` logs every runtime diagnostic with `eprintln!`.
//! Run with `cargo run -p zelo --example recipe_settings_persist`.
use std::path::PathBuf;
use std::process::ExitCode;
use zelo::prelude::*;

/// Buttons: flip the theme in memory, or persist both settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    ToggleTheme,
    Save,
}
/// Theme + name settings backed by one `key=value` text file.
#[derive(Debug)]
pub struct SettingsApp {
    pub path: PathBuf,
    pub dark: bool,
    pub name: TextEdit,
    pub saved: bool,
}
impl SettingsApp {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        let mut app = Self {
            path,
            dark: true,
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
                "theme" => self.dark = value == "dark",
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
            if self.dark { "dark" } else { "light" },
            self.name.text()
        );
        match std::fs::write(&self.path, body) {
            Ok(()) => self.saved = true,
            Err(error) => eprintln!("settings save failed: {error}"),
        }
    }
}
impl App for SettingsApp {
    fn theme(&self) -> Theme {
        if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        }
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
                    button("Toggle theme").on_press(Msg::ToggleTheme),
                    button("Save").on_press(Msg::Save),
                ]),
            ]);
        if self.saved {
            root = root.child(text("Saved.").fg(theme.accent));
        }
        root
    }
    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        cx.edit_field(&mut self.name, &event).into()
    }
    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        // Element messages rebuild automatically (D2).
        match message.downcast_ref::<Msg>() {
            Some(Msg::ToggleTheme) => self.dark = !self.dark,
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

//! Recipe: i18n + RTL — a `Strings` table per locale, chosen at startup
//! and switchable at runtime with no new dependency. Arabic sets
//! `text_direction(Rtl)` on the root so rows mirror; text shaping and
//! caret geometry are bidi-correct in the engine (see LIMITATIONS rows).
//! Run with `cargo run -p zelo --example recipe_i18n`.

use std::process::ExitCode;

use zelo::prelude::*;

/// UI strings for one locale; add a field here per new string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strings {
    pub title: &'static str,
    pub name_label: &'static str,
    pub save: &'static str,
    pub saved: &'static str,
}

pub const EN: Strings = Strings {
    title: "Settings",
    name_label: "Name",
    save: "Save",
    saved: "Saved.",
};
pub const DE: Strings = Strings {
    title: "Einstellungen und Kontodaten",
    name_label: "Name",
    save: "Speichern",
    saved: "Gespeichert.",
};
pub const AR: Strings = Strings {
    title: "الإعدادات",
    name_label: "الاسم",
    save: "حفظ",
    saved: "تم الحفظ.",
};

/// The three locales the switcher offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locale {
    En,
    De,
    Ar,
}

impl Locale {
    #[must_use]
    pub const fn strings(self) -> Strings {
        match self {
            Self::En => EN,
            Self::De => DE,
            Self::Ar => AR,
        }
    }
    fn direction(self) -> Direction {
        match self {
            Self::Ar => Direction::Rtl,
            _ => Direction::Ltr,
        }
    }
}

/// Switch-locale payload (D1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    SetLocale(Locale),
    Save,
}

/// Strings are read from `locale` at view time; nothing is cached.
#[derive(Debug)]
pub struct I18nApp {
    pub locale: Locale,
    pub name: TextEdit,
    pub saved: bool,
}

impl I18nApp {
    #[must_use]
    pub fn new() -> Self {
        Self {
            locale: Locale::En,
            name: TextEdit::single_line(),
            saved: false,
        }
    }
    fn strings(&self) -> Strings {
        self.locale.strings()
    }
}

impl Default for I18nApp {
    fn default() -> Self {
        Self::new()
    }
}

impl App for I18nApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let strings = self.strings();
        let mut root = col()
            .key("root")
            .p(theme.space_xl)
            .gap(theme.space_md)
            .text_direction(self.locale.direction())
            .children([
                text(strings.title).font_size(theme.font_lg).fg(theme.text),
                field_with(
                    &theme,
                    strings.name_label,
                    false,
                    self.name.view_auto(&theme, true).key("name"),
                    None,
                    None,
                ),
                row().gap(theme.space_sm).children([
                    button("English").on_press(Msg::SetLocale(Locale::En)),
                    button("Deutsch").on_press(Msg::SetLocale(Locale::De)),
                    button("العربية").on_press(Msg::SetLocale(Locale::Ar)),
                ]),
                button(strings.save).on_press(Msg::Save),
            ]);
        if self.saved {
            root = root.child(text(strings.saved).fg(theme.accent));
        }
        root
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        cx.edit_field(&mut self.name, &event).into()
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        // Element messages rebuild automatically (D2).
        match message.downcast_ref::<Msg>() {
            Some(Msg::SetLocale(locale)) => self.locale = *locale,
            Some(Msg::Save) => self.saved = true,
            None => {}
        }
        Update::None
    }
}

/// Entry point; harness tests include this file as a module.
pub fn main() -> ExitCode {
    let options = WindowOptions::new("i18n").size(480.0, 360.0);
    match run(options, I18nApp::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("i18n example error: {error}");
            ExitCode::FAILURE
        }
    }
}

//! Typing into the catalog's three text fields, and nothing else.
//!
//! The focused field is identified by the label it paints, which is exactly what
//! `Cx::focused_label` reports, so editing never needs a per-frame node lookup.
//! Everything a desktop field owes the user lives here: grapheme-safe movement,
//! selection, word jumps, undo/redo, and clipboard copy/cut/paste.

use zelo_kit::TextEdit;

use super::{Catalog, labels};
use crate::app::{AppEvent, Cx, Update};

/// One of the catalog's editable fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Filter,
    Name,
    Notes,
    ButtonLabel,
    Palette,
    SampleText,
    BadgeText,
    ToastMsg,
    OverviewName,
    OverviewEmail,
}

impl Catalog {
    /// Field holding keyboard focus, if any.
    pub(super) fn focused_field(&self, cx: &Cx<'_>) -> Option<Field> {
        match cx.focused_label().as_deref()? {
            labels::FILTER => Some(Field::Filter),
            labels::INPUT => Some(Field::Name),
            labels::AREA => Some(Field::Notes),
            labels::BUTTON_TEXT_FIELD => Some(Field::ButtonLabel),
            labels::PALETTE_FIELD => Some(Field::Palette),
            labels::SAMPLE_TEXT => Some(Field::SampleText),
            labels::BADGE_TEXT => Some(Field::BadgeText),
            labels::TOAST_MSG => Some(Field::ToastMsg),
            labels::OV_NAME | "Full name" => Some(Field::OverviewName),
            labels::OV_EMAIL | "Email" => Some(Field::OverviewEmail),
            _ => None,
        }
    }

    fn field(&mut self, field: Field) -> &mut TextEdit {
        match field {
            Field::Filter => &mut self.filter,
            Field::Name => &mut self.input,
            Field::Notes => &mut self.area,
            Field::ButtonLabel => &mut self.btn_text,
            Field::Palette => &mut self.palette_query,
            Field::SampleText => &mut self.pg_sample,
            Field::BadgeText => &mut self.pg_badge,
            Field::ToastMsg => &mut self.pg_toast,
            Field::OverviewName => &mut self.ov_name,
            Field::OverviewEmail => &mut self.ov_email,
        }
    }

    /// Routes typed text and editing keys to the focused field.
    pub(super) fn type_into_focus(&mut self, event: &AppEvent, cx: &mut Cx<'_>) -> Update {
        let Some(field) = self.focused_field(cx) else {
            return Update::None;
        };
        let multiline = field == Field::Notes;
        match event {
            AppEvent::Text(text) => self.field(field).insert(text),
            AppEvent::ImePreedit { text, cursor } => {
                self.field(field).set_preedit(text.as_deref(), *cursor)
            }
            AppEvent::KeyDown { key } if key.key == zelo_core::Key::Enter && multiline => {
                self.field(field).insert("\n");
            }
            AppEvent::KeyDown { key } if key.key == zelo_core::Key::Enter => {
                return Update::None;
            }
            AppEvent::KeyDown { key } => return self.edit_key(field, *key, cx),
            _ => return Update::None,
        }
        self.note_edit(field);
        Update::Rebuild
    }

    /// Applies one editing key to `field`.
    fn edit_key(&mut self, field: Field, key: zelo_core::KeyChord, _cx: &mut Cx<'_>) -> Update {
        use zelo_core::Key;
        let multiline = field == Field::Notes;
        match key.key {
            Key::Backspace => {
                if key.modifiers.alt || key.modifiers.ctrl {
                    self.field(field).delete_word_backward();
                } else {
                    self.field(field).backspace();
                }
            }
            Key::Delete => self.field(field).delete_forward(),
            Key::ArrowLeft => {
                if key.modifiers.meta {
                    self.field(field).move_line_start(key.modifiers.shift);
                } else if key.modifiers.alt || key.modifiers.ctrl {
                    self.field(field).move_word_left(key.modifiers.shift);
                } else {
                    self.field(field).move_left(key.modifiers.shift);
                }
            }
            Key::ArrowRight => {
                if key.modifiers.meta {
                    self.field(field).move_line_end(key.modifiers.shift);
                } else if key.modifiers.alt || key.modifiers.ctrl {
                    self.field(field).move_word_right(key.modifiers.shift);
                } else {
                    self.field(field).move_right(key.modifiers.shift);
                }
            }
            Key::ArrowUp if multiline => {
                self.field(field).move_line_up(key.modifiers.shift);
            }
            Key::ArrowDown if multiline => {
                self.field(field).move_line_down(key.modifiers.shift);
            }
            Key::Home => self.field(field).move_line_start(key.modifiers.shift),
            Key::End => self.field(field).move_line_end(key.modifiers.shift),
            Key::Character('a') if key.modifiers.meta || key.modifiers.ctrl => {
                self.field(field).select_all();
            }
            Key::Character('c') if key.modifiers.meta || key.modifiers.ctrl => {
                if let Some(copied) = self.field(field).copy_text() {
                    let _ = _cx.clipboard.set(&copied);
                }
                return Update::None;
            }
            Key::Character('x') if key.modifiers.meta || key.modifiers.ctrl => {
                let Some(cut) = self.field(field).cut_text() else {
                    return Update::None;
                };
                let _ = _cx.clipboard.set(&cut);
                self.note_edit(field);
                return Update::Rebuild;
            }
            Key::Character('v') if key.modifiers.meta || key.modifiers.ctrl => {
                let Ok(pasted) = _cx.clipboard.get() else {
                    return Update::None;
                };
                if pasted.is_empty() {
                    return Update::None;
                }
                self.field(field).paste(&pasted);
            }
            Key::Character('z') if key.modifiers.meta || key.modifiers.ctrl => {
                if key.modifiers.shift {
                    self.field(field).redo();
                } else {
                    self.field(field).undo();
                }
            }
            _ => return Update::None,
        }
        self.note_edit(field);
        Update::Rebuild
    }

    /// Keeps the sidebar list pinned to its first match while a query is typed.
    fn note_edit(&mut self, field: Field) {
        if field == Field::Filter {
            self.sidebar_scroll.scroll_to_start();
        }
        if field == Field::Palette {
            self.palette_active = 0;
        }
        if field == Field::OverviewName {
            self.ov_name_err = None;
        }
        if field == Field::OverviewEmail {
            self.ov_email_err = None;
        }
        // A long single-line value shifts its well so the caret stays visible.
        let width = if field == Field::Filter { 220.0 } else { 260.0 };
        self.field(field).scroll_caret_into_view(width);
    }
}

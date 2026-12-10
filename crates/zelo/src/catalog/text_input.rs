//! Typing into the catalog's text fields, and nothing else.
//!
//! Editing mechanics live in `Cx::edit_text` + `TextEdit::handle_key`
//! (one shared key map); this module only decides *which* field is
//! focused and keeps side effects (filter pinning, palette reset,
//! clipboard-error toast) in sync — caret scrolling is the facade's
//! measured path. Field identity in
//! the catalog is still label-based by construction (each field's
//! `TextEdit` carries a unique label, and the catalog keys no ancestors
//! — see RUNLOG T27 deviation); the reusable key-based pattern is the
//! guide recipe (`Cx::focused_key` + `Cx::edit_text`).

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

    /// Routes typed text and editing keys to the focused field via the
    /// shared edit handler. Clipboard failures surface as a toast
    /// instead of being discarded.
    pub(super) fn type_into_focus(&mut self, event: &AppEvent, cx: &mut Cx<'_>) -> Update {
        let Some(field) = self.focused_field(cx) else {
            return Update::None;
        };
        let outcome = {
            let edit = self.field(field);
            cx.edit_text(edit, event)
        };
        if let Some(error) = &outcome.error {
            self.show_toast(error);
        }
        if outcome.changed {
            self.note_edit(field);
        }
        if outcome.handled || outcome.changed || outcome.error.is_some() {
            Update::Rebuild
        } else {
            Update::None
        }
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
        // Caret scrolling needs no per-field width here any more:
        // `Cx::edit_text` scrolls by measured width against the
        // field's laid-out inner width (T27d).
    }
}

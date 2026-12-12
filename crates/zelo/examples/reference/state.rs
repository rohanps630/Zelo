//! Reference application state and reducers.
//!
//! Everything the screens show is app-owned state here: form fields,
//! the record set and its sort/selection, overlay open flags, the
//! theme, and the background-task panel (whose `TaskSlot` is dropped
//! when the screen unmounts — cancel-on-unmount, see
//! `docs/APP_LIFECYCLE.md`). Views live in `screens.rs`; headless
//! journeys in `journeys.rs`.

use std::time::Duration;

use zelo::prelude::*;

use super::panel::TaskPanel;

pub const OPEN_PALETTE: ActionId = ActionId::new("reference.open_palette");
pub const SAVE_SETTINGS: ActionId = ActionId::new("reference.save_settings");
pub const SORT_NAME: ActionId = ActionId::new("reference.sort_name");
pub const SORT_SIZE: ActionId = ActionId::new("reference.sort_size");
pub const SORT_KIND: ActionId = ActionId::new("reference.sort_kind");
pub const DELETE_RECORD: ActionId = ActionId::new("reference.delete_record");
pub const CONFIRM_DELETE: ActionId = ActionId::new("reference.confirm_delete");
pub const CANCEL_DELETE: ActionId = ActionId::new("reference.cancel_delete");
pub const START_EXPORT: ActionId = ActionId::new("reference.start_export");
pub const CANCEL_EXPORT: ActionId = ActionId::new("reference.cancel_export");
pub const TOGGLE_THEME: ActionId = ActionId::new("reference.toggle_theme");
pub const TOGGLE_MENU: ActionId = ActionId::new("reference.toggle_menu");
pub const SELECT_TOGGLE: ActionId = ActionId::new("reference.select_toggle");

pub const SCREEN_LABELS: [&str; 3] = ["Settings", "Records", "Tasks"];
pub const DEPARTMENTS: [&str; 4] = ["Design", "Engineering", "Operations", "Support"];
pub const ROW_HEIGHT: f32 = 28.0;
pub const RECORD_COUNT: usize = 1_000;
/// Below this width the shell stacks and the table drops columns.
pub const NARROW_WIDTH: f32 = 560.0;
/// At/above this width the settings form splits from its summary.
pub const WIDE_WIDTH: f32 = 720.0;

const TOAST_MS: u64 = 3_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Settings = 0,
    Records = 1,
    Tasks = 2,
}

impl Screen {
    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Records,
            2 => Self::Tasks,
            _ => Self::Settings,
        }
    }

    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// One table record. `id` is the stable identity rows are keyed by;
/// the slice position is never identity.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub id: u64,
    pub name: String,
    pub size: u32,
    pub kind: &'static str,
}

#[derive(Debug)]
pub struct ReferenceApp {
    pub dark: bool,
    /// `None` = follow the OS theme (Phase 7/J6); a toggle pins it.
    pub theme_override: Option<bool>,
    /// OS accessibility display settings (Phase 7/J7).
    pub display: zelo::platform::DisplaySettings,
    pub screen: Screen,
    // Settings form.
    pub name: TextEdit,
    pub email: TextEdit,
    pub department: Option<usize>,
    pub select_open: bool,
    pub notify: bool,
    pub save_attempted: bool,
    pub saved_summary: Option<String>,
    pub split: SplitState,
    // Records table.
    pub records: Vec<Record>,
    pub order: Vec<usize>,
    pub sort_column: Option<usize>,
    pub sort_descending: bool,
    pub selected_id: Option<u64>,
    pub list: VirtualList,
    /// Kept `ScrollState` for the Records scrollbar (H6): synced from
    /// `list` every frame in `records_view`, and the drag/step source
    /// of truth while the thumb is being driven (the catalog's
    /// virtual-list page uses the same two-way sync).
    pub records_scroll: ScrollState,
    /// True while the Records scrollbar thumb is being dragged.
    pub records_bar_drag: bool,
    pub confirm_open: bool,
    // Background task (panel exists only while its screen is shown).
    pub panel: Option<TaskPanel>,
    pub task_status: String,
    // Header overlays + palette.
    pub menu_open: bool,
    pub palette_open: bool,
    pub palette_query: TextEdit,
    pub palette_active: usize,
    pub palette_pending_focus: bool,
    pub toast: Option<String>,
    /// Last pointer position (wheel routing + split dragging).
    pub last_pointer: Point,
}

impl Default for ReferenceApp {
    fn default() -> Self {
        Self::new()
    }
}

impl ReferenceApp {
    #[must_use]
    pub fn new() -> Self {
        let records = make_records(RECORD_COUNT);
        let order: Vec<usize> = (0..records.len()).collect();
        Self {
            dark: true,
            theme_override: None,
            display: zelo::platform::DisplaySettings::default(),
            screen: Screen::Settings,
            name: TextEdit::single_line().with_label("Name"),
            email: TextEdit::single_line().with_label("Email"),
            department: None,
            select_open: false,
            notify: true,
            save_attempted: false,
            saved_summary: None,
            split: SplitState::new(0.55),
            records,
            order,
            sort_column: None,
            sort_descending: false,
            selected_id: None,
            list: VirtualList::new(RECORD_COUNT, ROW_HEIGHT).with_overscan(3),
            records_scroll: ScrollState::new(RECORD_COUNT as f32 * ROW_HEIGHT).with_viewport(200.0),
            records_bar_drag: false,
            confirm_open: false,
            panel: None,
            task_status: "Idle".to_owned(),
            menu_open: false,
            palette_open: false,
            palette_query: TextEdit::single_line().with_label("Command search"),
            palette_active: 0,
            palette_pending_focus: false,
            toast: None,
            last_pointer: Point::ZERO,
        }
    }

    #[must_use]
    pub fn theme(&self) -> Theme {
        let mut theme = if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        };
        if self.display.increase_contrast {
            theme = theme.high_contrast();
        }
        if self.display.reduce_transparency {
            theme = theme.opaque();
        }
        theme
    }

    /// Field errors, shown only after a save attempt (live from then
    /// on, so fixing a field clears its error in the same frame).
    #[must_use]
    pub fn name_error(&self) -> Option<String> {
        if !self.save_attempted {
            return None;
        }
        let min2 = min_len(2);
        first_error(self.name.text(), &[&required, &min2])
    }

    #[must_use]
    pub fn email_error(&self) -> Option<String> {
        if !self.save_attempted {
            return None;
        }
        first_error(self.email.text(), &[&required, &email_basic])
    }

    pub(crate) fn save_settings(&mut self, cx: &mut Cx<'_>) -> Update {
        self.save_attempted = true;
        if self.name_error().is_some() || self.email_error().is_some() {
            return Update::Rebuild;
        }
        let department = self
            .department
            .and_then(|index| DEPARTMENTS.get(index).copied())
            .unwrap_or("None");
        self.saved_summary = Some(format!(
            "{} · {} · {} · notifications {}",
            self.name.text().trim(),
            self.email.text().trim(),
            department,
            if self.notify { "on" } else { "off" }
        ));
        self.save_attempted = false;
        self.show_toast(cx, "Settings saved");
        Update::Rebuild
    }

    pub(crate) fn show_toast(&mut self, cx: &mut Cx<'_>, message: &str) {
        self.toast = Some(message.to_owned());
        cx.after(Duration::from_millis(TOAST_MS), "toast-expire");
    }

    /// Screen navigation. Leaving Tasks unmounts the panel (dropping
    /// its slot cancels in-flight work); entering creates a fresh one
    /// seeded with the mirrored status line.
    pub fn set_screen(&mut self, screen: Screen) {
        if screen == self.screen {
            return;
        }
        if self.screen == Screen::Tasks
            && let Some(panel) = self.panel.take()
        {
            self.task_status = panel.status_text();
        }
        self.screen = screen;
        if screen == Screen::Tasks && self.panel.is_none() {
            self.panel = Some(TaskPanel::new());
        }
        if screen != Screen::Records {
            self.select_open = false;
        }
    }

    /// Rebuilds `order` from the active sort (stable by id for ties).
    pub fn apply_sort(&mut self) {
        let Some(column) = self.sort_column else {
            self.order = (0..self.records.len()).collect();
            self.list.set_item_count(self.order.len());
            return;
        };
        let records = &self.records;
        let descending = self.sort_descending;
        let mut order: Vec<usize> = (0..records.len()).collect();
        order.sort_by(|&a, &b| {
            let (ra, rb) = (&records[a], &records[b]);
            let ord = match column {
                1 => ra.size.cmp(&rb.size),
                2 => ra.kind.cmp(rb.kind),
                _ => ra.name.cmp(&rb.name),
            };
            let ord = if descending { ord.reverse() } else { ord };
            ord.then_with(|| ra.id.cmp(&rb.id))
        });
        self.order = order;
        self.list.set_item_count(self.order.len());
    }

    pub fn toggle_sort(&mut self, column: usize) {
        if self.sort_column == Some(column) {
            self.sort_descending = !self.sort_descending;
        } else {
            self.sort_column = Some(column);
            self.sort_descending = false;
        }
        self.apply_sort();
    }

    /// Record at a position in the current (sorted) order.
    #[must_use]
    pub fn record_at(&self, position: usize) -> Option<&Record> {
        self.order
            .get(position)
            .and_then(|index| self.records.get(*index))
    }

    /// Position of the selected record in the current order.
    #[must_use]
    pub fn selected_position(&self) -> Option<usize> {
        let id = self.selected_id?;
        self.order
            .iter()
            .position(|index| self.records.get(*index).is_some_and(|r| r.id == id))
    }

    pub(crate) fn open_confirm(&mut self) {
        if self.selected_id.is_some() {
            self.confirm_open = true;
        }
    }

    pub(crate) fn close_confirm(&mut self, cx: &mut Cx<'_>) {
        self.confirm_open = false;
        focus_label(cx, "Delete selected");
    }

    pub(crate) fn confirm_delete(&mut self, cx: &mut Cx<'_>) -> Update {
        // Selection moves to the successor in display order (or the
        // new last row): the Delete button stays enabled and focus
        // can return to it instead of landing nowhere.
        let deleted_position = self.selected_position();
        if let Some(id) = self.selected_id.take()
            && let Some(position) = self.records.iter().position(|r| r.id == id)
        {
            self.records.remove(position);
        }
        self.confirm_open = false;
        self.apply_sort();
        if let Some(position) = deleted_position {
            let next = self
                .record_at(position.min(self.order.len().saturating_sub(1)))
                .map(|record| record.id);
            self.selected_id = next;
            if self.selected_id.is_some() {
                self.list.scroll_into_view(position);
            }
        }
        focus_label(cx, "Delete selected");
        self.show_toast(cx, "Record deleted");
        Update::Rebuild
    }

    /// Palette commands, filtered by substring over the title.
    #[must_use]
    pub fn palette_commands(&self) -> Vec<PaletteCommand> {
        palette_commands(self.palette_query.text())
    }

    pub(crate) fn open_palette(&mut self) {
        self.palette_open = true;
        self.palette_query.set_text("");
        self.palette_active = 0;
        self.palette_pending_focus = true;
    }

    pub(crate) fn close_palette(&mut self, cx: &mut Cx<'_>) {
        self.palette_open = false;
        self.palette_pending_focus = false;
        focus_label(cx, "Open commands");
    }

    pub(crate) fn run_palette_active(&mut self, cx: &mut Cx<'_>) -> Update {
        let commands = self.palette_commands();
        let Some(command) = commands.get(self.palette_active).copied() else {
            return Update::None;
        };
        self.close_palette(cx);
        self.run_command(command, cx)
    }

    pub(crate) fn run_command(&mut self, command: PaletteCommand, cx: &mut Cx<'_>) -> Update {
        match command {
            PaletteCommand::GoSettings => self.set_screen(Screen::Settings),
            PaletteCommand::GoRecords => self.set_screen(Screen::Records),
            PaletteCommand::GoTasks => self.set_screen(Screen::Tasks),
            PaletteCommand::ToggleTheme => {
                self.dark = !self.dark;
                self.theme_override = Some(self.dark);
            }
            PaletteCommand::SaveSettings => return self.save_settings(cx),
            PaletteCommand::DeleteSelected => {
                if self.selected_id.is_none() {
                    self.show_toast(cx, "Select a record first");
                } else {
                    self.open_confirm();
                }
            }
            PaletteCommand::StartExport => {
                self.set_screen(Screen::Tasks);
                if let Some(panel) = &mut self.panel {
                    panel.start(cx);
                    self.task_status = panel.status_text();
                }
            }
        }
        Update::Rebuild
    }
}

/// One palette entry. Titles are the search text; ids are stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteCommand {
    GoSettings,
    GoRecords,
    GoTasks,
    ToggleTheme,
    SaveSettings,
    DeleteSelected,
    StartExport,
}

impl PaletteCommand {
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::GoSettings => "Go to Settings",
            Self::GoRecords => "Go to Records",
            Self::GoTasks => "Go to Tasks",
            Self::ToggleTheme => "Toggle dark mode",
            Self::SaveSettings => "Save settings",
            Self::DeleteSelected => "Delete selected record",
            Self::StartExport => "Start export",
        }
    }
}

const ALL_COMMANDS: [PaletteCommand; 7] = [
    PaletteCommand::GoSettings,
    PaletteCommand::GoRecords,
    PaletteCommand::GoTasks,
    PaletteCommand::ToggleTheme,
    PaletteCommand::SaveSettings,
    PaletteCommand::DeleteSelected,
    PaletteCommand::StartExport,
];

#[must_use]
pub fn palette_commands(query: &str) -> Vec<PaletteCommand> {
    let needle = query.trim().to_lowercase();
    ALL_COMMANDS
        .into_iter()
        .filter(|command| needle.is_empty() || command.title().to_lowercase().contains(&needle))
        .collect()
}

/// Deterministic record set: pseudo-varied sizes, cycling kinds.
#[must_use]
pub fn make_records(count: usize) -> Vec<Record> {
    const KINDS: [&str; 4] = ["text", "image", "data", "log"];
    (0..count)
        .map(|index| {
            let i = index as u64;
            Record {
                id: i + 1,
                name: format!("record-{index:04}"),
                size: ((i * 37 + 11) % 997 + 1) as u32,
                kind: KINDS[index % KINDS.len()],
            }
        })
        .collect()
}

/// Focuses the visible, enabled node carrying `label`, if mounted.
/// (Label here only *locates* the node; editing and activation still
/// route by key/action inside the reducers.)
pub fn focus_label(cx: &mut Cx<'_>, label: &str) {
    let target = cx
        .arena
        .iter()
        .find(|(_, node)| {
            node.visible && node.focusable && !node.disabled && node.label.as_deref() == Some(label)
        })
        .map(|(id, _)| id);
    cx.focus_node(target);
}

/// True when the TextInput labelled `label` currently holds focus.
pub fn field_is_focused(cx: &Cx<'_>, label: &str) -> bool {
    let Some(focused) = cx.arena.focused() else {
        return false;
    };
    cx.arena.get(focused).is_some_and(|node| {
        node.role == SemanticRole::TextInput && node.label.as_deref() == Some(label)
    })
}

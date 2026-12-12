//! App trait implementation and the Step/Activate reducers.
//! Split from `state.rs` for the 550-line ratchet; behaviour unchanged.

use zelo::prelude::*;

use super::panel::{TaskMsg, TaskState};
use super::state::{
    CANCEL_DELETE, CANCEL_EXPORT, CONFIRM_DELETE, DELETE_RECORD, DEPARTMENTS, OPEN_PALETTE,
    PaletteCommand, ReferenceApp, SAVE_SETTINGS, SCREEN_LABELS, SELECT_TOGGLE, SORT_KIND,
    SORT_NAME, SORT_SIZE, START_EXPORT, Screen, TOGGLE_MENU, TOGGLE_THEME, field_is_focused,
    focus_label,
};

impl App for ReferenceApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        cx.keymap
            .bind(None, KeyChord::primary(Key::Character('k')), OPEN_PALETTE);
    }

    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        self.view_root(cx)
    }

    fn background(&self) -> Color {
        self.theme().bg
    }

    fn title(&self) -> Option<String> {
        Some("Reference".to_owned())
    }

    fn on_action(&mut self, action: ActionId, cx: &mut Cx<'_>) -> Update {
        match action {
            OPEN_PALETTE => {
                self.open_palette();
                Update::Rebuild
            }
            SAVE_SETTINGS => self.save_settings(cx),
            SORT_NAME => {
                self.toggle_sort(0);
                Update::Rebuild
            }
            SORT_SIZE => {
                self.toggle_sort(1);
                Update::Rebuild
            }
            SORT_KIND => {
                self.toggle_sort(2);
                Update::Rebuild
            }
            DELETE_RECORD => {
                self.open_confirm();
                Update::Rebuild
            }
            CONFIRM_DELETE => self.confirm_delete(cx),
            CANCEL_DELETE => {
                self.close_confirm(cx);
                Update::Rebuild
            }
            START_EXPORT => {
                if let Some(panel) = &mut self.panel {
                    panel.start(cx);
                    self.task_status = panel.status_text();
                }
                Update::Rebuild
            }
            CANCEL_EXPORT => {
                if let Some(panel) = &mut self.panel {
                    panel.cancel();
                    self.task_status = panel.status_text();
                }
                Update::Rebuild
            }
            TOGGLE_THEME => {
                self.dark = !self.dark;
                Update::Rebuild
            }
            TOGGLE_MENU => {
                self.menu_open = !self.menu_open;
                Update::Rebuild
            }
            SELECT_TOGGLE => {
                self.select_open = !self.select_open;
                Update::Rebuild
            }
            _ => Update::None,
        }
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        // Land palette focus once the panel has mounted (same pending
        // pattern as the catalog): retry at the top of every event.
        if self.palette_open && self.palette_pending_focus {
            let target = cx
                .arena
                .iter()
                .find(|(_, node)| {
                    node.visible
                        && node.focusable
                        && !node.disabled
                        && node.label.as_deref() == Some("Command search")
                })
                .map(|(id, _)| id);
            if let Some(target) = target {
                cx.focus_node(Some(target));
                self.palette_pending_focus = false;
            }
        }

        match &event {
            // J6/J7: follow OS appearance + accessibility display options.
            AppEvent::ThemeChanged(dark) => {
                if self.theme_override.is_none() && self.dark != *dark {
                    self.dark = *dark;
                    return Update::Rebuild;
                }
            }
            AppEvent::AccessibilityChanged(settings) => {
                if self.display != *settings {
                    self.display = *settings;
                    return Update::Rebuild;
                }
            }
            AppEvent::PointerMoved(position) => {
                self.last_pointer = *position;
                // Records scrollbar drag (H6): fold the thumb back
                // into the virtual list (the catalog's pattern).
                if self.records_bar_drag
                    && let Some(bounds) = cx.bounds_of("Records scrollbar")
                    && self.records_scroll.pointer_move(bounds, *position)
                {
                    self.list.scroll_to_offset(self.records_scroll.offset());
                    return Update::Rebuild;
                }
                if self.split.is_dragging()
                    && let Some(bounds) = cx.bounds_of("Settings split area")
                    && self
                        .split
                        .pointer_move(SplitOrientation::Horizontal, bounds, *position)
                {
                    return Update::Rebuild;
                }
            }
            AppEvent::PointerDown { position, .. } => {
                self.last_pointer = *position;
                if cx
                    .hit_label(*position)
                    .is_some_and(|(label, _)| label == "Records scrollbar")
                    && let Some(bounds) = cx.bounds_of("Records scrollbar")
                    && self.records_scroll.pointer_down(bounds, *position)
                {
                    self.records_bar_drag = true;
                    self.list.scroll_to_offset(self.records_scroll.offset());
                    return Update::Rebuild;
                }
                if cx.pressed_label().as_deref() == Some("Settings split") {
                    self.split.pointer_down();
                }
            }
            AppEvent::PointerUp { .. } => {
                let _ = self.split.pointer_up();
                self.records_bar_drag = false;
                let _ = self.records_scroll.pointer_up();
            }
            AppEvent::Scroll { delta_y, .. } => {
                if self.screen == Screen::Records
                    && let Some(bounds) = cx.bounds_of("Records list")
                    && bounds.contains(self.last_pointer)
                {
                    self.list.wheel(*delta_y);
                    return Update::Rebuild;
                }
            }
            AppEvent::Dismiss { .. } => {
                if self.palette_open {
                    self.close_palette(cx);
                    return Update::Rebuild;
                }
                if self.confirm_open {
                    self.close_confirm(cx);
                    return Update::Rebuild;
                }
                if self.menu_open {
                    self.menu_open = false;
                    focus_label(cx, "Menu");
                    return Update::Rebuild;
                }
            }
            AppEvent::Step {
                label, direction, ..
            } => {
                return self.on_step(label.as_deref(), *direction);
            }
            AppEvent::Activate { label, .. } => {
                return self.on_activate(label.as_deref(), cx);
            }
            AppEvent::KeyDown { key } | AppEvent::KeyRepeat { key } => {
                if self.palette_open {
                    match key.key {
                        Key::ArrowDown => {
                            let len = self.palette_commands().len();
                            if len > 0 {
                                self.palette_active = (self.palette_active + 1).min(len - 1);
                            }
                            return Update::Rebuild;
                        }
                        Key::ArrowUp => {
                            self.palette_active = self.palette_active.saturating_sub(1);
                            return Update::Rebuild;
                        }
                        Key::Enter => return self.run_palette_active(cx),
                        _ => {}
                    }
                }
                if self.screen == Screen::Records
                    && !self.confirm_open
                    && !self.palette_open
                    && matches!(key.key, Key::ArrowDown | Key::ArrowUp)
                    && cx
                        .focused_label()
                        .is_some_and(|label| label.starts_with("record-"))
                {
                    // Fallback path when roving did not dispatch Step
                    // (e.g. focus restored onto a row after a rebuild).
                    let delta = if key.key == Key::ArrowDown { 1 } else { -1 };
                    return self.move_selection(delta);
                }
            }
            AppEvent::Shutdown => {
                if let Some(panel) = &mut self.panel {
                    panel.cancel();
                }
            }
            _ => {}
        }

        // Text editing, routed by the focused field's identity.
        if self.palette_open && field_is_focused(cx, "Command search") {
            let outcome = cx.edit_text(&mut self.palette_query, &event);
            if outcome.changed {
                self.palette_active = 0;
                return Update::Rebuild;
            }
            return Update::None;
        }
        if self.screen == Screen::Settings {
            if field_is_focused(cx, "Name") {
                let outcome = cx.edit_text(&mut self.name, &event);
                if outcome.changed {
                    return Update::Rebuild;
                }
            } else if field_is_focused(cx, "Email") {
                let outcome = cx.edit_text(&mut self.email, &event);
                if outcome.changed {
                    return Update::Rebuild;
                }
            }
        }
        Update::None
    }

    fn on_message(&mut self, message: WorkerMessage, cx: &mut Cx<'_>) -> Update {
        if let Some(text) = message.downcast_ref::<&'static str>() {
            if *text == "toast-expire" {
                self.toast = None;
                return Update::Rebuild;
            }
            return Update::None;
        }
        let Some(msg) = message.downcast_ref::<TaskMsg>() else {
            return Update::None;
        };
        let Some(panel) = &mut self.panel else {
            return Update::None;
        };
        match msg {
            TaskMsg::Progress(pct) => {
                panel.progress = *pct;
                panel.schedule_next(cx, *pct);
            }
            TaskMsg::Failed(error) => {
                panel.state = TaskState::Failed;
                panel.error = Some(error.clone());
            }
            TaskMsg::Done => {
                panel.progress = 100;
                panel.state = TaskState::Done;
            }
        }
        self.task_status = panel.status_text();
        if matches!(msg, TaskMsg::Done) {
            self.show_toast(cx, "Export complete");
        }
        Update::Rebuild
    }

    fn on_tick(&mut self, _dt: f32, cx: &mut Cx<'_>) -> Update {
        if self.palette_open && self.palette_pending_focus {
            focus_label(cx, "Command search");
            if field_is_focused(cx, "Command search") {
                self.palette_pending_focus = false;
            }
            return Update::Rebuild;
        }
        Update::None
    }
}

impl ReferenceApp {
    fn on_step(&mut self, label: Option<&str>, direction: i32) -> Update {
        let Some(label) = label else {
            return Update::None;
        };
        if SCREEN_LABELS.contains(&label) {
            // Roving already moved focus; selection follows focus.
            let index = SCREEN_LABELS
                .iter()
                .position(|tab| *tab == label)
                .unwrap_or(0);
            self.set_screen(Screen::from_index(index));
            return Update::Rebuild;
        }
        if label == "Records scrollbar" {
            // Keyboard stepping for the scrollbar thumb (H6), mirroring
            // the catalog's `step_bar`: arrows nudge, big steps page,
            // Home/End (MIN/MAX) jump to the ends.
            let page = self.records_scroll.viewport_height() * 0.5;
            let moved = match direction {
                i32::MIN => self.records_scroll.scroll_to_start(),
                i32::MAX => self.records_scroll.scroll_to_end(),
                d if d <= -10 => self.records_scroll.scroll_by(-page),
                d if d >= 10 => self.records_scroll.scroll_by(page),
                d if d > 0 => self.records_scroll.scroll_by(40.0),
                _ => self.records_scroll.scroll_by(-40.0),
            };
            if moved {
                self.list.scroll_to_offset(self.records_scroll.offset());
                return Update::Rebuild;
            }
            return Update::None;
        }
        if label == "Settings split" {
            let delta = match direction {
                i32::MAX => 1.0,
                i32::MIN => -1.0,
                other => other as f32 * 0.05,
            };
            if self.split.set_ratio(self.split.ratio() + delta) {
                return Update::Rebuild;
            }
            return Update::None;
        }
        if self.screen == Screen::Records
            && label.starts_with("record-")
            && let Some(name) = label.split_whitespace().next()
            && let Some(record) = self.records.iter().find(|r| r.name == name)
        {
            self.selected_id = Some(record.id);
            if let Some(position) = self.selected_position() {
                self.list.scroll_into_view(position);
            }
            return Update::Rebuild;
        }
        Update::None
    }

    fn move_selection(&mut self, delta: i32) -> Update {
        let count = self.order.len();
        if count == 0 {
            return Update::None;
        }
        let current = self.selected_position().unwrap_or(0);
        let next = if delta > 0 {
            (current + 1).min(count - 1)
        } else {
            current.saturating_sub(1)
        };
        if let Some(record) = self.record_at(next) {
            self.selected_id = Some(record.id);
        }
        self.list.scroll_into_view(next);
        Update::Rebuild
    }

    fn on_activate(&mut self, label: Option<&str>, cx: &mut Cx<'_>) -> Update {
        let Some(label) = label else {
            return Update::None;
        };
        if label == "Notifications" {
            self.notify = !self.notify;
            return Update::Rebuild;
        }
        if label == "Simulate failure" {
            if let Some(panel) = &mut self.panel {
                panel.simulate_failure = !panel.simulate_failure;
            }
            return Update::Rebuild;
        }
        if self.palette_open
            && let Some(command) = super::panels::palette_command_for_label(label)
        {
            self.close_palette(cx);
            return self.run_command(command, cx);
        }
        if SCREEN_LABELS.contains(&label) {
            let index = SCREEN_LABELS
                .iter()
                .position(|tab| *tab == label)
                .unwrap_or(0);
            self.set_screen(Screen::from_index(index));
            return Update::Rebuild;
        }
        if label == "Dismiss toast" {
            self.toast = None;
            return Update::Rebuild;
        }
        if self.select_open && DEPARTMENTS.contains(&label) {
            self.department = DEPARTMENTS.iter().position(|d| *d == label);
            self.select_open = false;
            return Update::Rebuild;
        }
        if self.menu_open {
            let command = match label {
                "Go to Settings" => Some(PaletteCommand::GoSettings),
                "Go to Records" => Some(PaletteCommand::GoRecords),
                "Go to Tasks" => Some(PaletteCommand::GoTasks),
                _ => None,
            };
            if let Some(command) = command {
                self.menu_open = false;
                self.set_screen(match command {
                    PaletteCommand::GoSettings => Screen::Settings,
                    PaletteCommand::GoRecords => Screen::Records,
                    _ => Screen::Tasks,
                });
                return Update::Rebuild;
            }
        }
        if self.screen == Screen::Records
            && label.starts_with("record-")
            && let Some(name) = label.split_whitespace().next()
            && let Some(record) = self.records.iter().find(|r| r.name == name)
        {
            self.selected_id = Some(record.id);
            return Update::Rebuild;
        }
        Update::None
    }
}

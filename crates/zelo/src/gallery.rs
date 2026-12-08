//! Polished interactive gallery: every widget, a live theme toggle, and a
//! 100,000-row virtual list tab, all rendered by the CPU pipeline.

use crate::app::{App, AppEvent, Cx, Update};
use zelo_core::{
    AlignItems, Arena, Color, FontWeight, NodeId, Point, SemanticRole, SpringConfig, SpringTrack,
    hit_test,
};
mod events;
mod tabs;

use zelo_kit::{
    ButtonVariant, El, InteractionState, OverlayHost, TextEdit, Theme, VirtualList, badge,
    button_styled, col, dialog, row, select_menu, tabs as tab_strip, text, toast,
};

const LIST_ROWS: usize = 100_000;
const ROW_HEIGHT: f32 = 28.0;
const LIST_HEIGHT: f32 = 320.0;

/// Labels of the three gallery tabs.
const TAB_LABELS: [&str; 3] = ["Controls", "Containers", "Rows"];

/// Hover, press, and focus snapshot applied to every control in one view pass.
#[derive(Debug, Clone, Default)]
struct ControlStates {
    hovered: Option<String>,
    pressed: Option<String>,
    focused: Option<String>,
}

impl ControlStates {
    /// State of the control labelled `label` in this frame.
    fn of(&self, label: &str) -> InteractionState {
        let mut state = InteractionState::IDLE;
        if self.hovered.as_deref() == Some(label) {
            state = state.hover();
        }
        if self.pressed.as_deref() == Some(label) {
            state = state.press();
        }
        if self.focused.as_deref() == Some(label) {
            state = state.focus();
        }
        state
    }
}

#[derive(Debug)]
pub struct Gallery {
    dark: bool,
    tab: usize,
    input: TextEdit,
    area: TextEdit,
    switch_on: bool,
    switch_spring: SpringTrack,
    slider: f32,
    dragging_slider: bool,
    slider_bounds: zelo_core::Rect,
    progress: f32,
    checked: bool,
    radio: usize,
    toggled: bool,
    focused_input: Option<bool>,
    hovered_label: Option<String>,
    pressed_label: Option<String>,
    select_open: bool,
    select_anchor: zelo_core::Rect,
    selected_option: Option<usize>,
    dialog_open: bool,
    toast_message: Option<String>,
    list: VirtualList,
    overlays: OverlayHost,
}

impl Gallery {
    #[must_use]
    pub fn new() -> Self {
        let mut list = VirtualList::new(LIST_ROWS, ROW_HEIGHT).with_overscan(3);
        list.set_viewport_height(LIST_HEIGHT);
        let mut gallery = Self {
            dark: true,
            tab: 0,
            input: TextEdit::single_line().with_placeholder("Type your name…"),
            area: TextEdit::multiline().with_placeholder("Write something longer…"),
            switch_on: false,
            switch_spring: SpringTrack::new(0.0, SpringConfig::SNAPPY),
            slider: 0.62,
            dragging_slider: false,
            slider_bounds: zelo_core::Rect::ZERO,
            progress: 0.62,
            checked: true,
            radio: 1,
            toggled: false,
            focused_input: None,
            hovered_label: None,
            pressed_label: None,
            select_open: false,
            select_anchor: zelo_core::Rect::ZERO,
            selected_option: None,
            dialog_open: false,
            toast_message: None,
            list,
            overlays: OverlayHost::new(),
        };
        gallery.overlays.close_all();
        gallery
    }

    fn theme(&self) -> Theme {
        if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        }
    }

    /// Label of the theme toggle: the mode it switches to.
    fn theme_label(&self) -> &'static str {
        if self.dark { "Light" } else { "Dark" }
    }

    /// Finds the interactive ancestor of the node under `point`.
    ///
    /// Clicks land on inner text, so the nearest labelled button, toggle, or
    /// input ancestor wins over whatever glyph was actually hit.
    fn label_of(arena: &Arena, point: Point) -> Option<(String, NodeId)> {
        let root = arena.root()?;
        let hit = hit_test(arena, root, point)?;
        let mut cursor = Some(hit);
        let mut first_labelled: Option<(String, NodeId)> = None;
        while let Some(id) = cursor {
            let Some(node) = arena.get(id) else {
                break;
            };
            if let Some(ref label) = node.label {
                let interactive = node.focusable
                    || matches!(
                        node.role,
                        SemanticRole::Button | SemanticRole::TextInput | SemanticRole::Dialog
                    );
                if interactive {
                    return Some((label.clone(), id));
                }
                if first_labelled.is_none() {
                    first_labelled = Some((label.clone(), id));
                }
            }
            cursor = node.parent;
        }
        first_labelled
    }

    /// Label of the nearest interactive node under `point` (the hover target).
    fn hover_label(arena: &Arena, point: Point) -> Option<String> {
        let root = arena.root()?;
        let mut cursor = hit_test(arena, root, point);
        while let Some(id) = cursor {
            let Some(node) = arena.get(id) else {
                break;
            };
            let interactive = node.focusable
                || matches!(
                    node.role,
                    SemanticRole::Button | SemanticRole::TextInput | SemanticRole::Dialog
                );
            if interactive && let Some(label) = node.label.as_deref() {
                return Some(label.to_owned());
            }
            cursor = node.parent;
        }
        None
    }

    fn activate(&mut self, label: &str) -> Update {
        match label {
            "Light" | "Dark" => self.dark = !self.dark,
            "Controls" => self.tab = 0,
            "Containers" => self.tab = 1,
            "Rows" => self.tab = 2,
            "Dialog" => {
                self.dialog_open = true;
                self.overlays.open_dialog();
            }
            "Close" => {
                self.dialog_open = false;
                self.overlays.close_top();
            }
            "Confirm" | "Toast" => {
                if self.dialog_open {
                    self.dialog_open = false;
                    self.overlays.close_top();
                }
                self.show_toast("Saved");
            }
            "Dismiss toast" => {
                if self.toast_message.take().is_some() {
                    self.overlays.close_top();
                }
            }
            "Primary" => self.show_toast("Primary clicked"),
            "Secondary" => self.show_toast("Secondary clicked"),
            "Ghost" => self.show_toast("Ghost clicked"),
            "Switch" => {
                self.switch_on = !self.switch_on;
                self.switch_spring
                    .set_target(if self.switch_on { 1.0 } else { 0.0 });
            }
            "Toggle" => self.toggled = !self.toggled,
            "Checkbox" => self.checked = !self.checked,
            "Radio A" => self.radio = 0,
            "Radio B" => self.radio = 1,
            "Radio C" => self.radio = 2,
            "Select" | "Choose…" => {
                self.select_open = !self.select_open;
                if self.select_open {
                    self.overlays.open_menu();
                } else {
                    self.overlays.close_top();
                }
            }
            "Option A" => self.select_option(0),
            "Option B" => self.select_option(1),
            "Option C" => self.select_option(2),
            _ => return Update::None,
        }
        Update::Rebuild
    }

    fn show_toast(&mut self, message: &str) {
        if self.toast_message.is_none() {
            self.overlays.open_toast();
        }
        self.toast_message = Some(message.to_owned());
    }

    fn select_option(&mut self, index: usize) {
        self.selected_option = Some(index);
        self.select_open = false;
        self.overlays.close_top();
    }

    fn scroll_list(&mut self, delta: f32) -> Update {
        if self.tab != 2 {
            return Update::None;
        }
        let before = self.list.offset();
        self.list.scroll_by(delta);
        if self.list.offset() == before {
            Update::None
        } else {
            Update::Rebuild
        }
    }
}

impl Default for Gallery {
    fn default() -> Self {
        Self::new()
    }
}

impl App for Gallery {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = self.theme();
        let states = ControlStates {
            hovered: self.hovered_label.clone(),
            pressed: self.pressed_label.clone(),
            focused: cx.focused_label.clone(),
        };
        let selected = self
            .selected_option
            .map(|index| ["Option A", "Option B", "Option C"][index]);
        let mode = self.theme_label();
        let mut root = col()
            .p(20.0)
            .gap(14.0)
            .w(cx.viewport.width)
            .h(cx.viewport.height)
            .bg(theme.bg);

        root = root.child(
            row().gap(10.0).align(AlignItems::Center).children([
                col().gap(2.0).flex_grow(1.0).children([
                    text("Zelo Gallery")
                        .font_size(22.0)
                        .font_weight(FontWeight::Bold)
                        .fg(theme.text),
                    text("CPU-first native Rust UI")
                        .font_size(12.0)
                        .fg(theme.text_muted),
                ]),
                badge(&theme, "CPU", true),
                button_styled(
                    &theme,
                    "Dialog",
                    ButtonVariant::Secondary,
                    states.of("Dialog"),
                )
                .label("Dialog"),
                button_styled(&theme, mode, ButtonVariant::Primary, states.of(mode)),
            ]),
        );

        let strip = tab_strip(&theme, &TAB_LABELS, self.tab, |label| states.of(label));
        root = root.child(strip);

        let content = match self.tab {
            1 => self.containers_tab(&theme, &states),
            2 => self.list_tab(&theme, &states),
            _ => self.controls_tab(&theme, &states),
        };
        root = root.child(
            col()
                .flex_grow(1.0)
                .gap(0.0)
                .overflow(zelo_core::Overflow::Visible)
                .child(content),
        );

        if self.select_open {
            let anchor = self.select_anchor;
            root = root.child(
                select_menu(
                    &theme,
                    &["Option A", "Option B", "Option C"],
                    selected,
                    anchor.width,
                    |option| states.of(option),
                )
                .at(anchor.y + anchor.height + 2.0, anchor.x),
            );
        }

        if self.dialog_open {
            root = root.child(dialog(
                &theme,
                "Delete everything?",
                text("This is a modal overlay with a scrim and focus trapping.")
                    .font_size(13.0)
                    .fg(theme.text_secondary),
                row().gap(8.0).children([
                    button_styled(
                        &theme,
                        "Close",
                        ButtonVariant::Secondary,
                        states.of("Close"),
                    ),
                    button_styled(
                        &theme,
                        "Confirm",
                        ButtonVariant::Primary,
                        states.of("Confirm"),
                    ),
                ]),
            ));
        } else if let Some(message) = self.toast_message.clone() {
            root = root.child(toast(&theme, &message));
        }

        root
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        self.handle_event(event, cx)
    }

    fn on_tick(&mut self, dt_secs: f32, _cx: &mut Cx<'_>) -> Update {
        if self.switch_spring.is_settled() {
            return Update::None;
        }
        let _ = self.switch_spring.step(dt_secs);
        Update::Rebuild
    }

    fn background(&self) -> Color {
        self.theme().bg
    }

    fn title(&self) -> Option<String> {
        let tab = TAB_LABELS.get(self.tab).copied().unwrap_or("Gallery");
        Some(format!("Zelo — {tab}"))
    }
}

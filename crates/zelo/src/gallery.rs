//! Polished interactive gallery: every v0.1 widget, a live theme toggle, and a
//! 100,000-row virtual list tab, all rendered by the CPU pipeline.

use crate::app::{App, AppEvent, Cx, Update};
use zelo_core::{
    AlignItems, Arena, Color, Key, NodeId, Point, Rect, SemanticRole, focus_next, hit_test,
    set_focus,
};
mod tabs;

use zelo_kit::{
    ButtonVariant, El, OverlayHost, TextEdit, Theme, VirtualList, badge, button_styled, col,
    dialog, row, select_menu, tabs as tab_strip, text, toast,
};

const LIST_ROWS: usize = 100_000;
const ROW_HEIGHT: f32 = 28.0;
const LIST_HEIGHT: f32 = 320.0;

#[derive(Debug)]
pub struct Gallery {
    dark: bool,
    tab: usize,
    input: TextEdit,
    area: TextEdit,
    switch_on: bool,
    switch_thumb: f32,
    slider: f32,
    dragging_slider: bool,
    slider_bounds: Rect,
    progress: f32,
    checked: bool,
    radio: usize,
    toggled: bool,
    focused_input: Option<bool>,
    select_open: bool,
    select_anchor: Rect,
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
            switch_thumb: 0.0,
            slider: 0.62,
            dragging_slider: false,
            slider_bounds: Rect::ZERO,
            progress: 0.62,
            checked: true,
            radio: 1,
            toggled: false,
            focused_input: None,
            select_open: false,
            select_anchor: Rect::ZERO,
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

    /// Finds the interactive ancestor of the node under `point`.
    ///
    /// Clicks land on inner text, so the nearest labelled button, toggle, or
    /// input ancestors win over whatever glyph was actually hit.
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

    fn activate(&mut self, label: &str) -> Update {
        match label {
            "Theme" => self.dark = !self.dark,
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
                self.switch_thumb = if self.switch_on { 1.0 } else { 0.0 };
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

    fn type_into_focus(&mut self, event: &AppEvent, cx: &mut Cx<'_>) -> Update {
        let arena_focus = cx.arena.focused().and_then(|focus| {
            let node = cx.arena.get(focus)?;
            if node.role == SemanticRole::TextInput {
                Some(node.label.as_deref() == Some("Write something longer…"))
            } else {
                None
            }
        });
        let Some(multiline) = self.focused_input.or(arena_focus) else {
            return Update::None;
        };
        let edit = if multiline {
            &mut self.area
        } else {
            &mut self.input
        };

        match event {
            AppEvent::Text(text) => edit.insert(text),
            AppEvent::ImePreedit { cursor } => edit.set_preedit(None, *cursor),
            AppEvent::KeyDown { key } if key.key == Key::Enter && multiline => edit.insert("\n"),
            AppEvent::KeyDown { key } if key.key == Key::Backspace => edit.backspace(),
            AppEvent::KeyDown { key } if key.key == Key::Delete => edit.delete_forward(),
            AppEvent::KeyDown { key } if key.key == Key::ArrowLeft => {
                edit.move_left(key.modifiers.shift);
            }
            AppEvent::KeyDown { key } if key.key == Key::ArrowRight => {
                edit.move_right(key.modifiers.shift);
            }
            AppEvent::KeyDown { key } if key.key == Key::Home => edit.move_line_start(false),
            AppEvent::KeyDown { key } if key.key == Key::End => edit.move_line_end(false),
            AppEvent::KeyDown { key }
                if key.key == Key::Character('a') && (key.modifiers.meta || key.modifiers.ctrl) =>
            {
                edit.select_all();
            }
            AppEvent::KeyDown { key }
                if key.key == Key::Character('c') && (key.modifiers.meta || key.modifiers.ctrl) =>
            {
                if let Some(copied) = edit.copy_text() {
                    let _ = cx.clipboard.set(&copied);
                }
                return Update::None;
            }
            AppEvent::KeyDown { key }
                if key.key == Key::Character('x') && (key.modifiers.meta || key.modifiers.ctrl) =>
            {
                let Some(cut) = edit.cut_text() else {
                    return Update::None;
                };
                let _ = cx.clipboard.set(&cut);
            }
            AppEvent::KeyDown { key }
                if key.key == Key::Character('v') && (key.modifiers.meta || key.modifiers.ctrl) =>
            {
                let Ok(pasted) = cx.clipboard.get() else {
                    return Update::None;
                };
                if pasted.is_empty() {
                    return Update::None;
                }
                edit.paste(&pasted);
            }
            AppEvent::KeyDown { key }
                if key.key == Key::Character('z') && (key.modifiers.meta || key.modifiers.ctrl) =>
            {
                if key.modifiers.shift {
                    edit.redo();
                } else {
                    edit.undo();
                }
            }
            _ => return Update::None,
        }
        Update::Rebuild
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
        let selected = self
            .selected_option
            .map(|index| ["Option A", "Option B", "Option C"][index]);
        let mut root = col()
            .p(20.0)
            .gap(14.0)
            .w(cx.viewport.width)
            .h(cx.viewport.height)
            .bg(theme.bg);

        root = root.child(
            row().gap(10.0).align(AlignItems::Center).children([
                text("Zelo Gallery")
                    .font_size(24.0)
                    .fg(theme.text)
                    .flex_grow(1.0),
                badge(&theme, "CPU", true),
                button_styled(&theme, "Dialog", ButtonVariant::Secondary, true).label("Dialog"),
                button_styled(&theme, "Theme", ButtonVariant::Primary, true).label("Theme"),
            ]),
        );

        let tab_labels = ["Controls", "Containers", "Rows"];
        let strip = tab_strip(&theme, &tab_labels, self.tab);
        root = root.child(strip);

        let content = match self.tab {
            1 => self.containers_tab(&theme),
            2 => self.list_tab(&theme),
            _ => self.controls_tab(&theme),
        };
        root = root.child(
            col()
                .flex_grow(1.0)
                .gap(0.0)
                .overflow(zelo_core::Overflow::Hidden)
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
                    .fg(theme.text_muted),
                row().gap(8.0).children([
                    button_styled(&theme, "Close", ButtonVariant::Secondary, true).label("Close"),
                    button_styled(&theme, "Confirm", ButtonVariant::Primary, true).label("Confirm"),
                ]),
            ));
        } else if let Some(message) = self.toast_message.clone() {
            root = root.child(toast(&theme, &message));
        }

        root
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        match event.clone() {
            AppEvent::KeyDown { key } if key.key == Key::Escape => {
                if self.overlays.handle_escape() {
                    if self.dialog_open {
                        self.dialog_open = false;
                    } else if self.select_open {
                        self.select_open = false;
                    } else {
                        self.toast_message = None;
                    }
                    return Update::Rebuild;
                }
                Update::None
            }
            AppEvent::KeyDown { key } if key.key == Key::Tab => {
                let scope = if self.dialog_open {
                    cx.arena
                        .iter()
                        .find(|(_, node)| node.visible && node.role == SemanticRole::Dialog)
                        .map(|(id, _)| id)
                        .or_else(|| cx.arena.root())
                } else {
                    cx.arena.root()
                };
                if let Some(root) = scope {
                    let current = cx.arena.focused();
                    let next = focus_next(cx.arena, root, current).ok().flatten();
                    self.focused_input = next.and_then(|id| {
                        let node = cx.arena.get(id)?;
                        (node.role == SemanticRole::TextInput)
                            .then(|| node.label.as_deref() == Some("Write something longer…"))
                    });
                }
                Update::Rebuild
            }
            AppEvent::PointerDown { position, .. } => {
                if self.dialog_open {
                    if let Some((label, node)) = Self::label_of(cx.arena, position) {
                        let is_dialog = cx
                            .arena
                            .get(node)
                            .is_some_and(|n| n.role == SemanticRole::Dialog);
                        return if is_dialog {
                            self.dialog_open = false;
                            self.overlays.close_top();
                            Update::Rebuild
                        } else {
                            self.activate(&label)
                        };
                    }
                    // A press on the scrim dismisses the dialog.
                    self.dialog_open = false;
                    self.overlays.close_top();
                    return Update::Rebuild;
                }

                if let Some((label, node)) = Self::label_of(cx.arena, position) {
                    if self.select_open
                        && !matches!(
                            label.as_str(),
                            "Select" | "Choose…" | "Option A" | "Option B" | "Option C"
                        )
                    {
                        self.select_open = false;
                        self.overlays.close_top();
                    }
                    let is_text_input = cx
                        .arena
                        .get(node)
                        .is_some_and(|n| n.role == SemanticRole::TextInput);
                    self.focused_input =
                        is_text_input.then(|| label.as_str() == "Write something longer…");
                    if label == "Slider"
                        && let Some(bounds) = cx.arena.get(node).map(|node| node.bounds)
                    {
                        self.dragging_slider = true;
                        self.slider_bounds = bounds;
                        let inner = (bounds.width - 16.0).max(1.0);
                        let ratio = ((position.x - bounds.x - 8.0) / inner).clamp(0.0, 1.0);
                        self.slider = ratio;
                        self.progress = ratio;
                        let _ = set_focus(cx.arena, Some(node));
                        return Update::Rebuild;
                    }
                    if matches!(label.as_str(), "Select" | "Choose…")
                        && let Some(bounds) = cx.arena.get(node).map(|node| node.bounds)
                    {
                        self.select_anchor = bounds;
                    }
                    let _ = set_focus(cx.arena, Some(node));
                    let update = self.activate(&label);
                    if update == Update::None {
                        return Update::Rebuild;
                    }
                    return update;
                }

                self.focused_input = None;
                if self.select_open {
                    self.select_open = false;
                    self.overlays.close_top();
                    return Update::Rebuild;
                }
                Update::None
            }
            AppEvent::PointerMoved(position) => {
                if self.dragging_slider && !self.slider_bounds.is_empty() {
                    let inner = (self.slider_bounds.width - 16.0).max(1.0);
                    let ratio = ((position.x - self.slider_bounds.x - 8.0) / inner).clamp(0.0, 1.0);
                    if (ratio - self.slider).abs() > 0.002 {
                        self.slider = ratio;
                        self.progress = ratio;
                        return Update::Rebuild;
                    }
                }
                Update::None
            }
            AppEvent::PointerUp { .. } => {
                self.dragging_slider = false;
                Update::None
            }
            AppEvent::Scroll { delta_y, .. } => self.scroll_list(delta_y),
            AppEvent::Text(_) | AppEvent::ImePreedit { .. } | AppEvent::KeyDown { .. } => {
                self.type_into_focus(&event, cx)
            }
            _ => Update::None,
        }
    }

    fn background(&self) -> Color {
        self.theme().bg
    }

    fn title(&self) -> Option<String> {
        Some(format!("Zelo — Gallery ({})", self.tab))
    }
}

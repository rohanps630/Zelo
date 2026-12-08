//! Polished interactive gallery: every widget, a live theme toggle, a scrolling
//! card, a tooltip, a command menu, and a 100,000-row virtual list tab.

use crate::app::{App, AppEvent, Cx, Update};
use zelo_core::{AlignItems, Color, FlexWrap, FontWeight, Point, Rect, SpringConfig, SpringTrack};
mod containers;
mod events;
mod tabs;

use zelo_kit::{
    ButtonVariant, El, MenuItem, OverlayHost, ScrollState, TextEdit, Theme, VirtualList, badge,
    button_styled, col, dialog, menu, row, select_menu, tabs as tab_strip, text, toast, tooltip,
};

/// Minimum width a card keeps before its row wraps it onto its own line.
pub(super) const CARD_MIN_WIDTH: f32 = 220.0;
/// Vertical offset that seats an overlay just below the control it anchors to.
pub(super) const OVERLAY_GAP: f32 = 2.0;

const LIST_ROWS: usize = 100_000;
const ROW_HEIGHT: f32 = 28.0;
const LIST_HEIGHT: f32 = 320.0;

/// Rows mounted inside the Containers-tab scroll view.
const SCROLL_ROWS: usize = 12;
const SCROLL_ROW_HEIGHT: f32 = 24.0;
const SCROLL_HEIGHT: f32 = 132.0;
const SCROLL_GAP: f32 = 4.0;
const SCROLL_PAD: f32 = 10.0;

/// Labels of the three gallery tabs.
const TAB_LABELS: [&str; 3] = ["Controls", "Containers", "Rows"];

/// Placeholder of the single-line input, which doubles as its semantic label.
const INPUT_HINT: &str = "Type your name…";
/// Placeholder of the multi-line textarea, which doubles as its semantic label.
const AREA_HINT: &str = "Write something longer…";

/// Commands offered by the Containers-tab context menu.
const MENU_ITEMS: [MenuItem<'static>; 5] = [
    MenuItem::new("Duplicate").shortcut("⌘D"),
    MenuItem::new("Rename").shortcut("⌘R"),
    MenuItem::divider(),
    MenuItem::new("Delete").shortcut("⌫").destructive(),
    MenuItem::new("Disabled").disabled(),
];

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
    slider_bounds: Rect,
    progress: f32,
    checked: bool,
    radio: usize,
    toggled: bool,
    select_open: bool,
    select_anchor: Rect,
    selected_option: Option<usize>,
    menu_open: bool,
    menu_anchor: Rect,
    tooltip_visible: bool,
    tooltip_anchor: Rect,
    last_pointer: Point,
    dialog_open: bool,
    toast_message: Option<String>,
    list: VirtualList,
    scroll: ScrollState,
    overlays: OverlayHost,
}

impl Gallery {
    /// Gallery running on the dark ramp.
    #[must_use]
    pub fn new() -> Self {
        Self::with_theme(true)
    }

    /// Gallery on the dark ramp when `dark`, else on the light one.
    #[must_use]
    pub fn with_theme(dark: bool) -> Self {
        let mut list = VirtualList::new(LIST_ROWS, ROW_HEIGHT).with_overscan(3);
        list.set_viewport_height(LIST_HEIGHT);
        let mut gallery = Self {
            dark,
            tab: 0,
            input: TextEdit::single_line().with_placeholder(INPUT_HINT),
            area: TextEdit::multiline().with_placeholder(AREA_HINT),
            switch_on: false,
            switch_spring: SpringTrack::new(0.0, SpringConfig::SNAPPY),
            slider: 0.62,
            dragging_slider: false,
            slider_bounds: Rect::ZERO,
            progress: 0.62,
            checked: true,
            radio: 1,
            toggled: false,
            select_open: false,
            select_anchor: Rect::ZERO,
            selected_option: None,
            menu_open: false,
            menu_anchor: Rect::ZERO,
            tooltip_visible: false,
            tooltip_anchor: Rect::ZERO,
            last_pointer: Point::ZERO,
            dialog_open: false,
            toast_message: None,
            list,
            scroll: ScrollState::new(scroll_content_height()).with_viewport(SCROLL_HEIGHT),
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
            "Menu" => {
                self.menu_open = !self.menu_open;
                if self.menu_open {
                    self.overlays.open_menu();
                } else {
                    self.overlays.close_top();
                }
            }
            "Duplicate" | "Rename" | "Delete" => {
                if self.menu_open {
                    self.menu_open = false;
                    self.overlays.close_top();
                }
                self.show_toast(label);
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

    /// True when `label` is one of the commands the context menu offers.
    fn is_menu_command(label: &str) -> bool {
        MENU_ITEMS
            .iter()
            .any(|item| !item.is_divider() && !item.disabled && item.label == label)
    }
}

/// Full height of the Containers-tab scroll view content, in logical pixels.
fn scroll_content_height() -> f32 {
    SCROLL_PAD * 2.0
        + SCROLL_ROWS as f32 * SCROLL_ROW_HEIGHT
        + (SCROLL_ROWS.saturating_sub(1)) as f32 * SCROLL_GAP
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
        let mode = self.theme_label();
        let mut root = col().p(theme.space_xl).gap(theme.space_md).bg(theme.bg);

        // The header wraps, so the theme toggle drops below the title on a
        // 320px window instead of overflowing the canvas.
        root = root.child(
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .wrap(FlexWrap::Wrap)
                .children([
                    col().gap(theme.space_xs / 2.0).flex_grow(1.0).children([
                        text("Zelo Gallery")
                            .font_size(theme.font_heading)
                            .font_weight(FontWeight::Bold)
                            .fg(theme.text),
                        text("CPU-first native Rust UI")
                            .font_size(theme.font_sm)
                            .fg(theme.text_muted),
                    ]),
                    badge(&theme, "CPU", true),
                    button_styled(
                        &theme,
                        "Dialog",
                        ButtonVariant::Secondary,
                        cx.state_of("Dialog"),
                    ),
                    button_styled(&theme, mode, ButtonVariant::Primary, cx.state_of(mode)),
                ]),
        );

        let strip = tab_strip(&theme, &TAB_LABELS, self.tab, |label| cx.state_of(label));
        root = root.child(strip);

        let content = match self.tab {
            1 => self.containers_tab(&theme, cx),
            2 => self.list_tab(&theme, cx),
            _ => self.controls_tab(&theme, cx),
        };
        root = root.child(
            col()
                .flex_grow(1.0)
                .p(theme.space_xs)
                .gap(0.0)
                .overflow(zelo_core::Overflow::Hidden)
                .child(content),
        );

        if self.select_open {
            let anchor = self.select_anchor;
            let width = anchor
                .width
                .max(120.0)
                .min((cx.viewport.width - theme.space_sm * 2.0).max(120.0));
            let left = anchor
                .x
                .min((cx.viewport.width - width - theme.space_sm).max(theme.space_sm));
            root = root.child(
                select_menu(
                    &theme,
                    &["Option A", "Option B", "Option C"],
                    selected,
                    width,
                    |option| cx.state_of(option),
                )
                .at(anchor.y + anchor.height + OVERLAY_GAP, left),
            );
        }

        if self.menu_open {
            let anchor = self.menu_anchor;
            let left = anchor
                .x
                .min((cx.viewport.width - 200.0 - theme.space_sm).max(theme.space_sm));
            root = root.child(
                menu(&theme, &MENU_ITEMS, |label| cx.state_of(label))
                    .at(anchor.y + anchor.height + OVERLAY_GAP, left),
            );
        }

        if self.tooltip_visible && !self.dialog_open {
            let mut anchor = self.tooltip_anchor;
            anchor.x = anchor
                .x
                .min((cx.viewport.width - 210.0).max(theme.space_sm));
            root = root.child(tooltip(&theme, "CPU-first: one core, 0% idle", anchor));
        }

        if self.dialog_open {
            root = root.child(dialog(
                &theme,
                "Delete everything?",
                text("This is a modal overlay with a scrim and focus trapping.")
                    .font_size(theme.font_md)
                    .fg(theme.text_secondary),
                row().gap(theme.space_sm).children([
                    button_styled(
                        &theme,
                        "Close",
                        ButtonVariant::Secondary,
                        cx.state_of("Close"),
                    ),
                    button_styled(
                        &theme,
                        "Confirm",
                        ButtonVariant::Primary,
                        cx.state_of("Confirm"),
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

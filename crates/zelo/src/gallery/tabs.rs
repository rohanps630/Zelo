//! Gallery tab views: Controls, Containers, and the 100k-row VirtualList tab.

use zelo_core::AlignItems;
use zelo_kit::{
    ButtonVariant, El, Theme, badge, button_styled, card, checkbox, col, progress, radio, row,
    scroll_view, select, slider, switch, text, toggle,
};

use super::{Gallery, LIST_HEIGHT, LIST_ROWS, ROW_HEIGHT};

impl Gallery {
    pub(super) fn controls_tab(&mut self, theme: &Theme) -> El {
        let buttons = card(
            theme,
            "Buttons",
            row().gap(8.0).children([
                button_styled(theme, "Primary", ButtonVariant::Primary, true),
                button_styled(theme, "Secondary", ButtonVariant::Secondary, true),
                button_styled(theme, "Ghost", ButtonVariant::Ghost, true),
                button_styled(theme, "Disabled", ButtonVariant::Primary, false),
            ]),
        );

        let toggles = card(
            theme,
            "Toggle & Switch",
            row().gap(12.0).align(AlignItems::Center).children([
                toggle(theme, "Toggle", self.toggled).label("Toggle"),
                switch(theme, self.switch_on, self.switch_thumb).label("Switch"),
            ]),
        );

        let choices = card(
            theme,
            "Checkbox & Radio",
            row().gap(14.0).align(AlignItems::Center).children([
                checkbox(theme, "Checked", self.checked).label("Checkbox"),
                radio(theme, "Radio A", self.radio == 0).label("Radio A"),
                radio(theme, "Radio B", self.radio == 1).label("Radio B"),
                radio(theme, "Radio C", self.radio == 2).label("Radio C"),
            ]),
        );

        let ranges = card(
            theme,
            "Slider & Progress",
            col().gap(10.0).children([
                slider(theme, self.slider, 220.0),
                progress(theme, self.progress, 220.0),
            ]),
        );

        let text_fields = card(
            theme,
            "Text input",
            col().gap(8.0).children([
                self.input
                    .view_focused(theme, self.focused_input == Some(false)),
                badge(theme, "IME ready", false).align_self(zelo_core::AlignSelf::Start),
            ]),
        );

        col().gap(12.0).children([
            row()
                .gap(12.0)
                .children([buttons.flex_grow(1.0), toggles.flex_grow(1.0)]),
            row()
                .gap(12.0)
                .children([choices.flex_grow(1.0), ranges.flex_grow(1.0)]),
            text_fields,
        ])
    }

    pub(super) fn containers_tab(&mut self, theme: &Theme) -> El {
        let selected = self
            .selected_option
            .map(|index| ["Option A", "Option B", "Option C"][index]);

        let list = scroll_view(
            theme,
            120.0,
            col().gap(6.0).p(10.0).children((0..6).map(|index| {
                text(format!("Scrolled row {index}"))
                    .font_size(13.0)
                    .fg(theme.text)
                    .h(22.0)
            })),
        );

        col().gap(12.0).children([
            row().gap(12.0).children([
                card(
                    theme,
                    "Badges & Toast",
                    row().gap(8.0).children([
                        badge(theme, "new", true),
                        badge(theme, "idle", false),
                        button_styled(theme, "Toast", ButtonVariant::Secondary, true)
                            .label("Toast"),
                    ]),
                )
                .flex_grow(1.0),
                card(
                    theme,
                    "Select",
                    select(theme, "Choose…", selected).label("Select"),
                )
                .flex_grow(1.0),
            ]),
            row().gap(12.0).children([
                card(theme, "Scroll view", list).flex_grow(1.0),
                card(
                    theme,
                    "Textarea",
                    self.area
                        .view_focused(theme, self.focused_input == Some(true)),
                )
                .flex_grow(1.0),
            ]),
        ])
    }

    pub(super) fn list_tab(&mut self, theme: &Theme) -> El {
        let range = self.list.visible_range();
        let content = col()
            .gap(0.0)
            .scroll_offset(self.list.lead_offset())
            .children(
                (range.start..range.end)
                    .map(|index| {
                        text(format!("Row {index} of {LIST_ROWS}"))
                            .font_size(13.0)
                            .fg(theme.text)
                            .px(12.0, 6.0)
                            .h(ROW_HEIGHT)
                    })
                    .collect::<Vec<_>>(),
            );

        let offset = self.list.offset();
        let caption = format!(
            "100,000 rows · offset {:.0}px · {} rows mounted",
            offset,
            range.len()
        );

        col().gap(10.0).children([
            row().gap(8.0).children([
                text(caption)
                    .font_size(12.0)
                    .fg(theme.text_muted)
                    .flex_grow(1.0),
                badge(theme, "virtualized", true),
            ]),
            scroll_view(theme, LIST_HEIGHT, content),
        ])
    }
}

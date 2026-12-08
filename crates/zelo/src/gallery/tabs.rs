//! Gallery tab views: Controls, Containers, and the 100k-row VirtualList tab.

use zelo_core::{AlignItems, AlignSelf, FlexWrap, FontWeight, SemanticRole, TextAlign};
use zelo_kit::{
    ButtonVariant, El, InteractionState, Theme, badge, button_styled, card, checkbox, col,
    progress, radio, row, scroll_view, scrollbar, select, slider, switch, text, toggle,
};

use super::{ControlStates, Gallery, LIST_HEIGHT, LIST_ROWS, ROW_HEIGHT};

impl Gallery {
    pub(super) fn controls_tab(&mut self, theme: &Theme, states: &ControlStates) -> El {
        let buttons = card(
            theme,
            "Buttons",
            row().gap(8.0).wrap(FlexWrap::Wrap).children([
                button_styled(
                    theme,
                    "Primary",
                    ButtonVariant::Primary,
                    states.of("Primary"),
                ),
                button_styled(
                    theme,
                    "Secondary",
                    ButtonVariant::Secondary,
                    states.of("Secondary"),
                ),
                button_styled(theme, "Ghost", ButtonVariant::Ghost, states.of("Ghost")),
                button_styled(
                    theme,
                    "Disabled",
                    ButtonVariant::Primary,
                    InteractionState::IDLE.disable(),
                ),
            ]),
        );

        let toggles = card(
            theme,
            "Toggle & Switch",
            row().gap(12.0).align(AlignItems::Center).children([
                toggle(theme, "Toggle", self.toggled, states.of("Toggle")),
                switch(
                    theme,
                    "Switch",
                    self.switch_on,
                    self.switch_spring.value,
                    states.of("Switch"),
                ),
            ]),
        );

        let choices = card(
            theme,
            "Checkbox & Radio",
            row()
                .gap(14.0)
                .align(AlignItems::Center)
                .wrap(FlexWrap::Wrap)
                .children([
                    checkbox(theme, "Checkbox", self.checked, states.of("Checkbox")),
                    radio(theme, "Radio A", self.radio == 0, states.of("Radio A")),
                    radio(theme, "Radio B", self.radio == 1, states.of("Radio B")),
                    radio(theme, "Radio C", self.radio == 2, states.of("Radio C")),
                ]),
        );

        let ranges = card(
            theme,
            "Slider & Progress",
            col().gap(12.0).children([
                slider(theme, self.slider, 220.0, states.of("Slider")),
                progress(theme, self.progress, 220.0),
            ]),
        );

        let inputs = card(
            theme,
            "Text input",
            col().gap(8.0).children([
                self.input.view_state(theme, states.of("Type your name…")),
                badge(theme, "IME ready", false).align_self(AlignSelf::Start),
            ]),
        );

        col().gap(12.0).children([
            row().gap(12.0).children([
                buttons.flex_grow(1.0).flex_basis(0.0),
                toggles.flex_grow(1.0).flex_basis(0.0),
            ]),
            row().gap(12.0).children([
                choices.flex_grow(1.0).flex_basis(0.0),
                ranges.flex_grow(1.0).flex_basis(0.0),
            ]),
            inputs,
        ])
    }

    pub(super) fn containers_tab(&mut self, theme: &Theme, states: &ControlStates) -> El {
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
                    row().gap(8.0).align(AlignItems::Center).children([
                        badge(theme, "new", true),
                        badge(theme, "idle", false),
                        button_styled(theme, "Toast", ButtonVariant::Secondary, states.of("Toast")),
                    ]),
                )
                .flex_grow(1.0)
                .flex_basis(0.0),
                card(
                    theme,
                    "Select",
                    select(theme, "Choose…", selected, states.of("Select")).label("Select"),
                )
                .flex_grow(1.0)
                .flex_basis(0.0),
            ]),
            row().gap(12.0).children([
                card(theme, "Scroll view", list)
                    .flex_grow(1.0)
                    .flex_basis(0.0),
                card(
                    theme,
                    "Textarea",
                    self.area
                        .view_state(theme, states.of("Write something longer…")),
                )
                .flex_grow(1.0)
                .flex_basis(0.0),
            ]),
        ])
    }

    pub(super) fn list_tab(&mut self, theme: &Theme, states: &ControlStates) -> El {
        let range = self.list.visible_range();
        let content = col()
            .gap(0.0)
            .scroll_offset(self.list.lead_offset())
            .children(
                (range.start..range.end)
                    .map(|index| {
                        let label = format!("Row {index}");
                        let state = states.of(&label);
                        let fill = if state.is_pressed() {
                            theme.surface_active
                        } else if state.is_hovered() {
                            theme.surface_hover
                        } else if index % 2 == 0 {
                            theme.surface
                        } else {
                            theme.input_bg
                        };
                        row()
                            .role(SemanticRole::Button)
                            .label(label.as_str())
                            .align(AlignItems::Center)
                            .gap(10.0)
                            .h(ROW_HEIGHT)
                            .px(12.0, 6.0)
                            .bg(fill)
                            .children([
                                text(format!("{index:>6}"))
                                    .font_size(11.0)
                                    .fg(theme.text_muted)
                                    .w(64.0)
                                    .text_align(TextAlign::End),
                                text(format!("Row {index} of {LIST_ROWS}"))
                                    .font_size(13.0)
                                    .fg(theme.text),
                            ])
                    })
                    .collect::<Vec<_>>(),
            );

        let offset = self.list.offset();
        let caption = format!(
            "100,000 rows · offset {offset:.0}px · {} rows mounted",
            range.len()
        );

        col().gap(10.0).children([
            row().gap(8.0).children([
                text(caption)
                    .font_size(12.0)
                    .font_weight(FontWeight::Regular)
                    .fg(theme.text_muted)
                    .flex_grow(1.0),
                badge(theme, "virtualized", true),
            ]),
            scroll_view(theme, LIST_HEIGHT, content).child(scrollbar(
                theme,
                LIST_HEIGHT,
                offset,
                self.list.max_scroll(),
            )),
        ])
    }
}

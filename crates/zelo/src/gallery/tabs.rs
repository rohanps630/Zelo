//! Gallery tab views: the Controls tab and the 100k-row VirtualList tab.

use crate::app::Cx;
use zelo_core::{AlignItems, AlignSelf, FlexWrap, FontWeight, SemanticRole, TextAlign};
use zelo_kit::{
    ButtonVariant, El, InteractionState, Theme, badge, button_styled, card, checkbox, col,
    progress, radio, row, scroll_view, scrollbar, slider, switch, text, toggle,
};

use super::{CARD_MIN_WIDTH, Gallery, INPUT_HINT, LIST_HEIGHT, LIST_ROWS, ROW_HEIGHT};

/// Fraction of the window a slider track takes, before its clamps.
const SLIDER_FRACTION: f32 = 0.3;
/// Width of the row index column in the virtualized list.
const INDEX_WIDTH: f32 = 64.0;

impl Gallery {
    pub(super) fn controls_tab(&mut self, theme: &Theme, cx: &Cx<'_>) -> El {
        let buttons = card(
            theme,
            "Buttons",
            row().gap(theme.space_sm).wrap(FlexWrap::Wrap).children([
                button_styled(
                    theme,
                    "Primary",
                    ButtonVariant::Primary,
                    cx.state_of("Primary"),
                ),
                button_styled(
                    theme,
                    "Secondary",
                    ButtonVariant::Secondary,
                    cx.state_of("Secondary"),
                ),
                button_styled(theme, "Ghost", ButtonVariant::Ghost, cx.state_of("Ghost")),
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
            row()
                .gap(theme.space_md)
                .align(AlignItems::Center)
                .children([
                    toggle(theme, "Toggle", self.toggled, cx.state_of("Toggle")),
                    switch(
                        theme,
                        "Switch",
                        self.switch_on,
                        self.switch_spring.value,
                        cx.state_of("Switch"),
                    ),
                ]),
        );

        let choices = card(
            theme,
            "Checkbox & Radio",
            row()
                .gap(theme.space_md)
                .align(AlignItems::Center)
                .wrap(FlexWrap::Wrap)
                .children([
                    checkbox(theme, "Checkbox", self.checked, cx.state_of("Checkbox")),
                    radio(theme, "Radio A", self.radio == 0, cx.state_of("Radio A")),
                    radio(theme, "Radio B", self.radio == 1, cx.state_of("Radio B")),
                    radio(theme, "Radio C", self.radio == 2, cx.state_of("Radio C")),
                ]),
        );

        let track = (cx.viewport.width * SLIDER_FRACTION).clamp(120.0, 220.0);
        let ranges = card(
            theme,
            "Slider & Progress",
            col().gap(theme.space_md).children([
                slider(theme, self.slider, track, cx.state_of("Slider")),
                progress(theme, self.progress, track),
            ]),
        );

        let inputs = card(
            theme,
            "Text input",
            col().gap(theme.space_sm).children([
                self.input.view_state(theme, cx.state_of(INPUT_HINT)),
                badge(theme, "IME ready", false).align_self(AlignSelf::Start),
            ]),
        );

        // Each pair of cards wraps onto its own line once the window is too
        // narrow to give both of them a readable width.
        col().gap(theme.space_md).children([
            row().gap(theme.space_md).wrap(FlexWrap::Wrap).children([
                buttons.flex_grow(1.0).flex_basis(0.0).min_w(CARD_MIN_WIDTH),
                toggles.flex_grow(1.0).flex_basis(0.0).min_w(CARD_MIN_WIDTH),
            ]),
            row().gap(theme.space_md).wrap(FlexWrap::Wrap).children([
                choices.flex_grow(1.0).flex_basis(0.0).min_w(CARD_MIN_WIDTH),
                ranges.flex_grow(1.0).flex_basis(0.0).min_w(CARD_MIN_WIDTH),
            ]),
            inputs,
        ])
    }

    pub(super) fn list_tab(&mut self, theme: &Theme, cx: &Cx<'_>) -> El {
        let range = self.list.visible_range();
        let content = col()
            .gap(0.0)
            .scroll_offset(self.list.lead_offset())
            .children(
                (range.start..range.end)
                    .map(|index| {
                        let label = format!("Row {index}");
                        let state = cx.state_of(&label);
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
                            .focusable(true)
                            .label(label.as_str())
                            .align(AlignItems::Center)
                            .gap(10.0)
                            .h(ROW_HEIGHT)
                            .px(12.0, 6.0)
                            .bg(fill)
                            .children([
                                text(format!("{index:>6}"))
                                    .font_size(theme.font_xs)
                                    .fg(theme.text_muted)
                                    .w(INDEX_WIDTH)
                                    .text_align(TextAlign::End),
                                text(format!("Row {index} of {LIST_ROWS}"))
                                    .font_size(theme.font_md)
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

        col().gap(theme.space_sm).children([
            row().gap(theme.space_sm).wrap(FlexWrap::Wrap).children([
                text(caption)
                    .font_size(theme.font_sm)
                    .font_weight(FontWeight::Regular)
                    .fg(theme.text_muted)
                    .flex_grow(1.0)
                    .flex_shrink(1.0)
                    .min_w(0.0),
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

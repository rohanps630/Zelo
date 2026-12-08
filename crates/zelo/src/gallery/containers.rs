//! Gallery "Containers" tab: badges, toast & menu triggers, select, the live
//! scroll view card, and the multi-line textarea.

use crate::app::Cx;
use zelo_core::{AlignItems, Color, FlexWrap, Overflow, SemanticRole, TextAlign};
use zelo_kit::{
    ButtonVariant, El, Theme, badge, button_styled, card, col, divider, row, scroll_view_stateful,
    select, text,
};

use super::{
    AREA_HINT, CARD_MIN_WIDTH, Gallery, SCROLL_GAP, SCROLL_HEIGHT, SCROLL_PAD, SCROLL_ROW_HEIGHT,
    SCROLL_ROWS, scroll_content_height,
};

impl Gallery {
    pub(super) fn containers_tab(&mut self, theme: &Theme, cx: &Cx<'_>) -> El {
        let selected = self
            .selected_option
            .map(|index| ["Option A", "Option B", "Option C"][index]);

        let badges = card(
            theme,
            "Badges & Toast",
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .wrap(FlexWrap::Wrap)
                .children([
                    badge(theme, "new", true),
                    badge(theme, "idle", false),
                    button_styled(
                        theme,
                        "Toast",
                        ButtonVariant::Secondary,
                        cx.state_of("Toast"),
                    ),
                    button_styled(theme, "Menu", ButtonVariant::Secondary, cx.state_of("Menu"))
                        .expanded(self.menu_open),
                ]),
        )
        .flex_grow(1.0)
        .flex_basis(0.0)
        .min_w(CARD_MIN_WIDTH);

        let select_card = card(
            theme,
            "Select menu",
            select(theme, "Choose…", selected, cx.state_of("Select"))
                .label("Select")
                .expanded(self.select_open),
        )
        .flex_grow(1.0)
        .flex_basis(0.0)
        .min_w(CARD_MIN_WIDTH);

        let rows = col().gap(SCROLL_GAP).p(SCROLL_PAD).children(
            (0..SCROLL_ROWS)
                .map(|index| {
                    let label = format!("Scrolled row {index}");
                    let state = cx.state_of(&label);
                    let fill = if state.is_pressed() {
                        theme.surface_active
                    } else if state.is_hovered() {
                        theme.surface_hover
                    } else {
                        Color::TRANSPARENT
                    };
                    row()
                        .role(SemanticRole::Button)
                        .focusable(true)
                        .label(label.as_str())
                        .align(AlignItems::Center)
                        .h(SCROLL_ROW_HEIGHT)
                        .px(theme.space_sm, 0.0)
                        .bg(fill)
                        .radius(theme.radius_sm)
                        .child(
                            text(label.clone())
                                .font_size(theme.font_sm)
                                .fg(theme.text)
                                .text_align(TextAlign::Start),
                        )
                })
                .collect::<Vec<_>>(),
        );

        // The card owns the scroll state, so wheel scrolling moves the rows
        // under the viewport instead of clipping them away for good.
        self.scroll.set_viewport_height(SCROLL_HEIGHT);
        self.scroll.set_content_height(scroll_content_height());
        let scroller =
            scroll_view_stateful(theme, SCROLL_HEIGHT, &self.scroll, rows).label("Scroll view box");

        let textarea = card(
            theme,
            "Textarea",
            col()
                .gap(theme.space_sm - 2.0)
                .overflow(Overflow::Hidden)
                .child(self.area.view_state(theme, cx.state_of(AREA_HINT))),
        )
        .flex_grow(1.0)
        .flex_basis(0.0)
        .min_w(CARD_MIN_WIDTH);

        // Both pairs of cards wrap onto separate lines on a narrow window,
        // so each one keeps a readable width instead of overflowing.
        col().gap(theme.space_md).children([
            row()
                .gap(theme.space_md)
                .wrap(FlexWrap::Wrap)
                .children([badges, select_card]),
            divider(theme),
            row().gap(theme.space_md).wrap(FlexWrap::Wrap).children([
                card(theme, "Scroll view", scroller)
                    .flex_grow(1.0)
                    .flex_basis(0.0)
                    .min_w(CARD_MIN_WIDTH),
                textarea,
            ]),
        ])
    }
}

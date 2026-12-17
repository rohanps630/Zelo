//! Pure-Rust chained styling API, semantic theme tokens, and retained element builders.

pub mod el;
pub mod grapheme;
pub mod interaction;
pub mod overlay;
pub mod scroll;
pub mod style;
pub mod text_edit;
pub mod theme;
pub mod virtual_list;
pub mod widgets;

pub use el::{El, MAX_EL_DEPTH, PlannedNode};
pub use grapheme::{next_grapheme, previous_grapheme, snap_grapheme};
pub use interaction::InteractionState;
pub use overlay::{OverlayHost, OverlayKind};
pub use scroll::{ScrollState, ScrollThumbMetrics};
pub use style::Style;
pub use text_edit::{ClipboardText, EditOutcome, TextEdit};
pub use theme::{ControlSize, TextRole, TextStyle, Theme};
pub use virtual_list::VirtualList;
pub use widgets::*;
pub use zelo_core::{GridTrack, ImageFit, ImageId};

/// Convenience constructor for a column container.
#[must_use]
#[track_caller]
pub fn col() -> El {
    El::col()
}

/// Convenience constructor for a row container.
#[must_use]
#[track_caller]
pub fn row() -> El {
    El::row()
}

/// Convenience constructor for a CSS Grid container with the given column tracks.
#[must_use]
#[track_caller]
pub fn grid(columns: impl Into<Vec<GridTrack>>) -> El {
    El::grid(columns)
}

/// Convenience constructor for a text element.
#[must_use]
#[track_caller]
pub fn text(content: impl Into<String>) -> El {
    El::text(content)
}

/// Convenience constructor for a focusable button element.
#[must_use]
#[track_caller]
pub fn button(label: impl Into<String>) -> El {
    El::button(label)
}

/// Convenience constructor for an image element backed by an uploaded [`ImageId`].
#[must_use]
#[track_caller]
pub fn image(id: ImageId) -> El {
    El::new().image(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_core::{
        AlignItems, AlignSelf, Arena, FlexWrap, FramePhase, JustifyContent, Size, TextAlign,
        compute_layout,
    };

    #[test]
    fn chained_builders_mount_and_lay_out() -> Result<(), Box<dyn std::error::Error>> {
        let theme = Theme::dark();
        let mut arena = Arena::new();
        let root = col()
            .p(theme.space_lg)
            .gap(theme.space_md)
            .bg(theme.bg)
            .children([
                text("Chained styling").font_size(20.0).fg(theme.text),
                row()
                    .gap(8.0)
                    .align(AlignItems::Center)
                    .align_self(AlignSelf::Start)
                    .justify(JustifyContent::Start)
                    .wrap(FlexWrap::NoWrap)
                    .children([
                        button("Primary").bg(theme.accent).fg(theme.accent_text),
                        button("Secondary")
                            .bg(theme.surface)
                            .border(theme.border_hairline, theme.border)
                            .radius(theme.radius_sm),
                    ])
                    .text_align(TextAlign::Start)
                    .min_w(100.0)
                    .max_w(600.0)
                    .min_h(40.0)
                    .max_h(80.0)
                    .flex_shrink(1.0),
            ])
            .mount(&mut arena)?;

        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(600.0, 400.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;

        let children = arena
            .get(root)
            .map(|node| node.children.to_vec())
            .unwrap_or_default();
        assert_eq!(children.len(), 2);
        for child in children {
            let bounds = arena.get(child).map(|node| node.bounds);
            assert!(bounds.is_some_and(|rect| !rect.is_empty()));
        }
        Ok(())
    }

    #[test]
    fn monospace_builder_sets_the_node_family() {
        use zelo_core::FontFamily;
        assert_eq!(
            text("code").monospace().node().font_family,
            FontFamily::Monospace
        );
        assert_eq!(text("prose").node().font_family, FontFamily::Sans);
        assert_eq!(
            text("prose")
                .font_family(FontFamily::Monospace)
                .node()
                .font_family,
            FontFamily::Monospace
        );
    }

    #[test]
    fn button_labels_never_wrap_out_of_the_pill() {
        // A button whose label wraps spills a second line outside its
        // fixed height (observed in the catalog at narrow widths).
        let el = button("Orientation: Vertical");
        assert!(!el.node().wrap, "button labels must not wrap");
        let auto = button_auto(
            &Theme::dark(),
            "Orientation: Vertical",
            ButtonVariant::Secondary,
            true,
        );
        assert!(!auto.node().wrap, "button_auto labels must not wrap");
    }

    #[test]
    fn button_hover_and_press_are_fill_only_and_focus_is_the_outer_ring() {
        // Phase 3 (B2/B3): hover/press must never thicken a border — that
        // read as focus/pressed — and focus is the shared outer ring.
        let theme = Theme::dark();
        let auto = button_auto(&theme, "Save", ButtonVariant::Secondary, true);
        let styles = auto.node().interaction_styles.clone();
        assert!(
            styles
                .as_deref()
                .is_some_and(|s| s.hover_border_width.is_none()
                    && s.hover_border_color.is_none()
                    && s.active_border_width.is_none()
                    && s.active_border_color.is_none()),
            "button_auto hover/press carry no border response"
        );
        assert!(
            styles
                .as_deref()
                .is_some_and(|s| s.focus_ring_color == Some(theme.focus_ring)
                    && s.focus_ring_width == Some(theme.border_thick)
                    && s.focus_ring_gap == Some(theme.focus_gap)),
            "button_auto focus is the outer ring"
        );
        // Stateful path: hovered/pressed styled buttons keep the resting
        // hairline; a focused one carries the specimen ring instead.
        let hovered = button_styled(
            &theme,
            "Save",
            ButtonVariant::Secondary,
            InteractionState::IDLE.hover(),
        );
        assert_eq!(
            hovered.node().border_width,
            theme.border_hairline,
            "button_styled hover is fill-only"
        );
        let pressed = button_styled(
            &theme,
            "Save",
            ButtonVariant::Primary,
            InteractionState::IDLE.press(),
        );
        assert_eq!(
            pressed.node().border_width,
            0.0,
            "button_styled press is fill-only"
        );
        let focused = button_styled(
            &theme,
            "Save",
            ButtonVariant::Primary,
            InteractionState::IDLE.focus(),
        );
        assert!(
            focused.node().paint_focus_ring,
            "focused specimen paints its ring"
        );
        assert_eq!(
            focused
                .node()
                .interaction_styles
                .as_deref()
                .and_then(|s| s.focus_ring_color),
            Some(theme.focus_ring),
            "focused primary rings in focus_ring (outer, past the gap)"
        );
        // Ghost rests borderless: its hover/press fill carries the affordance.
        let ghost = button_styled(
            &theme,
            "Later",
            ButtonVariant::Ghost,
            InteractionState::IDLE,
        );
        assert_eq!(ghost.node().border_width, 0.0);
        assert_eq!(ghost.node().border_color, zelo_core::Color::TRANSPARENT);
    }
}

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
pub use text_edit::TextEdit;
pub use theme::Theme;
pub use virtual_list::VirtualList;
pub use widgets::*;
pub use zelo_core::{GridTrack, ImageFit, ImageId};

/// Convenience constructor for a column container.
#[must_use]
pub fn col() -> El {
    El::col()
}

/// Convenience constructor for a row container.
#[must_use]
pub fn row() -> El {
    El::row()
}

/// Convenience constructor for a CSS Grid container with the given column tracks.
#[must_use]
pub fn grid(columns: impl Into<Vec<GridTrack>>) -> El {
    El::grid(columns)
}

/// Convenience constructor for a text element.
#[must_use]
pub fn text(content: impl Into<String>) -> El {
    El::text(content)
}

/// Convenience constructor for a focusable button element.
#[must_use]
pub fn button(label: impl Into<String>) -> El {
    El::button(label)
}

/// Convenience constructor for an image element backed by an uploaded [`ImageId`].
#[must_use]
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
}

//! Parity tests for the depth-96 worker layout path.

use crate::arena::{Node, PhaseError};
use crate::geometry::Size;
use crate::layout::compute_layout_with_measure;
use crate::text::{
    FontFamily, FontStyle, FontWeight, MeasureSpec, TextMeasure, TextOverflow, TextSpan,
};

/// A measure whose answer depends on *every* field the worker snapshot must
/// carry. `measure_text_spanned` deliberately answers without any style, so
/// the test fails if the deep path still uses it instead of the full spec.
#[derive(Default)]
struct StyleAwareMeasure;

impl TextMeasure for StyleAwareMeasure {
    fn measure_text(&mut self, text: &str, font_size: f32, _max_width: Option<f32>) -> Size {
        Size::new(text.len() as f32 * font_size, font_size)
    }

    fn measure_text_spanned(
        &mut self,
        text: &str,
        font_size: f32,
        _weight: FontWeight,
        _family: FontFamily,
        spans: &[TextSpan],
        max_width: Option<f32>,
    ) -> Size {
        let _ = (spans, max_width);
        Size::new(text.len() as f32 * font_size, font_size)
    }

    fn measure_text_full(
        &mut self,
        text: &str,
        font_size: f32,
        _max_width: Option<f32>,
        spec: MeasureSpec<'_>,
    ) -> Size {
        let spacing = spec.style.letter_spacing.unwrap_or(0.0);
        let line_height = spec.style.line_height.unwrap_or(1.0);
        let overflow = if spec.style.overflow.is_some() {
            5.0
        } else {
            0.0
        };
        let italic = if spec.font_style == FontStyle::Italic {
            7.0
        } else {
            0.0
        };
        let _ = spec.spans;
        Size::new(
            text.len() as f32 * (font_size + spacing) + overflow + italic,
            font_size * line_height,
        )
    }
}

fn styled_leaf() -> Node {
    Node {
        text: Some("abc".to_owned()),
        font_size: 10.0,
        font_style: FontStyle::Italic,
        line_height: Some(1.5),
        letter_spacing: Some(2.0),
        text_overflow: Some(TextOverflow::Ellipsis),
        ..Node::default()
    }
}

/// Builds `depth` wrapper nodes ending in the styled leaf; returns (root, leaf).
fn chain(
    arena: &mut crate::arena::Arena,
    depth: usize,
) -> Result<(crate::arena::NodeId, crate::arena::NodeId), PhaseError> {
    // `Start` alignment keeps the leaf's bounds equal to its measured size
    // instead of stretching it to the viewport width.
    let wrapper = || Node {
        layout: crate::layout::LayoutStyle {
            align: crate::layout::AlignItems::Start,
            ..crate::layout::LayoutStyle::default()
        },
        ..Node::default()
    };
    let mut parent = arena.insert(wrapper())?;
    let root = parent;
    for _ in 0..depth {
        let child = arena.insert(wrapper())?;
        arena.append_child(parent, child)?;
        parent = child;
    }
    let leaf = arena.insert(styled_leaf())?;
    arena.append_child(parent, leaf)?;
    Ok((root, leaf))
}

#[test]
fn deep_layout_measures_styled_text_like_shallow_layout() -> Result<(), PhaseError> {
    let viewport = Size::new(400.0, 300.0);

    let mut shallow_arena = crate::arena::Arena::new();
    let (shallow_root, shallow_leaf) = chain(&mut shallow_arena, 90)?;
    compute_layout_with_measure(
        &mut shallow_arena,
        shallow_root,
        viewport,
        &mut StyleAwareMeasure,
    )?;

    let mut deep_arena = crate::arena::Arena::new();
    let (deep_root, deep_leaf) = chain(&mut deep_arena, 100)?;
    compute_layout_with_measure(&mut deep_arena, deep_root, viewport, &mut StyleAwareMeasure)?;

    let size = |n: &Node| Size::new(n.bounds.width, n.bounds.height);
    let shallow = shallow_arena.get(shallow_leaf).map(size);
    let deep = deep_arena.get(deep_leaf).map(size);
    assert_eq!(
        shallow, deep,
        "the worker path must use the shallow measure"
    );
    assert_eq!(
        shallow,
        Some(Size::new(48.0, 15.0)),
        "(3 chars * (10 + 2 spacing)) + 5 overflow + 7 italic, 10 * 1.5 high"
    );
    Ok(())
}

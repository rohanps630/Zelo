//! Shared shaping + selection geometry (T21).
//!
//! `draw_text_run` and the GPU's selection rects must shape the same
//! layout with the same alignment/vertical-centering origin. Keeping
//! that single source here means the glyph mask and the decorations
//! agree, while selection/caret never enter the glyph mask key.

use std::sync::Arc;

use parley::layout::AlignmentOptions;
use parley::{BoundingBox, Layout};
use zelo_core::{Color, Point, Rect, TextAlign, TextOverflow};

use super::{TextDraw, TextEngine};

/// The shaped layout and physical-pixel origin (alignment and
/// vertical centering applied) of one text draw.
pub(crate) struct ShapedRun {
    pub(crate) layout: Arc<Layout<[u8; 4]>>,
    pub(crate) origin: Point,
}

/// One selection/caret rect in logical pixels, relative to the run's
/// paint origin, with the color resolved by the same rules the CPU
/// painter uses (T21).
#[derive(Debug, Clone, Copy)]
pub struct DecorationRect {
    pub rect: Rect,
    pub color: Color,
}

impl TextEngine {
    /// Shapes `draw` exactly as painting does, returning the layout
    /// plus its physical-pixel origin. Ellipsis candidates are owned
    /// by the shaped layout for the duration of the borrow.
    pub(crate) fn shape_for_draw(&mut self, draw: &TextDraw<'_>, scale: f32) -> ShapedRun {
        let scale = scale.max(1.0);
        let frame_width = (draw.frame.width * scale).max(0.0);
        let break_width = super::clip::break_width(draw.wrap, draw.frame.width);
        let owned_candidate: Option<String>;
        let mut layout =
            if draw.text_overflow == Some(TextOverflow::Ellipsis) && draw.frame.width > 0.0 {
                let full = self.build_layout(
                    draw.text,
                    draw.font_size,
                    draw.weight,
                    draw.family,
                    draw.font_style,
                    draw.tabular_nums,
                    scale,
                    None,
                    draw.spans,
                    draw.line_height,
                    draw.letter_spacing,
                );
                if full.width() <= frame_width {
                    full
                } else {
                    let boundaries = Self::grapheme_boundaries(draw.text);
                    owned_candidate = Some(self.ellipsize_candidate(
                        draw.text,
                        draw.font_size,
                        draw.weight,
                        draw.family,
                        draw.font_style,
                        draw.tabular_nums,
                        scale,
                        frame_width,
                        draw.spans,
                        draw.line_height,
                        draw.letter_spacing,
                        &boundaries,
                    ));
                    self.build_layout(
                        owned_candidate.as_deref().unwrap_or(""),
                        draw.font_size,
                        draw.weight,
                        draw.family,
                        draw.font_style,
                        draw.tabular_nums,
                        scale,
                        Some(draw.frame.width),
                        draw.spans,
                        draw.line_height,
                        draw.letter_spacing,
                    )
                }
            } else {
                self.build_layout(
                    draw.text,
                    draw.font_size,
                    draw.weight,
                    draw.family,
                    draw.font_style,
                    draw.tabular_nums,
                    scale,
                    break_width,
                    draw.spans,
                    draw.line_height,
                    draw.letter_spacing,
                )
            };
        if draw.align != TextAlign::Start {
            Arc::make_mut(&mut layout).align(
                super::alignment_for(draw.align),
                AlignmentOptions::default(),
            );
        }
        let vertical_offset = if draw.center_vertical {
            ((draw.frame.height * scale) - layout.height()).max(0.0) * 0.5
        } else {
            0.0
        };
        let align_offset = if draw.wrap {
            0.0
        } else {
            let extra = (frame_width - layout.width()).max(0.0);
            match draw.align {
                TextAlign::Center => extra * 0.5,
                TextAlign::End => extra,
                TextAlign::Start => 0.0,
            }
        };
        // The container origin is pixel-snapped: only glyph advances
        // (from parley's deterministic bundled-font shaping) may carry
        // a sub-pixel phase, and only at 1.0 DPR where that phase is
        // cross-OS reproducible (see `draw_text_run`).
        ShapedRun {
            layout,
            origin: Point::new(
                (draw.origin.x * scale).round() + align_offset,
                (draw.origin.y * scale).round() + vertical_offset,
            ),
        }
    }

    /// Selection and caret rects for `draw` (T21): logical pixels
    /// relative to the run origin, with colors resolved as the CPU
    /// painter resolves them. The GPU emits these as shaded rects
    /// instead of baking them into a glyph mask, so a caret blink or
    /// a selection change never re-rasterizes text.
    pub fn selection_rects(&mut self, draw: &TextDraw<'_>, scale: f32) -> Vec<DecorationRect> {
        let Some((start, end)) = draw.selection else {
            return Vec::new();
        };
        if draw.text.is_empty()
            || start > draw.text.len()
            || end > draw.text.len()
            || !draw.text.is_char_boundary(start)
            || !draw.text.is_char_boundary(end)
        {
            return Vec::new();
        }
        let scale = scale.max(1.0);
        let ShapedRun { layout, origin } = self.shape_for_draw(draw, scale);
        let logical = |box_: BoundingBox| {
            Rect::new(
                ((box_.x0 + f64::from(origin.x)) / f64::from(scale)) as f32,
                ((box_.y0 + f64::from(origin.y)) / f64::from(scale)) as f32,
                ((box_.x1 - box_.x0) / f64::from(scale)).max(0.0) as f32,
                ((box_.y1 - box_.y0) / f64::from(scale)).max(0.0) as f32,
            )
        };
        let (start, end) = (start.min(end), start.max(end));
        if start == end {
            let color = draw.caret_color.unwrap_or_else(|| {
                if draw.color.relative_luminance() > 0.3 {
                    Color::rgb(110, 168, 254)
                } else {
                    Color::rgb(26, 86, 210)
                }
            });
            let caret_w = (2.0 * scale).round().max(1.0);
            let cursor =
                parley::Cursor::from_byte_index(&layout, start, parley::Affinity::Downstream);
            return vec![DecorationRect {
                rect: logical(cursor.geometry(&layout, caret_w)),
                color,
            }];
        }
        let color = draw
            .selection_color
            .unwrap_or(Color::rgba(110, 168, 254, 140));
        let selection = parley::Selection::new(
            parley::Cursor::from_byte_index(&layout, start, parley::Affinity::Downstream),
            parley::Cursor::from_byte_index(&layout, end, parley::Affinity::Upstream),
        );
        let mut rects = Vec::new();
        selection.geometry_with(&layout, |box_, _line| {
            rects.push(DecorationRect {
                rect: logical(box_),
                color,
            });
        });
        rects
    }
}

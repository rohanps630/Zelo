//! Text-run decoration emission (pure move from `render.rs`).
//!
//! Selection and caret rects are independent shaded draws behind the glyph
//! mask, so a blink or a colour change never re-rasterizes the text.

use crate::encode::{DrawUniforms, rgba};
use crate::{Draw, GpuRenderer};
use zelo_core::{Color, FontStyle, FontWeight, Point, Size, TextAlign, TextSpan};

/// Every value the parent arm already destructured for one text run. Kept
/// together so the decoration seam stays a small signature.
pub(super) struct TextPaint<'a> {
    pub origin: Point,
    pub offset: Point,
    pub text: &'a str,
    pub font_size: f32,
    pub weight: FontWeight,
    pub family: zelo_core::FontFamily,
    pub font_style: FontStyle,
    pub tabular_nums: bool,
    pub color: Color,
    pub frame: Size,
    pub wrap: bool,
    pub align: TextAlign,
    pub center_vertical: bool,
    pub selection: Option<(usize, usize)>,
    pub spans: &'a [TextSpan],
    pub line_height: Option<f32>,
    pub letter_spacing: Option<f32>,
    pub text_overflow: Option<zelo_core::TextOverflow>,
    pub selection_color: Option<Color>,
    pub caret_color: Option<Color>,
}

/// Emits the selection/caret rects for `args`. Geometry comes from the same
/// parley layout the CPU painter uses (T35b), so backends agree at 1x and 2x.
pub(super) fn push_text_decorations(
    renderer: &mut GpuRenderer,
    draws: &mut Vec<Draw>,
    base: DrawUniforms,
    args: &TextPaint<'_>,
    scale: f32,
) {
    let decorations = renderer.resources.text_engine_mut().selection_rects(
        &zelo_cpu::TextDraw {
            origin: args.origin,
            text: args.text,
            font_size: args.font_size,
            weight: args.weight,
            family: args.family,
            font_style: args.font_style,
            tabular_nums: args.tabular_nums,
            color: args.color,
            frame: args.frame,
            wrap: args.wrap,
            align: args.align,
            center_vertical: args.center_vertical,
            selection: args.selection,
            spans: args.spans,
            line_height: args.line_height,
            letter_spacing: args.letter_spacing,
            text_overflow: args.text_overflow,
            selection_color: args.selection_color,
            caret_color: args.caret_color,
        },
        scale,
    );
    for decoration in decorations {
        let mut rect_uniforms = base;
        let rect = decoration.rect;
        rect_uniforms.rect = [
            (args.origin.x + args.offset.x + rect.x) * scale,
            (args.origin.y + args.offset.y + rect.y) * scale,
            rect.width * scale,
            rect.height * scale,
        ];
        rect_uniforms.radius = 0.0;
        rect_uniforms.kind = 0.0;
        rect_uniforms.fill = rgba(decoration.color);
        draws.push(Draw::Shaded(rect_uniforms));
    }
}

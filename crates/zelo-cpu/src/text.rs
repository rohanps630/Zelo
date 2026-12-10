//! Real native typography engine backed by `parley` shaping, `skrifa` hinted outlines,
//! `zeno` coverage rasterization, and a bounded LRU glyph atlas.

pub mod atlas;
mod cache;
mod caret;
mod ellipsis;
mod measure;

pub use measure::EngineMeasure;
#[cfg(test)]
mod tests;

use std::fmt;

use parley::layout::AlignmentOptions;
use parley::style::FontWeight as ParleyWeight;
use parley::style::{FontFamily, FontFamilyName, GenericFamily, LineHeight};
use parley::{Alignment, FontContext, LayoutContext, PositionedLayoutItem, StyleProperty};
use zelo_core::{
    Color, FontFamily as TextFamily, FontWeight, Point, Size, TextAlign, TextHitRequest,
    TextHitTest, TextOverflow, TextSpan,
};

use crate::{DrawContext, SurfaceBuffer};
pub use atlas::GlyphAtlas;

/// Largest logical font size shaped (physical size is this × scale).
const MAX_FONT_SIZE: f32 = 512.0;

/// Style inputs for one shaped measurement (weight, family, spans).
#[derive(Debug, Clone, Copy)]
pub struct MeasureStyle<'a> {
    pub weight: FontWeight,
    pub family: TextFamily,
    pub spans: &'a [TextSpan],
    pub line_height: Option<f32>,
    pub letter_spacing: Option<f32>,
    pub text_overflow: Option<TextOverflow>,
}

/// One shaped text run ready to be rasterized into a [`SurfaceBuffer`].
#[derive(Debug, Clone, Copy)]
pub struct TextDraw<'a> {
    pub origin: Point,
    pub text: &'a str,
    pub font_size: f32,
    pub weight: FontWeight,
    pub family: TextFamily,
    pub color: Color,
    /// Content box in logical pixels (used for alignment and vertical centering).
    pub frame: Size,
    pub wrap: bool,
    pub align: TextAlign,
    pub center_vertical: bool,
    /// Selected byte range of `text`, highlighted behind the glyphs.
    pub selection: Option<(usize, usize)>,
    /// Inline rich-text ranges overriding colour/weight/underline per range.
    pub spans: &'a [TextSpan],
    pub line_height: Option<f32>,
    pub letter_spacing: Option<f32>,
    pub text_overflow: Option<TextOverflow>,
    pub selection_color: Option<Color>,
    pub caret_color: Option<Color>,
}

/// True when no pixel of `draw` can land inside `clip` (physical pixels), so
/// shaping can be skipped. The run starts at its origin (less one em for
/// glyph overshoot); downward it covers its frame, or its own line boxes when
/// the text overflows a shorter (even zero-height) frame, plus one em.
/// Line-break width for a run: only wrapping runs break, at the frame
/// width. Unwrapped (button label) runs never break — alignment is
/// applied as an origin offset instead.
fn break_width(wrap: bool, frame_width: f32) -> Option<f32> {
    (wrap && frame_width > 0.0).then_some(frame_width)
}

fn run_misses_clip(draw: &TextDraw<'_>, scale: f32, clip: [u32; 4]) -> bool {
    let em = draw.font_size * scale;
    let x0 = draw.origin.x * scale;
    let y0 = draw.origin.y * scale;
    if x0 - em >= clip[2] as f32 || y0 - em >= clip[3] as f32 {
        return true;
    }
    let lines = draw.text.split('\n').count().max(1) as f32;
    let line_box = lines * TextEngine::line_height(draw.font_size) * draw.font_size;
    let height = draw.frame.height.max(line_box + draw.font_size);
    if y0 + height * scale <= clip[1] as f32 {
        return true;
    }
    // Rightward, a wrapped run stays in its frame; an unwrapped one may spill
    // past it, bounded by 1.5 em per character (wider than any UI glyph).
    let width = if draw.wrap && draw.frame.width > 0.0 {
        draw.frame.width + draw.font_size
    } else {
        let text_bound = draw.text.chars().count() as f32 * 1.5 * draw.font_size;
        draw.frame.width.max(text_bound)
    };
    x0 + width * scale <= clip[0] as f32
}

/// Shared system font database, Parley layout scratch space, and LRU glyph atlas.
pub struct TextEngine {
    font_cx: FontContext,
    layout_cx: LayoutContext<[u8; 4]>,
    atlas: GlyphAtlas,
    layout_cache: cache::LayoutCache,
}

impl fmt::Debug for TextEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TextEngine")
            .field("cached_glyphs", &self.atlas.len())
            .field("cached_fonts", &self.atlas.cached_fonts())
            .finish()
    }
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Fresh font context per engine; system scan skipped under
/// `bundled-font`. Not shared: registration mutates generics.
fn fresh_font_context() -> FontContext {
    FontContext {
        collection: parley::fontique::Collection::new(parley::fontique::CollectionOptions {
            shared: false,
            system_fonts: !cfg!(feature = "bundled-font"),
        }),
        source_cache: parley::fontique::SourceCache::default(),
    }
}

impl TextEngine {
    #[must_use]
    #[allow(unused_mut)]
    pub fn new() -> Self {
        let mut engine = Self {
            font_cx: fresh_font_context(),
            layout_cx: LayoutContext::new(),
            atlas: GlyphAtlas::new(),
            layout_cache: cache::LayoutCache::default(),
        };
        // Under `bundled-font` the system scan is skipped, so register
        // the bundled faces here: every engine then shapes with fonts
        // present (unit tests included) instead of an empty collection.
        #[cfg(feature = "bundled-font")]
        crate::register_bundled_fonts(&mut engine);
        engine
    }

    #[must_use]
    pub fn atlas(&self) -> &GlyphAtlas {
        &self.atlas
    }

    /// Registers embedded font bytes and points system-ui/sans at them.
    pub fn register_font_data(&mut self, data: Vec<u8>) {
        self.register_as(data, [GenericFamily::SystemUi, GenericFamily::SansSerif]);
    }

    /// Registers embedded font bytes as the monospace generic family.
    pub fn register_mono_font_data(&mut self, data: Vec<u8>) {
        self.register_as(data, [GenericFamily::Monospace]);
    }

    fn register_as(&mut self, data: Vec<u8>, generics: impl IntoIterator<Item = GenericFamily>) {
        // Font set changed: every cached layout may shape differently now.
        self.layout_cache.clear();
        let families: Vec<_> = self
            .font_cx
            .collection
            .register_fonts(parley::fontique::Blob::from(data), None)
            .iter()
            .map(|(id, _fonts)| *id)
            .collect();
        for generic in generics {
            self.font_cx
                .collection
                .set_generic_families(generic, families.iter().copied());
        }
    }

    /// Shapes `text` at `weight` with the platform's system-UI font stack.
    #[allow(clippy::too_many_arguments)]
    fn build_layout(
        &mut self,
        text: &str,
        font_size: f32,
        weight: FontWeight,
        family: TextFamily,
        scale: f32,
        max_width: Option<f32>,
        spans: &[TextSpan],
        line_height: Option<f32>,
        letter_spacing: Option<f32>,
    ) -> std::sync::Arc<parley::Layout<[u8; 4]>> {
        // Ceiling before the rasterizer (layout and paint share it).
        let font_size = font_size.clamp(1.0, MAX_FONT_SIZE).max(1.0);
        let spacing = match letter_spacing {
            Some(value) if value.is_finite() => value,
            _ => Self::tracking(font_size),
        };
        let height_multiple = match line_height {
            Some(value) if value.is_finite() && value > 0.0 => value,
            _ => Self::line_height(font_size),
        };
        // T35a: identical shaping inputs reuse the layout (measure,
        // paint, caret, selection and hit-test all funnel here).
        let key = cache::LayoutKey::new(cache::LayoutInputs {
            text,
            font_size,
            weight,
            family,
            scale: scale.max(1.0),
            max_width,
            spans,
            spacing,
            height_multiple,
        });
        if let Some(cached) = self.layout_cache.get(&key) {
            return cached;
        }
        let generic = match family {
            TextFamily::Sans => GenericFamily::SystemUi,
            TextFamily::Monospace => GenericFamily::Monospace,
        };
        let mut builder =
            self.layout_cx
                .ranged_builder(&mut self.font_cx, text, scale.max(1.0), true);
        builder.push_default(StyleProperty::FontFamily(FontFamily::Single(
            FontFamilyName::Generic(generic),
        )));
        builder.push_default(StyleProperty::FontSize(font_size));
        builder.push_default(StyleProperty::FontWeight(ParleyWeight::new(weight.value())));
        builder.push_default(StyleProperty::LetterSpacing(spacing));
        builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
            height_multiple,
        )));
        // Ranged rich-text spans: each overrides only what it sets, so a plain
        // run (no spans) shapes exactly as before.
        for span in spans {
            let range = span.start.min(span.end)..span.end.min(text.len());
            if range.start >= range.end
                || !text.is_char_boundary(range.start)
                || !text.is_char_boundary(range.end)
            {
                continue;
            }
            if let Some(color) = span.color {
                builder.push(
                    StyleProperty::Brush([color.r, color.g, color.b, color.a]),
                    range.clone(),
                );
            }
            if let Some(span_weight) = span.weight {
                builder.push(
                    StyleProperty::FontWeight(ParleyWeight::new(span_weight.value())),
                    range.clone(),
                );
            }
            if span.underline {
                builder.push(StyleProperty::Underline(true), range);
            }
        }
        let mut layout = builder.build(text);
        layout.break_all_lines(max_width.map(|width| (width * scale).max(1.0)));
        self.layout_cache.insert(key, std::sync::Arc::new(layout))
    }

    /// Draws a shaped, aligned, and optionally vertically centered text run.
    pub(crate) fn draw_text_run(
        &mut self,
        surface: &mut SurfaceBuffer,
        draw: &TextDraw<'_>,
        ctx: DrawContext,
    ) {
        if (draw.text.is_empty() && draw.selection.is_none())
            || draw.color.a == 0
            || ctx.opacity <= 0.0
        {
            return;
        }

        let scale = ctx.scale.max(1.0);
        // Skip shaping entirely when the run misses the active clip (the
        // common case on a one-control hover repaint).
        if run_misses_clip(draw, scale, ctx.clip) {
            return;
        }
        let frame_width = (draw.frame.width * scale).max(0.0);
        let break_width = break_width(draw.wrap, draw.frame.width);

        // Ellipsis (T33c): shape unwrapped first; when it overflows the
        // frame, shape the truncated candidate (owned locally, scoped to
        // this call — no leak) so paint matches measure exactly.
        let owned_candidate: Option<String>;
        let mut layout =
            if draw.text_overflow == Some(TextOverflow::Ellipsis) && draw.frame.width > 0.0 {
                let full = self.build_layout(
                    draw.text,
                    draw.font_size,
                    draw.weight,
                    draw.family,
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
                    scale,
                    break_width,
                    draw.spans,
                    draw.line_height,
                    draw.letter_spacing,
                )
            };
        if draw.align != TextAlign::Start {
            // Alignment mutates the layout: copy-on-write off the shared
            // cache entry (T35a) so the cached start-aligned layout stays.
            std::sync::Arc::make_mut(&mut layout)
                .align(alignment_for(draw.align), AlignmentOptions::default());
        }

        let vertical_offset = if draw.center_vertical {
            ((draw.frame.height * scale) - layout.height()).max(0.0) * 0.5
        } else {
            0.0
        };
        // Unwrapped runs shape at intrinsic width; alignment inside the
        // frame is applied as an origin offset (never by re-wrapping at
        // frame width, which spilled centered button labels onto a
        // second line outside their pill).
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
        let origin_x = (draw.origin.x * scale).round() + align_offset;
        let origin_y = (draw.origin.y * scale).round() + vertical_offset;

        if let Some((start, end)) = draw.selection {
            self.fill_selection(
                surface,
                draw,
                &layout,
                (start, end),
                Point::new(origin_x, origin_y),
                ctx,
            );
        }

        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                    continue;
                };
                let run = glyph_run.run();
                let font = run.font();
                let font_bytes: &[u8] = font.data.as_ref();
                let font_blob_id = font.data.id();
                let font_index = font.index;
                let run_font_size = run.font_size();
                // Rich-text spans resolve per glyph run: a ranged brush or
                // weight replaces the run defaults, everything else inherits.
                let style = glyph_run.style();
                let brush = style.brush;
                let run_color = if brush[3] > 0 {
                    Color::rgba(brush[0], brush[1], brush[2], brush[3])
                } else {
                    draw.color
                };
                let run_weight = FontWeight::nearest(run.font_attrs().weight.value());

                for glyph in glyph_run.positioned_glyphs() {
                    let Some(cached) = self.atlas.get_or_rasterize(
                        font_blob_id,
                        font_bytes,
                        font_index,
                        glyph.id,
                        run_font_size,
                        run_weight,
                    ) else {
                        continue;
                    };

                    let gx0 = ((origin_x + glyph.x).round() as i32).saturating_add(cached.left);
                    let gy0 = ((origin_y + glyph.y).round() as i32).saturating_add(cached.top);

                    for row in 0..cached.height {
                        let py = gy0 + (row as i32);
                        if py < ctx.clip[1] as i32 || py >= ctx.clip[3] as i32 {
                            continue;
                        }
                        let row_offset = (row as usize) * (cached.width as usize);
                        for col in 0..cached.width {
                            let px = gx0 + (col as i32);
                            if px < ctx.clip[0] as i32 || px >= ctx.clip[2] as i32 {
                                continue;
                            }
                            let Some(&alpha_u8) = cached.mask.get(row_offset + (col as usize))
                            else {
                                continue;
                            };
                            if alpha_u8 == 0 {
                                continue;
                            }
                            let coverage = (f32::from(alpha_u8) / 255.0)
                                * ctx.opacity
                                * ctx.clip_coverage(px as u32, py as u32);
                            surface.blend_pixel(px as u32, py as u32, run_color, coverage);
                        }
                    }
                }

                // Underline decoration from a rich-text span, painted as one
                // blended run under the whole glyph run.
                if let Some(decoration) = &style.underline {
                    let metrics = run.metrics();
                    let brush = decoration.brush;
                    let color = if brush[3] > 0 {
                        Color::rgba(brush[0], brush[1], brush[2], brush[3])
                    } else {
                        run_color
                    };
                    let offset = decoration.offset.unwrap_or(metrics.underline_offset);
                    let thickness = decoration.size.unwrap_or(metrics.underline_size).max(1.0);
                    let start_x =
                        ((origin_x + glyph_run.offset()).round() as i32).max(ctx.clip[0] as i32);
                    let end_x = ((origin_x + glyph_run.offset() + glyph_run.advance()).round()
                        as i32)
                        .min(ctx.clip[2] as i32);
                    let start_y = (origin_y + glyph_run.baseline() + offset).round() as i32;
                    let rows = thickness.clamp(1.0, 8.0).ceil() as i32;
                    for row in 0..rows {
                        let py = start_y.saturating_add(row);
                        if py < ctx.clip[1] as i32 || py >= ctx.clip[3] as i32 {
                            continue;
                        }
                        if end_x > start_x {
                            surface.blend_run(
                                start_x as u32,
                                end_x as u32,
                                py as u32,
                                color,
                                ctx.opacity,
                            );
                        }
                    }
                }
            }
        }
    }
}

impl TextHitTest for TextEngine {
    fn hit_test_index(&mut self, request: &TextHitRequest<'_>) -> usize {
        if request.text.is_empty() {
            return 0;
        }
        let scale = request.dpr.max(1.0);
        let layout = self.build_layout(
            request.text,
            request.font_size,
            request.weight,
            request.family,
            scale,
            request.max_width,
            &[],
            None,
            None,
        );
        let x = (request.point.x - request.origin.x) * scale;
        let y = ((request.point.y - request.origin.y) * scale).clamp(0.0, layout.height().max(0.0));
        let Some((cluster, side)) = parley::Cluster::from_point(&layout, x, y) else {
            return 0;
        };
        let range = cluster.text_range();
        match side {
            parley::ClusterSide::Left => range.start,
            _ => range.end,
        }
    }

    fn caret_rect_for(
        &mut self,
        request: &TextHitRequest<'_>,
        index: usize,
    ) -> Option<zelo_core::Rect> {
        self.caret_rect_for(request, index)
    }
}

/// Maps a Zelo [`TextAlign`] onto Parley's alignment.
fn alignment_for(align: TextAlign) -> Alignment {
    match align {
        TextAlign::Start => Alignment::Start,
        TextAlign::Center => Alignment::Center,
        TextAlign::End => Alignment::End,
    }
}

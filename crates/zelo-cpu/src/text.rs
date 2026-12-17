//! Real native typography engine backed by `parley` shaping, `skrifa` hinted outlines,
//! `zeno` coverage rasterization, and a bounded LRU glyph atlas.

pub mod atlas;
mod cache;
mod caret;
mod clip;
mod contrast;
mod decoration;
mod ellipsis;
mod fallback;
mod measure;

pub use contrast::boost_for_dark_ink;
pub use fallback::{FallbackScript, FontPolicy};
pub use measure::EngineMeasure;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_bold;
#[cfg(test)]
mod tests_contrast;
#[cfg(test)]
mod tests_dpr;
#[cfg(test)]
mod tests_faces;
#[cfg(test)]
mod tests_fallback;
#[cfg(test)]
mod tests_han_fallback;
#[cfg(test)]
mod tests_italic;
#[cfg(test)]
mod tests_scripts;
#[cfg(test)]
mod tests_span;
#[cfg(test)]
mod tests_subpixel;
#[cfg(test)]
mod tests_t21;
#[cfg(test)]
mod tests_typography;
#[cfg(test)]
mod tests_weights;

use std::fmt;

use parley::style::FontStyle as ParleyStyle;
use parley::style::FontWeight as ParleyWeight;
use parley::style::{FontFamily, FontFamilyName, GenericFamily, LineHeight};
use parley::{Alignment, FontContext, LayoutContext, PositionedLayoutItem, StyleProperty};
use zelo_core::{
    Color, FontFamily as TextFamily, FontStyle, FontWeight, Point, Size, TextAlign, TextOverflow,
    TextSpan,
};

use crate::{DrawContext, SurfaceBuffer};
pub use atlas::GlyphAtlas;
use clip::run_misses_clip;
pub use decoration::DecorationRect;

/// Largest logical font size shaped (physical size is this × scale).
const MAX_FONT_SIZE: f32 = 512.0;

/// Style inputs for one shaped measurement (weight, family, spans).
#[derive(Debug, Clone, Copy)]
pub struct MeasureStyle<'a> {
    pub weight: FontWeight,
    pub family: TextFamily,
    /// Run font style (T33d), shaped exactly as paint shapes it.
    pub font_style: FontStyle,
    /// OpenType tabular figures (`tnum`) for aligned numeric columns.
    pub tabular_nums: bool,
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
    /// Run font style (T33d); synthesis slant comes from the run itself.
    pub font_style: FontStyle,
    /// OpenType tabular figures (`tnum`) for aligned numeric columns.
    pub tabular_nums: bool,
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

/// Shared system font database, Parley layout scratch space, and LRU glyph atlas.
pub struct TextEngine {
    font_cx: FontContext,
    layout_cx: LayoutContext<[u8; 4]>,
    atlas: GlyphAtlas,
    layout_cache: cache::LayoutCache,
    policy: FontPolicy,
    pending_fallbacks: Vec<FallbackScript>,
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

impl TextEngine {
    /// Engine with the default [`FontPolicy`] (bundled primaries +
    /// system fallback under `bundled-font`; system-only without).
    /// See `fallback.rs` for the policy and the cached system scan.
    #[must_use]
    pub fn new() -> Self {
        Self::with_policy(FontPolicy::default())
    }

    #[must_use]
    pub fn atlas(&self) -> &GlyphAtlas {
        &self.atlas
    }

    /// Number of cached shaped layouts (test-only oracle seam).
    #[cfg(test)]
    pub(crate) fn cached_layout_count(&self) -> usize {
        self.layout_cache.len()
    }

    /// Registers embedded font bytes and points system-ui/sans at them.
    pub fn register_font_data(&mut self, data: Vec<u8>) {
        self.register_as(data, [GenericFamily::SystemUi, GenericFamily::SansSerif]);
    }

    /// Registers embedded font bytes as the monospace generic family.
    pub fn register_mono_font_data(&mut self, data: Vec<u8>) {
        self.register_as(data, [GenericFamily::Monospace]);
    }

    /// Registers several faces as one sans generic stack (Phase 5b:
    /// bundled Regular+Medium+SemiBold+Bold+Italic). Unlike repeated
    /// [`Self::register_font_data`] calls — each of which re-points the
    /// generic at only its own faces — the stack keeps every face, so
    /// parley picks the real bold/italic face per run. Clears the
    /// layout cache once, like `register_as`.
    #[cfg(feature = "bundled-font")]
    pub(crate) fn register_sans_font_datas(&mut self, datas: &[&[u8]]) {
        self.layout_cache.clear();
        let mut families = Vec::new();
        for data in datas {
            let ids: Vec<_> = self
                .font_cx
                .collection
                .register_fonts(parley::fontique::Blob::from((*data).to_vec()), None)
                .iter()
                .map(|(id, _fonts)| *id)
                .collect();
            families.extend(ids);
        }
        for generic in [GenericFamily::SystemUi, GenericFamily::SansSerif] {
            self.font_cx
                .collection
                .set_generic_families(generic, families.iter().copied());
        }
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
        font_style: FontStyle,
        tabular_nums: bool,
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
        // paint, caret, selection and hit-test all funnel here). The
        // lookup is borrowed (P2-04): the key text is copied only on a
        // miss, into the key that enters the cache.
        let inputs = cache::LayoutInputs {
            text,
            font_size,
            weight,
            family,
            font_style,
            tabular_nums,
            scale: scale.max(1.0),
            max_width,
            spans,
            spacing,
            height_multiple,
        };
        let lookup = cache::LayoutLookup::new(inputs);
        if let Some(cached) = self.layout_cache.get_borrowed(&lookup) {
            return cached;
        }
        let key = cache::LayoutKey::new(inputs);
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
        builder.push_default(StyleProperty::FontStyle(parley_style(font_style)));
        // Inter geometric alternates on sans; `tnum` only when a numeric
        // column asks for it. Monospace already has uniform advances.
        let features: parley::style::FontFeatures<'_> = match (family, tabular_nums) {
            (TextFamily::Sans, true) => "cv01 1, ss03 1, tnum 1".into(),
            (TextFamily::Sans, false) => "cv01 1, ss03 1".into(),
            (TextFamily::Monospace, true) => "tnum 1".into(),
            (TextFamily::Monospace, false) => parley::style::FontFeatures::empty(),
        };
        builder.push_default(StyleProperty::FontFeatures(features));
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
            if let Some(span_italic) = span.italic {
                builder.push(
                    StyleProperty::FontStyle(parley_style(if span_italic {
                        FontStyle::Italic
                    } else {
                        FontStyle::Normal
                    })),
                    range.clone(),
                );
            }
            if span.underline {
                builder.push(StyleProperty::Underline(true), range);
            }
        }
        let mut layout = builder.build(text);
        // Fractional-DPR line-break slack (Phase 5 review fix): at
        // non-integer scales the shaped physical width can land a
        // sub-pixel epsilon (~0.01px) over the scaled break width for
        // exact-fit text (catalog helper at 1.5x), wrapping it and
        // exposing stale flex-column heights. Add 0.05 physical px
        // of slack to the break width at fractional scales only;
        // integer scales (1.0, 2.0, ...) are unchanged. Measure and
        // paint share this builder, so they stay consistent.
        let break_slack = if (scale - scale.round()).abs() > 1e-6 {
            0.05
        } else {
            0.0
        };
        layout.break_all_lines(max_width.map(|width| (width * scale).max(1.0) + break_slack));
        // P2: record scripts missing from every registered face so
        // the web loader can fetch exactly those lazy assets.
        self.note_missing_scripts(&layout, text);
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
        // One shaping source for glyphs (this painter) and the GPU's
        // selection rects (T21): ellipsis, alignment, and centering
        // agree by construction.
        let decoration::ShapedRun { layout, origin } = self.shape_for_draw(draw, scale);
        let (origin_x, origin_y) = (origin.x, origin.y);

        if let Some((start, end)) = draw.selection {
            self.fill_selection(surface, draw, &layout, (start, end), origin, ctx);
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
                // T33d synthesis: parley already picked a real italic
                // face when one exists (no skew then); otherwise it
                // reports the fallback skew (and any ital/slnt axis
                // variation) for the rasterizer to apply.
                let synthesis = run.synthesis();
                let skew_degrees = synthesis.skew().unwrap_or(0.0);
                // Faux bold (T33e): parley reports embolden only when
                // the shaped face is static and lighter than requested
                // (a real bold face or a wght axis needs no synthesis).
                let embolden = synthesis.embolden();
                let variations: Vec<([u8; 4], f32)> = synthesis
                    .variation_settings()
                    .iter()
                    .map(|(tag, value)| (tag.to_be_bytes(), *value))
                    .collect();

                // Placement (fix-batch P1, A1/H3): the baseline Y is
                // always snapped to a whole pixel — browsers never
                // position text vertically at a sub-pixel, and a
                // fractional Y resample smears horizontal strokes.
                // X keeps a quarter-pixel phase at 1.0 DPR only,
                // rasterised at the phase in the atlas (never a
                // post-hint mask resample). At every other scale X
                // stays on whole pixels: shaped advances at
                // fractional DPR differ by tiny amounts across
                // compilers (docs/TYPOGRAPHY.md), so quarter phases
                // there flipped on Linux/Windows and broke the
                // cross-OS goldens; that explicit no-regression
                // decision stands until a CI trial proves otherwise.
                let subpixel_x = (scale - 1.0).abs() < 0.01;
                for glyph in glyph_run.positioned_glyphs() {
                    let snapped_x = if subpixel_x {
                        ((origin_x + glyph.x) * 4.0).round() / 4.0
                    } else {
                        (origin_x + glyph.x).round()
                    };
                    let snapped_y = (origin_y + glyph.y).round();
                    let Some(cached) = self.atlas.get_or_rasterize(&atlas::GlyphRequest {
                        font_blob_id,
                        font_bytes,
                        font_index,
                        glyph_id: glyph.id,
                        size_px: run_font_size,
                        weight: run_weight,
                        skew_degrees,
                        variations: &variations,
                        embolden,
                        subpixel_x: snapped_x - snapped_x.floor(),
                    }) else {
                        continue;
                    };

                    let gx0 = (snapped_x.floor() as i32).saturating_add(cached.left);
                    let gy0 = (snapped_y.floor() as i32).saturating_add(cached.top);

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
                            let coverage =
                                (f32::from(contrast::coverage_alpha(alpha_u8, run_color)) / 255.0)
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

/// Maps a Zelo [`FontStyle`] onto Parley's.
fn parley_style(style: FontStyle) -> ParleyStyle {
    match style {
        FontStyle::Normal => ParleyStyle::Normal,
        FontStyle::Italic => ParleyStyle::Italic,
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

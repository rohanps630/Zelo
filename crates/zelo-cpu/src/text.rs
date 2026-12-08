//! Real native typography engine backed by `parley` shaping, `skrifa` hinted outlines,
//! `zeno` coverage rasterization, and a bounded LRU glyph atlas.

use std::fmt;

use parley::layout::AlignmentOptions;
use parley::{Alignment, FontContext, LayoutContext, PositionedLayoutItem, StyleProperty};
use rustc_hash::FxHashMap;
use skrifa::font::Font;
use skrifa::{DrawMemory, GlyphId, HintOptions, PathSink, ScalerFont};
use zelo_core::{Color, Point, Size, TextAlign, TextMeasure};
use zeno::{Command, Format, Mask, Origin, Vector};

use crate::{DrawContext, SurfaceBuffer};

const MAX_ATLAS_GLYPHS: usize = 4096;
const MAX_CACHED_FONTS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    font_blob_id: u64,
    font_index: u32,
    glyph_id: u32,
    size_tenths: u32,
}

#[derive(Debug, Clone)]
struct CachedGlyph {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    mask: Vec<u8>,
    last_used: u64,
}

struct ZenoPathSink {
    commands: Vec<Command>,
}

impl ZenoPathSink {
    fn new() -> Self {
        Self {
            commands: Vec::with_capacity(64),
        }
    }
}

impl PathSink for ZenoPathSink {
    // Convert skrifa's Y-up font coordinates directly into Y-down screen coordinates.
    fn move_to(&mut self, x: f32, y: f32) {
        self.commands.push(Command::MoveTo(Vector::new(x, -y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.commands.push(Command::LineTo(Vector::new(x, -y)));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.commands
            .push(Command::QuadTo(Vector::new(cx0, -cy0), Vector::new(x, -y)));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.commands.push(Command::CurveTo(
            Vector::new(cx0, -cy0),
            Vector::new(cx1, -cy1),
            Vector::new(x, -y),
        ));
    }

    fn close(&mut self) {
        self.commands.push(Command::Close);
    }
}

/// One shaped text run ready to be rasterized into a [`SurfaceBuffer`].
#[derive(Debug, Clone, Copy)]
pub struct TextDraw<'a> {
    pub origin: Point,
    pub text: &'a str,
    pub font_size: f32,
    pub color: Color,
    /// Content box in logical pixels (used for alignment and vertical centering).
    pub frame: Size,
    pub wrap: bool,
    pub align: TextAlign,
    pub center_vertical: bool,
    /// Selected byte range of `text`, highlighted behind the glyphs.
    pub selection: Option<(usize, usize)>,
}

/// Bounded LRU glyph mask atlas caching `skrifa` -> `zeno` coverage masks.
///
/// Parsed [`Font`] objects are cached per `(blob id, index)` so a glyph miss
/// never re-parses or re-clones the font's bytes into a new blob.
#[derive(Default)]
pub struct GlyphAtlas {
    entries: FxHashMap<GlyphKey, CachedGlyph>,
    fonts: FxHashMap<(u64, u32), Font>,
    tick: u64,
}

impl fmt::Debug for GlyphAtlas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GlyphAtlas")
            .field("glyphs", &self.entries.len())
            .field("fonts", &self.fonts.len())
            .finish()
    }
}

impl GlyphAtlas {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Number of parsed fonts currently retained by the atlas.
    #[must_use]
    pub fn cached_fonts(&self) -> usize {
        self.fonts.len()
    }

    fn evict_lru_if_full(&mut self) {
        if self.entries.len() < MAX_ATLAS_GLYPHS {
            return;
        }
        if let Some((&oldest_key, _)) = self.entries.iter().min_by_key(|(_, v)| v.last_used) {
            self.entries.remove(&oldest_key);
        }
    }

    /// Returns the parsed font for `(blob id, index)`, parsing its bytes only once.
    fn font_for(&mut self, font_blob_id: u64, font_bytes: &[u8], font_index: u32) -> Option<Font> {
        if let Some(font) = self.fonts.get(&(font_blob_id, font_index)) {
            return Some(font.clone());
        }
        let font = Font::new(font_bytes.to_vec(), font_index)?;
        if self.fonts.len() >= MAX_CACHED_FONTS {
            self.fonts.clear();
        }
        self.fonts.insert((font_blob_id, font_index), font.clone());
        Some(font)
    }

    fn get_or_rasterize(
        &mut self,
        font_blob_id: u64,
        font_bytes: &[u8],
        font_index: u32,
        glyph_id: u32,
        size_px: f32,
    ) -> Option<&CachedGlyph> {
        self.tick = self.tick.saturating_add(1);
        let current_tick = self.tick;
        let key = GlyphKey {
            font_blob_id,
            font_index,
            glyph_id,
            size_tenths: (size_px * 10.0).round().max(1.0) as u32,
        };

        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used = current_tick;
            return self.entries.get(&key);
        }

        let font = self.font_for(font_blob_id, font_bytes, font_index)?;
        let scaler = ScalerFont::hinted(font, size_px, HintOptions::auto());
        let outline = scaler.outline(GlyphId::new(glyph_id))?;

        let mut sink = ZenoPathSink::new();
        outline.draw(DrawMemory::Scratch, &mut sink).ok()?;
        if sink.commands.is_empty() {
            return None;
        }

        let (mask, placement) = Mask::new(&sink.commands)
            .format(Format::Alpha)
            .origin(Origin::TopLeft)
            .render();

        self.evict_lru_if_full();
        self.entries.insert(
            key,
            CachedGlyph {
                left: placement.left,
                top: placement.top,
                width: placement.width,
                height: placement.height,
                mask,
                last_used: current_tick,
            },
        );
        self.entries.get(&key)
    }
}

/// Shared system font database, Parley layout scratch space, and LRU glyph atlas.
pub struct TextEngine {
    font_cx: FontContext,
    layout_cx: LayoutContext<[u8; 4]>,
    atlas: GlyphAtlas,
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
    #[must_use]
    pub fn new() -> Self {
        Self {
            font_cx: FontContext::new(),
            layout_cx: LayoutContext::new(),
            atlas: GlyphAtlas::new(),
        }
    }

    #[must_use]
    pub fn atlas(&self) -> &GlyphAtlas {
        &self.atlas
    }

    fn build_layout(
        &mut self,
        text: &str,
        font_size: f32,
        scale: f32,
        max_width: Option<f32>,
    ) -> parley::Layout<[u8; 4]> {
        let mut builder =
            self.layout_cx
                .ranged_builder(&mut self.font_cx, text, scale.max(1.0), true);
        builder.push_default(StyleProperty::FontSize(font_size.max(1.0)));
        let mut layout = builder.build(text);
        layout.break_all_lines(max_width.map(|width| (width * scale).max(1.0)));
        layout
    }

    /// Shapes `text` and returns its logical-pixel extent when wrapped at `max_width`.
    ///
    /// This is the measurement used by `zelo-core` layout, so the line breaks
    /// layout reserves space for are exactly the lines painted below.
    #[must_use]
    pub fn measure_text(
        &mut self,
        text: &str,
        font_size: f32,
        max_width: Option<f32>,
        dpr: f32,
    ) -> Size {
        if text.is_empty() {
            return Size::ZERO;
        }
        let scale = dpr.max(1.0);
        let layout = self.build_layout(text, font_size, scale, max_width);
        Size::new(layout.width() / scale, layout.height() / scale)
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
        let frame_width = (draw.frame.width * scale).max(0.0);
        let break_width = if frame_width > 0.0 && (draw.wrap || draw.align != TextAlign::Start) {
            Some(draw.frame.width)
        } else {
            None
        };

        let mut layout = self.build_layout(draw.text, draw.font_size, scale, break_width);
        if draw.align != TextAlign::Start {
            layout.align(alignment_for(draw.align), AlignmentOptions::default());
        }

        let vertical_offset = if draw.center_vertical {
            ((draw.frame.height * scale) - layout.height()).max(0.0) * 0.5
        } else {
            0.0
        };
        let origin_x = (draw.origin.x * scale).round();
        let origin_y = (draw.origin.y * scale).round() + vertical_offset;

        if let Some((start, end)) = draw.selection {
            self.fill_selection(
                surface,
                draw,
                &layout,
                (start, end),
                f64::from(origin_y),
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

                for glyph in glyph_run.positioned_glyphs() {
                    let Some(cached) = self.atlas.get_or_rasterize(
                        font_blob_id,
                        font_bytes,
                        font_index,
                        glyph.id,
                        run_font_size,
                    ) else {
                        continue;
                    };

                    let gx0 = (origin_x + glyph.x).round() as i32 + cached.left;
                    let gy0 = (origin_y + glyph.y).round() as i32 + cached.top;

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
                            let coverage = (f32::from(alpha_u8) / 255.0) * ctx.opacity;
                            surface.blend_pixel(px as u32, py as u32, draw.color, coverage);
                        }
                    }
                }
            }
        }
    }
}

impl TextEngine {
    /// Fills a selection highlight (`start < end`) or exact Parley-positioned caret (`start == end`).
    fn fill_selection(
        &mut self,
        surface: &mut SurfaceBuffer,
        draw: &TextDraw<'_>,
        layout: &parley::Layout<[u8; 4]>,
        range: (usize, usize),
        origin_y: f64,
        ctx: DrawContext,
    ) {
        let scale = ctx.scale.max(1.0);
        let (start, end) = (range.0.min(range.1), range.0.max(range.1));
        if start > draw.text.len() || end > draw.text.len() {
            return;
        }
        if !draw.text.is_char_boundary(start) || !draw.text.is_char_boundary(end) {
            return;
        }

        if start == end {
            let caret_color = Color::rgb(110, 168, 254);
            let caret_w = (2.0 * scale).round().max(1.0) as i64;
            if draw.text.is_empty() {
                let top = origin_y;
                let height = f64::from((draw.font_size * 1.32) * scale);
                let x0 = (f64::from(draw.origin.x) * f64::from(scale)).round() as i64;
                let x1 = x0 + caret_w;
                let y0 = top.round() as i64;
                let y1 = (top + height).round() as i64;
                for py in y0.max(i64::from(ctx.clip[1]))..y1.min(i64::from(ctx.clip[3])) {
                    for px in x0.max(i64::from(ctx.clip[0]))..x1.min(i64::from(ctx.clip[2])) {
                        surface.blend_pixel(px as u32, py as u32, caret_color, ctx.opacity);
                    }
                }
                return;
            }
            let mut target_line = None;
            for line in layout.lines() {
                let line_range = line.text_range();
                let line_end = line_range.end;
                if start >= line_range.start && start <= line_end {
                    target_line = Some((line_range, *line.metrics()));
                    if start < line_end {
                        break;
                    }
                }
            }
            let Some((line_range, metrics)) = target_line else {
                return;
            };
            let line_slice = &draw.text[line_range.start..line_range.end];
            let trailing_newline = start == line_range.end && line_slice.ends_with('\n');
            let rel = start.saturating_sub(line_range.start);
            let prefix = if trailing_newline {
                0.0
            } else {
                self.measure_prefix(line_slice, rel, draw.font_size, scale)
            };
            let height = f64::from(metrics.line_height.max(metrics.ascent + metrics.descent));
            let top = origin_y
                + f64::from(metrics.baseline - metrics.ascent)
                + if trailing_newline { height } else { 0.0 };
            let x0 = (f64::from(draw.origin.x) * f64::from(scale) + prefix).round() as i64;
            let x1 = x0 + caret_w;
            let y0 = top.round() as i64;
            let y1 = (top + height).round() as i64;
            for py in y0.max(i64::from(ctx.clip[1]))..y1.min(i64::from(ctx.clip[3])) {
                for px in x0.max(i64::from(ctx.clip[0]))..x1.min(i64::from(ctx.clip[2])) {
                    surface.blend_pixel(px as u32, py as u32, caret_color, ctx.opacity);
                }
            }
            return;
        }

        let color = Color::rgba(110, 168, 254, 140);
        for line in layout.lines() {
            let line_range = line.text_range();
            let line_start = start.max(line_range.start);
            let line_end = end.min(line_range.end);
            if line_start >= line_end {
                continue;
            }
            let line_slice = &draw.text[line_range.start..line_range.end];
            let prefix_start = self.measure_prefix(
                line_slice,
                line_start - line_range.start,
                draw.font_size,
                scale,
            );
            let prefix_end = self.measure_prefix(
                line_slice,
                line_end - line_range.start,
                draw.font_size,
                scale,
            );
            let metrics = line.metrics();
            let top = origin_y + f64::from(metrics.baseline - metrics.ascent);
            let height = f64::from(metrics.line_height.max(metrics.ascent + metrics.descent));

            let x0 = (f64::from(draw.origin.x) * f64::from(scale) + prefix_start).round() as i64;
            let x1 = (f64::from(draw.origin.x) * f64::from(scale) + prefix_end).round() as i64;
            let y0 = top.round() as i64;
            let y1 = (top + height).round() as i64;
            if x1 <= x0 || y1 <= y0 {
                continue;
            }

            for py in y0.max(i64::from(ctx.clip[1]))..y1.min(i64::from(ctx.clip[3])) {
                for px in x0.max(i64::from(ctx.clip[0]))..x1.min(i64::from(ctx.clip[2])) {
                    surface.blend_pixel(px as u32, py as u32, color, 1.0);
                }
            }
        }
    }

    /// Width of `text[..len]` in physical pixels, shaped with the same style.
    fn measure_prefix(&mut self, text: &str, len: usize, font_size: f32, scale: f32) -> f64 {
        if len == 0 || !text.is_char_boundary(len) {
            return 0.0;
        }
        let layout = self.build_layout(&text[..len], font_size, scale, None);
        f64::from(layout.width())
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

/// Adapts a [`TextEngine`] plus a device-pixel ratio to [`TextMeasure`].
///
/// Layout calls this so `taffy` reserves exactly the space Parley will paint into.
#[derive(Debug)]
pub struct EngineMeasure<'a> {
    engine: &'a mut TextEngine,
    dpr: f32,
}

impl<'a> EngineMeasure<'a> {
    #[must_use]
    pub fn new(engine: &'a mut TextEngine, dpr: f32) -> Self {
        Self { engine, dpr }
    }
}

impl TextMeasure for EngineMeasure<'_> {
    fn measure_text(&mut self, text: &str, font_size: f32, max_width: Option<f32>) -> Size {
        self.engine
            .measure_text(text, font_size, max_width, self.dpr)
    }
}

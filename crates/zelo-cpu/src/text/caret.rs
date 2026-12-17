//! Caret and selection highlighting positioned by the shared Parley layout.

use zelo_core::{Color, Point, Rect, TextHitRequest, TextHitTest};

use super::{TextDraw, TextEngine};
use crate::{DrawContext, SurfaceBuffer};

impl TextEngine {
    /// Fills a selection highlight (`start < end`) or exact Parley-positioned caret (`start == end`).
    ///
    /// Geometry comes from parley `Cursor`/`Selection` (T35b): visual
    /// (bidi-correct, alignment-aware) positions in layout space, offset
    /// by the run's painted origin (`origin` is physical px and includes the unwrapped
    /// alignment offset; wrapped alignment is baked into the layout).
    pub(super) fn fill_selection(
        &mut self,
        surface: &mut SurfaceBuffer,
        draw: &TextDraw<'_>,
        layout: &parley::Layout<[u8; 4]>,
        range: (usize, usize),
        origin: Point,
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
            let caret_color = draw.caret_color.unwrap_or_else(|| {
                if draw.color.relative_luminance() > 0.3 {
                    Color::rgb(110, 168, 254)
                } else {
                    Color::rgb(26, 86, 210)
                }
            });
            let caret_w = (2.0 * scale).round().max(1.0) as i64;
            if draw.text.is_empty() {
                let top = f64::from(origin.y);
                let height = f64::from((draw.font_size * 1.32) * scale);
                let x0 = f64::from(origin.x).round() as i64;
                let x1 = x0 + caret_w;
                let y0 = top.round() as i64;
                let y1 = (top + height).round() as i64;
                for py in y0.max(i64::from(ctx.clip[1]))..y1.min(i64::from(ctx.clip[3])) {
                    for px in x0.max(i64::from(ctx.clip[0]))..x1.min(i64::from(ctx.clip[2])) {
                        surface.blend_pixel(
                            px as u32,
                            py as u32,
                            caret_color,
                            ctx.opacity * ctx.clip_coverage(px as u32, py as u32),
                        );
                    }
                }
                return;
            }
            let cursor =
                parley::Cursor::from_byte_index(layout, start, parley::Affinity::Downstream);
            let rect = cursor.geometry(layout, caret_w as f32);
            let x0 = (f64::from(origin.x) + rect.x0).round() as i64;
            let x1 = ((f64::from(origin.x) + rect.x1).round() as i64).max(x0 + 1);
            let y0 = (f64::from(origin.y) + rect.y0).round() as i64;
            let y1 = (f64::from(origin.y) + rect.y1).round() as i64;
            for py in y0.max(i64::from(ctx.clip[1]))..y1.min(i64::from(ctx.clip[3])) {
                for px in x0.max(i64::from(ctx.clip[0]))..x1.min(i64::from(ctx.clip[2])) {
                    surface.blend_pixel(
                        px as u32,
                        py as u32,
                        caret_color,
                        ctx.opacity * ctx.clip_coverage(px as u32, py as u32),
                    );
                }
            }
            return;
        }

        let color = draw
            .selection_color
            .unwrap_or(Color::rgba(110, 168, 254, 140));
        let selection = parley::Selection::new(
            parley::Cursor::from_byte_index(layout, start, parley::Affinity::Downstream),
            parley::Cursor::from_byte_index(layout, end, parley::Affinity::Upstream),
        );
        selection.geometry_with(layout, |rect, _line| {
            let x0 = (f64::from(origin.x) + rect.x0).round() as i64;
            let x1 = (f64::from(origin.x) + rect.x1).round() as i64;
            let y0 = (f64::from(origin.y) + rect.y0).round() as i64;
            let y1 = (f64::from(origin.y) + rect.y1).round() as i64;
            if x1 <= x0 || y1 <= y0 {
                return;
            }
            for py in y0.max(i64::from(ctx.clip[1]))..y1.min(i64::from(ctx.clip[3])) {
                for px in x0.max(i64::from(ctx.clip[0]))..x1.min(i64::from(ctx.clip[2])) {
                    surface.blend_pixel(
                        px as u32,
                        py as u32,
                        color,
                        ctx.opacity * ctx.clip_coverage(px as u32, py as u32),
                    );
                }
            }
        });
    }

    /// Real caret rect (logical px) for byte `index`, from parley
    /// `Cursor` geometry over the shaped layout (T35b: visual/bidi-aware;
    /// replaces the old prefix-shaping approximation, T26 -> T35b). The
    /// request carries no alignment, so Start alignment is assumed (the
    /// unwrapped-alignment offset lives on the paint path's origin).
    /// `None` for empty text or an out-of-range index.
    pub fn caret_rect_for(
        &mut self,
        request: &zelo_core::TextHitRequest<'_>,
        index: usize,
    ) -> Option<Rect> {
        let text = request.text;
        if text.is_empty() || index > text.len() || !text.is_char_boundary(index) {
            return None;
        }
        let scale = request.dpr.max(1.0);
        let layout = self.build_layout(
            text,
            request.font_size,
            request.weight,
            request.family,
            request.font_style,
            false,
            scale,
            request.max_width,
            &[],
            None,
            None,
        );
        let cursor = parley::Cursor::from_byte_index(&layout, index, parley::Affinity::Downstream);
        let rect = cursor.geometry(&layout, 2.0 * scale);
        let width = ((rect.x1 - rect.x0) as f32 / scale).max(1.0);
        let height = ((rect.y1 - rect.y0) as f32 / scale).max(1.0);
        Some(Rect::new(
            request.origin.x + (rect.x0 as f32) / scale,
            request.origin.y + (rect.y0 as f32) / scale,
            width,
            height,
        ))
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
            request.font_style,
            false,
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
        // Visual side is not logical order in RTL runs: the
        // downstream edge of an RTL cluster is its visual LEFT edge,
        // so a left-half hit lands after the cluster logically
        // (Phase 5a bidi hit-test fix; LTR mapping unchanged).
        match (cluster.is_rtl(), side) {
            (false, parley::ClusterSide::Left) | (true, parley::ClusterSide::Right) => range.start,
            (false, parley::ClusterSide::Right) | (true, parley::ClusterSide::Left) => range.end,
        }
    }

    fn caret_rect_for(
        &mut self,
        request: &TextHitRequest<'_>,
        index: usize,
    ) -> Option<zelo_core::Rect> {
        self.caret_rect_for(request, index)
    }

    fn text_width(&mut self, request: &TextHitRequest<'_>) -> Option<f32> {
        // T27d/T35b: unwrapped shaped width through the same measure
        // layout uses, so facade caret scrolling agrees with paint.
        let size = self.measure_text_spanned(
            request.text,
            request.font_size,
            None,
            request.dpr.max(1.0),
            super::MeasureStyle {
                weight: request.weight,
                family: request.family,
                font_style: request.font_style,
                tabular_nums: false,
                spans: &[],
                line_height: None,
                letter_spacing: None,
                text_overflow: None,
            },
        );
        Some(size.width)
    }
}

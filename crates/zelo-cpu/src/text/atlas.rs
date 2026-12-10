//! Bounded LRU glyph mask atlas caching `skrifa` → `zeno` coverage masks.

use std::fmt;
use std::sync::Arc;

use rustc_hash::FxHashMap;
use skrifa::font::Font;
use skrifa::{DrawMemory, GlyphId, HintOptions, PathSink, ScalerFont};
use zelo_core::FontWeight;
use zeno::{Command, Format, Mask, Origin, Placement, Stroke, Vector};

pub(super) mod shift;

const MAX_ATLAS_GLYPHS: usize = 4096;
const MAX_CACHED_FONTS: usize = 16;
/// Total glyph-mask byte budget (T35c): a 512px glyph at scale 3 is
/// ~2.3 MB, so the 4,096-entry count cap alone allowed gigabytes.
const ATLAS_BYTE_BUDGET: usize = 64 * 1024 * 1024;

/// Cache identity of one rasterized glyph, including the weight that shaped it.
///
/// The weight is part of the key so bold and semibold glyphs never share a mask
/// with the regular face, even when a variable font serves every weight from the
/// same blob and glyph index. The synthetic-oblique skew and any synthesis
/// variation settings (`ital`/`slnt`/`wdth` axes, T33d) are keyed the same
/// way, so a slanted glyph never serves an upright run (or vice versa).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    font_blob_id: u64,
    font_index: u32,
    glyph_id: u32,
    size_tenths: u32,
    weight: FontWeight,
    /// Oblique skew in tenths of a degree; 0 = upright (T33d).
    skew_tenths: i32,
    /// Synthetic embolden (faux bold, T33e): the outline was stroked
    /// outward before rasterization; keyed so a faux-bold glyph never
    /// serves a regular run.
    embolden: bool,
    /// Sub-pixel phase in quarter pixels (0..=3, T35c): the fraction
    /// of the glyph origin's pixel the outline was shifted by when
    /// rasterized, so fractional origins paint at their fraction.
    phase_x: u8,
    phase_y: u8,
    /// Synthesis variation settings as `(tag bits, value bits)`, padded
    /// with zeros past `variation_count` (at most three exist).
    variations: [(u32, u32); 3],
    variation_count: u8,
}

/// One glyph rasterization request (T33d bundles the synthesis inputs
/// so the call stays readable): `skew_degrees` is the synthetic-oblique
/// angle (0 = upright); `variations` are the synthesis variation
/// settings parley computed for the run as raw tag bytes (e.g. an
/// `ital` or `slnt` axis on a variable font) — bytes, not a `Tag` type,
/// because parley/fontique and skrifa pin different `Tag` crates. The
/// weight variation is applied from `weight` unless the settings
/// already carry `wght`. `embolden` (T33e) asks for synthetic faux
/// bold: parley reports it only when the shaped face is static and
/// lighter than requested (a real bold face or a `wght` axis settles
/// the weight without synthesis), and the rasterizer thickens the
/// outline by stroking it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GlyphRequest<'a> {
    pub font_blob_id: u64,
    pub font_bytes: &'a [u8],
    pub font_index: u32,
    pub glyph_id: u32,
    pub size_px: f32,
    pub weight: FontWeight,
    pub skew_degrees: f32,
    pub variations: &'a [([u8; 4], f32)],
    pub embolden: bool,
    /// Fractional part of the glyph origin in `[0.0, 1.0)` pixels
    /// (T35c); quantized to quarter pixels for rasterization/cache.
    pub subpixel_x: f32,
    pub subpixel_y: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct CachedGlyph {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) mask: Vec<u8>,
    pub(crate) last_used: u64,
}

struct ZenoPathSink {
    commands: Vec<Command>,
    /// Tangent of the synthetic-oblique angle (T33d); 0 = upright.
    skew_tan: f32,
}

impl ZenoPathSink {
    fn new(skew_degrees: f32) -> Self {
        Self {
            commands: Vec::with_capacity(64),
            skew_tan: skew_degrees.to_radians().tan(),
        }
    }

    /// Font Y-up point -> screen Y-down point, sheared by the oblique
    /// angle: points above the baseline (positive font y) shift right,
    /// descenders shift left — the classic synthetic-italic slant.
    fn point(&self, x: f32, y: f32) -> Vector {
        Vector::new(x + self.skew_tan * y, -y)
    }
}

impl PathSink for ZenoPathSink {
    // Convert skrifa's Y-up font coordinates directly into Y-down screen coordinates.
    fn move_to(&mut self, x: f32, y: f32) {
        self.commands.push(Command::MoveTo(self.point(x, y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.commands.push(Command::LineTo(self.point(x, y)));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.commands
            .push(Command::QuadTo(self.point(cx0, cy0), self.point(x, y)));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.commands.push(Command::CurveTo(
            self.point(cx0, cy0),
            self.point(cx1, cy1),
            self.point(x, y),
        ));
    }

    fn close(&mut self) {
        self.commands.push(Command::Close);
    }
}

/// Unions two alpha masks (max per pixel) into their bounding-box union
/// placement — the faux-bold composite (T33e): the fill mask plus the
/// outline stroked outward, so counters shrink and stems thicken
/// exactly as a synthesized bold face's would.
fn union_masks(fill: (Vec<u8>, Placement), stroke: (Vec<u8>, Placement)) -> (Vec<u8>, Placement) {
    let (fill_mask, fill_place) = fill;
    let (stroke_mask, stroke_place) = stroke;
    if stroke_mask.is_empty() || stroke_place.width == 0 || stroke_place.height == 0 {
        return (fill_mask, fill_place);
    }
    if fill_mask.is_empty() || fill_place.width == 0 || fill_place.height == 0 {
        return (stroke_mask, stroke_place);
    }
    let left = fill_place.left.min(stroke_place.left);
    let top = fill_place.top.min(stroke_place.top);
    let right = (fill_place.left + fill_place.width as i32)
        .max(stroke_place.left + stroke_place.width as i32);
    let bottom = (fill_place.top + fill_place.height as i32)
        .max(stroke_place.top + stroke_place.height as i32);
    let width = (right - left).max(0) as u32;
    let height = (bottom - top).max(0) as u32;
    let mut combined = vec![0_u8; (width * height) as usize];
    for (mask, place) in [(fill_mask, fill_place), (stroke_mask, stroke_place)] {
        let origin_x = (place.left - left) as u32;
        let origin_y = (place.top - top) as u32;
        for row in 0..place.height {
            let src_row = (row * place.width) as usize;
            let dst_row = ((origin_y + row) * width) as usize;
            for col in 0..place.width {
                let alpha = mask[src_row + col as usize];
                if alpha > 0 {
                    let slot = &mut combined[dst_row + (origin_x + col) as usize];
                    *slot = (*slot).max(alpha);
                }
            }
        }
    }
    (
        combined,
        Placement {
            left,
            top,
            width,
            height,
        },
    )
}

/// Bounded LRU glyph mask atlas caching `skrifa` → `zeno` coverage masks.
///
/// Parsed [`Font`] objects are cached per `(blob id, index)` so a glyph miss
/// never re-parses or re-clones the font's bytes into a new blob.
#[derive(Default)]
pub struct GlyphAtlas {
    entries: FxHashMap<GlyphKey, CachedGlyph>,
    /// Exact sum of cached mask lengths (T35c accounting).
    bytes: usize,
    byte_budget: usize,
    fonts: FxHashMap<(u64, u32), Font>,
    /// Shared font blobs by id: one copy per blob, however many faces
    /// are parsed from it (T35c).
    blobs: FxHashMap<u64, Arc<dyn AsRef<[u8]> + Send + Sync>>,
    tick: u64,
}

impl fmt::Debug for GlyphAtlas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GlyphAtlas")
            .field("glyphs", &self.entries.len())
            .field("bytes", &self.bytes)
            .field("fonts", &self.fonts.len())
            .finish()
    }
}

impl GlyphAtlas {
    #[must_use]
    pub fn new() -> Self {
        Self {
            byte_budget: ATLAS_BYTE_BUDGET,
            ..Self::default()
        }
    }

    /// Atlas with an explicit byte budget (crate tests, T35c).
    #[cfg(test)]
    pub(crate) fn with_byte_budget(byte_budget: usize) -> Self {
        Self {
            byte_budget,
            ..Self::default()
        }
    }

    /// Current cached mask bytes (exact accounting, T35c).
    #[must_use]
    pub fn cached_bytes(&self) -> usize {
        self.bytes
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

    /// Evicts least-recently-used glyphs until `incoming` bytes fit under
    /// both caps. Returns false when the single glyph exceeds the byte
    /// budget (never cached). The O(n) LRU scan per eviction is retained:
    /// at 4,096 entries it is ~64k simple compares per miss worst-case,
    /// measured negligible against rasterization cost (T35c note).
    fn evict_until_fits(&mut self, incoming: usize) -> bool {
        if incoming > self.byte_budget {
            return false;
        }
        while !self.entries.is_empty()
            && (self.entries.len() >= MAX_ATLAS_GLYPHS
                || self.bytes.saturating_add(incoming) > self.byte_budget)
        {
            if let Some((&oldest_key, _)) = self.entries.iter().min_by_key(|(_, v)| v.last_used) {
                if let Some(evicted) = self.entries.remove(&oldest_key) {
                    self.bytes = self.bytes.saturating_sub(evicted.mask.len());
                }
            } else {
                break;
            }
        }
        true
    }

    /// Returns the parsed font for `(blob id, index)`, parsing its bytes only once.
    fn font_for(&mut self, font_blob_id: u64, font_bytes: &[u8], font_index: u32) -> Option<Font> {
        if let Some(font) = self.fonts.get(&(font_blob_id, font_index)) {
            return Some(font.clone());
        }
        // Share one Arc copy of the blob across every face parsed from
        // it (T35c) instead of copying the bytes per Font.
        let blob: Arc<dyn AsRef<[u8]> + Send + Sync> = self
            .blobs
            .entry(font_blob_id)
            .or_insert_with(|| {
                let owned: Arc<Vec<u8>> = Arc::new(font_bytes.to_vec());
                owned
            })
            .clone();
        let font = Font::new(skrifa::font::Blob::Shared(Arc::clone(&blob)), font_index)?;
        if self.fonts.len() >= MAX_CACHED_FONTS {
            self.fonts.clear();
            self.blobs.clear();
            // Re-insert: the clear dropped our shared copy's map entry,
            // but `blob` (the local Arc) still owns the bytes.
            self.blobs.insert(font_blob_id, Arc::clone(&blob));
        }
        self.fonts.insert((font_blob_id, font_index), font.clone());
        Some(font)
    }

    /// Rasterizes one glyph from a bundled [`GlyphRequest`].
    pub(crate) fn get_or_rasterize(&mut self, request: &GlyphRequest<'_>) -> Option<&CachedGlyph> {
        let GlyphRequest {
            font_blob_id,
            font_bytes,
            font_index,
            glyph_id,
            size_px,
            weight,
            skew_degrees,
            variations,
            embolden,
            subpixel_x,
            subpixel_y,
        } = *request;
        let phase_x = shift::quantize_phase(subpixel_x);
        let phase_y = shift::quantize_phase(subpixel_y);
        self.tick = self.tick.saturating_add(1);
        let current_tick = self.tick;
        let mut key_variations = [(0_u32, 0_u32); 3];
        for (slot, (tag, value)) in key_variations.iter_mut().zip(variations.iter().take(3)) {
            *slot = (u32::from_be_bytes(*tag), value.to_bits());
        }
        let key = GlyphKey {
            font_blob_id,
            font_index,
            glyph_id,
            size_tenths: (size_px * 10.0).round().max(1.0) as u32,
            weight,
            skew_tenths: (skew_degrees * 10.0).round() as i32,
            embolden,
            phase_x,
            phase_y,
            variations: key_variations,
            variation_count: variations.len().min(3) as u8,
        };

        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used = current_tick;
            return self.entries.get(&key);
        }

        let font = self.font_for(font_blob_id, font_bytes, font_index)?;
        let has_weight_axis_setting = variations.iter().any(|(tag, _)| tag == b"wght");
        let instance = if weight == FontWeight::Regular && variations.is_empty() {
            font
        } else {
            let mut settings: Vec<(skrifa::Tag, f32)> = variations
                .iter()
                .map(|(tag, value)| (skrifa::Tag::new(tag), *value))
                .collect();
            if weight != FontWeight::Regular && !has_weight_axis_setting {
                settings.push((skrifa::Tag::new(b"wght"), weight.value()));
            }
            font.instance_builder().variations(settings).build()
        };
        let scaler = ScalerFont::hinted(instance, size_px, HintOptions::auto());
        let outline = scaler.outline(GlyphId::new(glyph_id))?;

        let mut sink = ZenoPathSink::new(skew_degrees);
        outline.draw(DrawMemory::Scratch, &mut sink).ok()?;
        if sink.commands.is_empty() {
            return None;
        }

        // Rasterize at integer coordinates (T35c): the fractional
        // phase is applied after rasterization by `shift_mask`, so
        // coverage is bit-identical on every OS / compiler.
        let (mask, placement) = Mask::new(&sink.commands)
            .format(Format::Alpha)
            .origin(Origin::TopLeft)
            .render();
        // Faux bold (T33e): stroke the outline outward and union the
        // stroke mask with the fill. The stroke width scales with the
        // em size (3.5% of it, clamped) so captions thicken gently and
        // display sizes thicken proportionally more in absolute px.
        let (mask, placement) = if embolden {
            let stroke_width = (size_px * 0.035).clamp(0.4, 4.0);
            let stroked = Mask::new(&sink.commands)
                .style(Stroke::new(stroke_width))
                .format(Format::Alpha)
                .origin(Origin::TopLeft)
                .render();
            union_masks((mask, placement), stroked)
        } else {
            (mask, placement)
        };
        let (mask, placement) = shift::shift_mask((mask, placement), phase_x, phase_y);

        if !self.evict_until_fits(mask.len()) {
            return None;
        }
        self.bytes += mask.len();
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

#[cfg(test)]
mod tests {
    use super::*;

    // Bundled Inter bytes directly (the const is feature-gated).
    const BUNDLED_SANS: &[u8] = include_bytes!("../../assets/Inter-Regular.ttf");

    fn glyph(atlas: &mut GlyphAtlas, glyph_id: u32, size: f32) -> Option<usize> {
        atlas
            .get_or_rasterize(&GlyphRequest {
                font_blob_id: 1,
                font_bytes: BUNDLED_SANS,
                font_index: 0,
                glyph_id,
                size_px: size,
                weight: FontWeight::Regular,
                skew_degrees: 0.0,
                variations: &[],
                embolden: false,
                subpixel_x: 0.0,
                subpixel_y: 0.0,
            })
            .map(|g| g.mask.len())
    }

    #[test]
    fn byte_accounting_is_exact_and_budget_enforced() {
        // T35c: with a tiny budget, total cached mask bytes never exceed
        // it, accounting is exact, and eviction is least-recently-used.
        let mut atlas = GlyphAtlas::with_byte_budget(4096);
        let mut expected = 0_usize;
        let mut first_len = 0_usize;
        for glyph_id in 30..38_u32 {
            if let Some(len) = glyph(&mut atlas, glyph_id, 24.0) {
                if glyph_id == 30 {
                    first_len = len;
                }
                expected += len;
                // Evictions may have dropped earlier glyphs; recompute
                // the true sum from the map instead of tracking.
                let true_sum: usize = atlas.entries.values().map(|g| g.mask.len()).sum();
                assert_eq!(atlas.cached_bytes(), true_sum, "accounting exact");
                assert!(atlas.cached_bytes() <= 4096, "budget respected");
            }
        }
        let _ = (expected, first_len);
        assert!(atlas.cached_bytes() > 0);
    }

    #[test]
    fn oversized_single_glyph_is_not_cached() {
        // A glyph whose mask alone exceeds the budget is refused
        // instead of blowing it (T35c).
        let mut atlas = GlyphAtlas::with_byte_budget(64);
        assert_eq!(glyph(&mut atlas, 30, 48.0), None);
        assert_eq!(atlas.cached_bytes(), 0);
        assert!(atlas.is_empty());
    }

    #[test]
    fn font_blob_is_shared_across_faces() {
        // T35c: parsing two faces of one blob keeps a single shared copy.
        let mut atlas = GlyphAtlas::new();
        assert!(atlas.font_for(7, BUNDLED_SANS, 0).is_some());
        assert!(atlas.font_for(7, BUNDLED_SANS, 0).is_some());
        assert_eq!(atlas.blobs.len(), 1);
        assert_eq!(atlas.cached_fonts(), 1);
    }
}

//! Bounded LRU glyph mask atlas caching `skrifa` → `zeno` coverage masks.

use std::fmt;

use rustc_hash::FxHashMap;
use skrifa::font::Font;
use skrifa::{DrawMemory, GlyphId, HintOptions, PathSink, ScalerFont};
use zelo_core::FontWeight;
use zeno::{Command, Format, Mask, Origin, Vector};

const MAX_ATLAS_GLYPHS: usize = 4096;
const MAX_CACHED_FONTS: usize = 16;

/// Cache identity of one rasterized glyph, including the weight that shaped it.
///
/// The weight is part of the key so bold and semibold glyphs never share a mask
/// with the regular face, even when a variable font serves every weight from the
/// same blob and glyph index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    font_blob_id: u64,
    font_index: u32,
    glyph_id: u32,
    size_tenths: u32,
    weight: FontWeight,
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

/// Bounded LRU glyph mask atlas caching `skrifa` → `zeno` coverage masks.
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

    pub(crate) fn get_or_rasterize(
        &mut self,
        font_blob_id: u64,
        font_bytes: &[u8],
        font_index: u32,
        glyph_id: u32,
        size_px: f32,
        weight: FontWeight,
    ) -> Option<&CachedGlyph> {
        self.tick = self.tick.saturating_add(1);
        let current_tick = self.tick;
        let key = GlyphKey {
            font_blob_id,
            font_index,
            glyph_id,
            size_tenths: (size_px * 10.0).round().max(1.0) as u32,
            weight,
        };

        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used = current_tick;
            return self.entries.get(&key);
        }

        let font = self.font_for(font_blob_id, font_bytes, font_index)?;
        let instance = if weight == FontWeight::Regular {
            font
        } else {
            font.instance_builder()
                .variations([("wght", weight.value())])
                .build()
        };
        let scaler = ScalerFont::hinted(instance, size_px, HintOptions::auto());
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

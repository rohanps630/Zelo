//! Clip culling for text runs: runs that cannot paint inside the
//! active clip skip shaping entirely (pure-move extraction from
//! `text.rs` for the per-file LOC ratchet).

use super::{TextDraw, TextEngine};

/// Line-break width for a run: only wrapping runs break, at the frame
/// width. Unwrapped (button label) runs never break — alignment is
/// applied as an origin offset instead.
pub(super) fn break_width(wrap: bool, frame_width: f32) -> Option<f32> {
    (wrap && frame_width > 0.0).then_some(frame_width)
}

/// True when no pixel of `draw` can land inside `clip` (physical pixels), so
/// shaping can be skipped. The run starts at its origin (less one em for
/// glyph overshoot); downward it covers its frame, or its own line boxes when
/// the text overflows a shorter (even zero-height) frame, plus one em.
pub(super) fn run_misses_clip(draw: &TextDraw<'_>, scale: f32, clip: [u32; 4]) -> bool {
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

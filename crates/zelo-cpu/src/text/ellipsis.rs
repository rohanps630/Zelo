//! Ellipsis truncation for over-wide single-line runs (T33c):
//! grapheme-boundary prefix search so measure and paint agree.

use super::TextEngine;
use zelo_core::{FontFamily as TextFamily, FontStyle, FontWeight, TextSpan};

impl TextEngine {
    /// Grapheme boundaries of `text` (0 and text end included) for
    /// ellipsis truncation (T33c).
    pub(super) fn grapheme_boundaries(text: &str) -> Vec<usize> {
        use unicode_segmentation::UnicodeSegmentation;
        let mut boundaries: Vec<usize> = text.grapheme_indices(true).map(|(i, _)| i).collect();
        boundaries.push(text.len());
        boundaries
    }

    /// Longest grapheme prefix of `text` that, with an appended ellipsis,
    /// shapes within `limit_px` physical pixels (T33c). Binary search over
    /// grapheme boundaries; each probe shapes one owned candidate string.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ellipsize_candidate(
        &mut self,
        text: &str,
        font_size: f32,
        weight: FontWeight,
        family: TextFamily,
        font_style: FontStyle,
        tabular_nums: bool,
        scale: f32,
        limit_px: f32,
        spans: &[TextSpan],
        line_height: Option<f32>,
        letter_spacing: Option<f32>,
        boundaries: &[usize],
    ) -> String {
        let fits = |engine: &mut Self, prefix: &str| -> bool {
            let mut candidate = String::with_capacity(prefix.len() + "…".len());
            candidate.push_str(prefix);
            candidate.push('…');
            let layout = engine.build_layout(
                &candidate,
                font_size,
                weight,
                family,
                font_style,
                tabular_nums,
                scale,
                None,
                spans,
                line_height,
                letter_spacing,
            );
            layout.width() <= limit_px
        };
        let (mut lo, mut hi) = (0usize, boundaries.len() - 1);
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            if fits(self, &text[..boundaries[mid]]) {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let mut out = String::with_capacity(boundaries[lo] + "…".len());
        out.push_str(&text[..boundaries[lo]]);
        out.push('…');
        out
    }
}

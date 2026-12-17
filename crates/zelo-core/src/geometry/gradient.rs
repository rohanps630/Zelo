//! Multi-stop linear gradients (pure move from `geometry.rs` for the
//! per-file LOC ratchet).

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use super::Color;

/// One colour stop of a [`LinearGradient`]: `offset` is clamped to `0.0..=1.0`
/// along the gradient axis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    pub offset: f32,
    pub color: Color,
}

impl GradientStop {
    #[must_use]
    pub fn new(offset: f32, color: Color) -> Self {
        Self {
            // `clamp` passes NaN through; a NaN stop offset would poison
            // sampling, so non-finite offsets rest at the gradient start.
            offset: if offset.is_finite() {
                offset.clamp(0.0, 1.0)
            } else {
                0.0
            },
            color,
        }
    }

    #[must_use]
    pub const fn at_start(color: Color) -> Self {
        Self { offset: 0.0, color }
    }

    #[must_use]
    pub const fn at_end(color: Color) -> Self {
        Self { offset: 1.0, color }
    }
}

/// A straight multi-stop colour ramp swept across a rect at `angle_degrees`.
///
/// `0°` runs left → right and `90°` runs top → bottom (clockwise, matching
/// screen coordinates). Stops are sorted by offset and clamped at both ends,
/// so a two-stop gradient needs no special casing in the rasterizer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinearGradient {
    pub angle_degrees: f32,
    pub stops: SmallVec<[GradientStop; 4]>,
}

impl LinearGradient {
    /// A two-stop ramp from `from` to `to` at `angle_degrees`.
    #[must_use]
    pub fn two_stop(angle_degrees: f32, from: Color, to: Color) -> Self {
        Self {
            angle_degrees,
            stops: SmallVec::from_slice(&[GradientStop::at_start(from), GradientStop::at_end(to)]),
        }
    }

    /// The same ramp with one more stop inserted (kept sorted by offset).
    /// Beyond the 32-stop rasterizer budget the ramp is returned
    /// unchanged — the extra stop is ignored rather than evicting the
    /// highest-offset (end) stop (T37b).
    #[must_use]
    pub fn with_stop(mut self, stop: GradientStop) -> Self {
        if self.stops.len() >= 32 {
            return self;
        }
        let stop = GradientStop::new(stop.offset, stop.color);
        let position = self
            .stops
            .iter()
            .position(|existing| stop.offset < existing.offset)
            .unwrap_or(self.stops.len());
        self.stops.insert(position, stop);
        self.stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        self.stops.truncate(32);
        self
    }

    /// True when the ramp would paint at least one pixel.
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.stops.len() >= 2 && self.stops.iter().any(|stop| stop.color.a > 0)
    }
}

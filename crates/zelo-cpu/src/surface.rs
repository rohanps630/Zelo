//! Pooled RGBA8 pixel surface and the clip helpers shared by the rasterizers.

use zelo_core::Color;

/// Pooled RGBA8 pixel surface used for zero-allocation steady-state CPU rendering.
#[derive(Debug, Clone)]
pub struct SurfaceBuffer {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    /// Requested dims when this surface was clamped (or a resize failed
    /// and the old surface was kept) — visible mismatch reporting (T37l).
    clamped_from: Option<(u32, u32)>,
}

/// Fallible surface allocation failure (T37l): sizes whose byte count
/// overflows `usize`, or allocations the allocator refuses, return this
/// instead of aborting the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceError {
    /// `width * height * 4` overflowed `usize` (or exceeded the cap-derived bound).
    SizeOverflow { width: u32, height: u32 },
    /// The allocator refused the reservation.
    AllocFailed { bytes: usize },
}

impl std::fmt::Display for SurfaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SurfaceError::SizeOverflow { width, height } => {
                write!(f, "surface {width}x{height} byte size overflows")
            }
            SurfaceError::AllocFailed { bytes } => {
                write!(f, "surface allocation of {bytes} bytes failed")
            }
        }
    }
}

impl std::error::Error for SurfaceError {}

/// Largest framebuffer `SurfaceBuffer` will materialise, in bytes (512 MiB):
/// enough for 8K @2×DPR, small enough that a hostile or non-finite size can
/// never trigger a multi-gigabyte aborting allocation.
pub const MAX_SURFACE_BYTES: usize = 512 * 1024 * 1024;

impl SurfaceBuffer {
    /// Clamps requested dimensions so the RGBA buffer stays within
    /// [`MAX_SURFACE_BYTES`], halving the larger side until it fits. The
    /// returned dimensions are what `width()`/`height()` will report, so
    /// callers must not assume their requested size was honoured verbatim.
    fn clamped_dims(width: u32, height: u32) -> (u32, u32) {
        let (mut width, mut height) = (width.max(1), height.max(1));
        while (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4)
            > MAX_SURFACE_BYTES
        {
            if width >= height && width > 1 {
                width /= 2;
            } else if height > 1 {
                height /= 2;
            } else {
                break;
            }
        }
        (width, height)
    }

    /// Fallible constructor (T37l): checked size math and a fallible
    /// reservation — never aborts on overflow or allocation refusal.
    /// Oversized requests clamp to the byte cap exactly like [`Self::new`]
    /// (see [`Self::clamp_info`]).
    pub fn try_new(width: u32, height: u32) -> Result<Self, SurfaceError> {
        let requested = (width, height);
        // Overflow of the *requested* size is an error, not a silent clamp
        // (T37l); merely over-cap (but representable) requests clamp below.
        (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or(SurfaceError::SizeOverflow { width, height })?;
        let (width, height) = Self::clamped_dims(width, height);
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or(SurfaceError::SizeOverflow { width, height })?;
        let mut pixels: Vec<u8> = Vec::new();
        pixels
            .try_reserve_exact(len)
            .map_err(|_| SurfaceError::AllocFailed { bytes: len })?;
        pixels.resize(len, 0);
        Ok(Self {
            width,
            height,
            pixels,
            clamped_from: ((width, height) != requested).then_some(requested),
        })
    }

    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        // Infallible convenience: on allocation failure fall back to a
        // 1x1 surface (the clamp report stays visible via clamp_info).
        Self::try_new(width, height).unwrap_or_else(|_| Self {
            width: 1,
            height: 1,
            pixels: vec![0; 4],
            clamped_from: Some((width, height)),
        })
    }

    /// Requested dimensions when this surface was clamped to the byte
    /// cap or a resize failed and the old surface was kept (`None` when
    /// the surface is exactly as requested).
    #[must_use]
    pub const fn clamp_info(&self) -> Option<(u32, u32)> {
        self.clamped_from
    }

    /// Fallible resize (T37l): on failure the old surface is kept intact
    /// and `clamp_info` records the request. Success clears stale bytes
    /// (defence in depth; the frame transaction also forces a full
    /// repaint on an invalid surface).
    pub fn try_resize(&mut self, width: u32, height: u32) -> Result<(), SurfaceError> {
        let requested = (width, height);
        (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or(SurfaceError::SizeOverflow { width, height })?;
        let (width, height) = Self::clamped_dims(width, height);
        if self.width == width && self.height == height {
            // A previous clamp/failure must not stay stale when the request
            // now matches the surface and succeeds.
            self.clamped_from = ((width, height) != requested).then_some(requested);
            return Ok(());
        }
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or(SurfaceError::SizeOverflow { width, height })?;
        if len > self.pixels.capacity() {
            self.pixels
                .try_reserve_exact(len.saturating_sub(self.pixels.len()))
                .map_err(|_| SurfaceError::AllocFailed { bytes: len })?;
        }
        self.width = width;
        self.height = height;
        self.clamped_from = ((width, height) != requested).then_some(requested);
        self.pixels.clear();
        self.pixels.resize(len, 0);
        Ok(())
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if self.try_resize(width, height).is_err() {
            // Keep the old surface; clamp_info records the request so
            // the mismatch is visible instead of silent (T37l).
            self.clamped_from = Some((width, height));
        }
    }

    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Mutable pixel access for backend readback compositing.
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }

    #[must_use]
    pub fn pixel_at(&self, x: u32, y: u32) -> Option<Color> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        Some(Color::rgba(
            *self.pixels.get(idx)?,
            *self.pixels.get(idx + 1)?,
            *self.pixels.get(idx + 2)?,
            *self.pixels.get(idx + 3)?,
        ))
    }

    /// Fills one horizontal run of `y` with an opaque colour.
    ///
    /// A run is written as a slice of pixels instead of one `blend_pixel` call
    /// per pixel, which is what keeps a large surface fill close to memory
    /// bandwidth rather than to per-pixel float maths.
    pub(crate) fn fill_run(&mut self, x0: u32, x1: u32, y: u32, src: Color) {
        if y >= self.height || x0 >= x1 {
            return;
        }
        let x1 = x1.min(self.width);
        if x0 >= x1 {
            return;
        }
        let row = y as usize * self.width as usize;
        let start = (row + x0 as usize) * 4;
        let end = (row + x1 as usize) * 4;
        let Some(slice) = self.pixels.get_mut(start..end) else {
            return;
        };
        let pixel = [src.r, src.g, src.b, 255];
        for chunk in slice.as_chunks_mut::<4>().0 {
            chunk.copy_from_slice(&pixel);
        }
    }

    /// Blends one horizontal run at a constant coverage.
    ///
    /// Integer blends per pixel instead of float maths, which is what makes a
    /// large shadow's fully covered interior cheap.
    pub(crate) fn blend_run(&mut self, x0: u32, x1: u32, y: u32, src: Color, coverage: f32) {
        if y >= self.height || x0 >= x1 {
            return;
        }
        let x1 = x1.min(self.width);
        if x0 >= x1 {
            return;
        }
        let alpha = (f32::from(src.a) / 255.0) * coverage.clamp(0.0, 1.0);
        if alpha <= 0.0 {
            return;
        }
        let scale = (alpha * 255.0).round().clamp(0.0, 255.0) as u32;
        if scale >= 255 {
            self.fill_run(x0, x1, y, src);
            return;
        }
        let inverse = 255 - scale;
        let row = y as usize * self.width as usize;
        let start = (row + x0 as usize) * 4;
        let end = (row + x1 as usize) * 4;
        let Some(slice) = self.pixels.get_mut(start..end) else {
            return;
        };
        let (r, g, b, a) = (
            u32::from(src.r) * scale,
            u32::from(src.g) * scale,
            u32::from(src.b) * scale,
            255 * scale,
        );
        for chunk in slice.as_chunks_mut::<4>().0 {
            chunk[0] = ((r + u32::from(chunk[0]) * inverse) / 255) as u8;
            chunk[1] = ((g + u32::from(chunk[1]) * inverse) / 255) as u8;
            chunk[2] = ((b + u32::from(chunk[2]) * inverse) / 255) as u8;
            chunk[3] = ((a + u32::from(chunk[3]) * inverse) / 255) as u8;
        }
    }

    pub(crate) fn blend_pixel(&mut self, x: u32, y: u32, src: Color, coverage: f32) {
        if x >= self.width || y >= self.height || coverage <= 0.0 {
            return;
        }
        let alpha = (f32::from(src.a) / 255.0) * coverage.clamp(0.0, 1.0);
        if alpha <= 0.0 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let Some(dst) = self.pixels.get_mut(idx..idx + 4) else {
            return;
        };
        if alpha >= 0.999 {
            dst[0] = src.r;
            dst[1] = src.g;
            dst[2] = src.b;
            dst[3] = 255;
        } else {
            let inv = 1.0 - alpha;
            dst[0] = (f32::from(src.r) * alpha + f32::from(dst[0]) * inv).round() as u8;
            dst[1] = (f32::from(src.g) * alpha + f32::from(dst[1]) * inv).round() as u8;
            dst[2] = (f32::from(src.b) * alpha + f32::from(dst[2]) * inv).round() as u8;
            dst[3] = (255.0 * alpha + f32::from(dst[3]) * inv).round() as u8;
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct DrawContext {
    pub(crate) scale: f32,
    pub(crate) opacity: f32,
    pub(crate) clip: [u32; 4],
    /// Un-intersected rounded clip rect in physical pixels (never shrunk by dirty rects).
    pub(crate) clip_box: [f32; 4],
    /// Corner radius of the active clip in physical pixels (0 = square clip).
    pub(crate) clip_radius: f32,
    /// Parent rounded clip box (T37a): coverage is the MINIMUM over the
    /// innermost two rounded boxes; deeper nesting uses the two innermost.
    pub(crate) clip_box2: [f32; 4],
    pub(crate) clip_radius2: f32,
}

/// True when `py` is at least one clip radius inside the clip box.
pub(crate) fn clip_row_safe(ctx: &DrawContext, py: f32) -> bool {
    let safe = |b: [f32; 4], r: f32| r <= 0.0 || (py >= b[1] + r && py <= b[3] - r);
    safe(ctx.clip_box, ctx.clip_radius) && safe(ctx.clip_box2, ctx.clip_radius2)
}

/// First pixel column that is at least one clip radius inside the clip box.
pub(crate) fn clip_safe_x0(ctx: &DrawContext) -> u32 {
    let x0 = |b: [f32; 4], r: f32| {
        if r <= 0.0 {
            0
        } else {
            (b[0] + r).ceil().max(0.0) as u32
        }
    };
    x0(ctx.clip_box, ctx.clip_radius).max(x0(ctx.clip_box2, ctx.clip_radius2))
}

/// One past the last pixel column that is at least one clip radius inside the clip box.
pub(crate) fn clip_safe_x1(ctx: &DrawContext) -> u32 {
    let x1 = |b: [f32; 4], r: f32| {
        if r <= 0.0 {
            u32::MAX
        } else {
            ((b[2] - r).floor() - 1.0).max(0.0) as u32
        }
    };
    x1(ctx.clip_box, ctx.clip_radius).min(x1(ctx.clip_box2, ctx.clip_radius2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn try_resize_grows_after_shrink_and_clears_a_stale_clamp() -> Result<(), SurfaceError> {
        let mut surface = SurfaceBuffer::new(10, 10);
        surface.try_resize(2, 2)?; // shrink: capacity stays, len drops to 16
        surface.try_resize(20, 20)?; // grow: reserve relative to len, not capacity

        let len = 20 * 20 * 4;
        assert!(
            surface.pixels.capacity() >= len,
            "the fallible reserve covers the whole grown buffer: {} < {len}",
            surface.pixels.capacity()
        );
        assert_eq!(surface.pixels().len(), len);
        assert_eq!(surface.clamp_info(), None);

        surface.clamped_from = Some((99, 99));
        surface.try_resize(20, 20)?; // matching request clears the stale report
        assert_eq!(surface.clamp_info(), None);
        Ok(())
    }
}

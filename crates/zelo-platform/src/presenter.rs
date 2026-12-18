//! Narrow frame presentation seam: backends turn an RGBA8 framebuffer into
//! pixels on screen without the runtime knowing which API drew them.

#[cfg(not(target_arch = "wasm32"))]
use softbuffer::{Context, Surface};
#[cfg(not(target_arch = "wasm32"))]
use std::num::NonZeroU32;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use winit::window::Window;

use crate::PlatformError;

/// Outcome of one presenter call (F01, V03): success does not always mean
/// pixels reached the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresentOutcome {
    /// The frame reached the presentation surface.
    #[default]
    Presented,
    /// Nothing was shown yet; request another redraw without new input
    /// (device rebuild deferral or temporary acquisition timeout).
    RetryRedraw,
    /// Nothing was shown because the surface is occluded; stay
    /// hidden/unpresented without spinning until occlusion ends.
    Skipped,
    /// Nothing was shown after acquisition retries were exhausted (V03/W02):
    /// an initial present is a terminal startup failure.
    AcquisitionExhausted,
}

/// Presents finished RGBA8 frames to a native window.
pub trait Presenter {
    /// Sizes the presentation surface (called before presenting a new extent).
    fn resize(&mut self, width: u32, height: u32) -> Result<(), PlatformError>;

    /// Presents `rgba` (`width * height * 4` bytes at the last resized extent).
    fn present(&mut self, rgba: &[u8]) -> Result<(), PlatformError>;

    /// Outcome of the last `present`; clears on read (F01, V03).
    fn take_present_outcome(&mut self) -> PresentOutcome {
        PresentOutcome::Presented
    }
}

/// Default presenter: `softbuffer` over the winit window.
#[cfg(not(target_arch = "wasm32"))]
pub struct SoftbufferPresenter {
    _context: Context<Arc<Window>>,
    surface: Surface<Arc<Window>, Arc<Window>>,
    /// Pooled packing scratch: reused across frames so presentation never
    /// allocates a fresh `w*h` pixel vector per frame.
    scratch: Vec<u32>,
}

#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Debug for SoftbufferPresenter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoftbufferPresenter")
            .finish_non_exhaustive()
    }
}

/// Startup presenter choice (T19): decided once, before the first
/// frame — never switched live.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartupPresenter {
    /// The factory-built presenter (e.g. GPU direct-present).
    Factory,
    /// The factory failed: fall back to the CPU softbuffer presenter.
    CpuFallback,
}

#[must_use]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) const fn startup_presenter(factory_ok: bool) -> StartupPresenter {
    if factory_ok {
        StartupPresenter::Factory
    } else {
        StartupPresenter::CpuFallback
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl SoftbufferPresenter {
    pub fn new(window: Arc<Window>) -> Result<Self, PlatformError> {
        let context = Context::new(Arc::clone(&window))
            .map_err(|err| PlatformError::PresentFailed(err.to_string()))?;
        let surface = Surface::new(&context, window)
            .map_err(|err| PlatformError::PresentFailed(err.to_string()))?;
        Ok(Self {
            _context: context,
            surface,
            scratch: Vec::new(),
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Presenter for SoftbufferPresenter {
    fn resize(&mut self, width: u32, height: u32) -> Result<(), PlatformError> {
        let (Some(width), Some(height)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return Ok(());
        };
        self.surface
            .resize(width, height)
            .map_err(|err| PlatformError::PresentFailed(err.to_string()))
    }

    fn present(&mut self, rgba: &[u8]) -> Result<(), PlatformError> {
        let mut buffer = self
            .surface
            .buffer_mut()
            .map_err(|err| PlatformError::PresentFailed(err.to_string()))?;

        pack_rgba_into(&mut self.scratch, rgba);
        for (dst, packed) in buffer.iter_mut().zip(self.scratch.iter().copied()) {
            *dst = packed;
        }

        buffer
            .present()
            .map_err(|err| PlatformError::PresentFailed(err.to_string()))
    }
}

/// Packs RGBA8 bytes into softbuffer's `0x00_RR_GG_BB` u32 pixels in a
/// reusable scratch vector (cleared, capacity retained across frames).
/// Trailing partial pixels are dropped (zip semantics at the call site).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn pack_rgba_into(scratch: &mut Vec<u32>, rgba: &[u8]) {
    scratch.clear();
    let (chunks, _) = rgba.as_chunks::<4>();
    scratch.extend(
        chunks
            .iter()
            .map(|&[r, g, b, _]| (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default)]
    struct RecordingPresenter {
        extent: (u32, u32),
        frames: Vec<Vec<u8>>,
    }

    impl Presenter for RecordingPresenter {
        fn resize(&mut self, width: u32, height: u32) -> Result<(), PlatformError> {
            self.extent = (width, height);
            Ok(())
        }

        fn present(&mut self, rgba: &[u8]) -> Result<(), PlatformError> {
            self.frames.push(rgba.to_vec());
            Ok(())
        }
    }

    #[test]
    fn presenters_receive_resizes_and_frames_through_the_trait() -> Result<(), PlatformError> {
        let mut presenter = RecordingPresenter::default();
        presenter.resize(4, 2)?;
        presenter.present(&[7_u8; 32])?;
        assert_eq!(presenter.extent, (4, 2));
        assert_eq!(presenter.frames.len(), 1);
        assert_eq!(presenter.frames[0].len(), 32);
        Ok(())
    }

    #[test]
    fn pack_rgba_drops_alpha_and_partial_pixels() {
        let mut scratch = Vec::new();
        pack_rgba_into(&mut scratch, &[255, 0, 0, 128, 0, 255, 0, 255]);
        assert_eq!(scratch, [0x00FF_0000, 0x0000_FF00]);
        pack_rgba_into(&mut scratch, &[1, 2, 3]);
        assert!(scratch.is_empty(), "partial pixels are dropped");
        pack_rgba_into(&mut scratch, &[]);
        assert!(scratch.is_empty());
    }
}

/// Web stub: there is no softbuffer window on the web target.
#[cfg(target_arch = "wasm32")]
#[derive(Debug)]
pub struct SoftbufferPresenter;

#[cfg(target_arch = "wasm32")]
impl SoftbufferPresenter {
    pub fn new() -> Result<Self, PlatformError> {
        Err(PlatformError::Unsupported("no native window on web"))
    }
}

#[cfg(target_arch = "wasm32")]
impl Presenter for SoftbufferPresenter {
    fn resize(&mut self, _width: u32, _height: u32) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported("no native window on web"))
    }

    fn present(&mut self, _rgba: &[u8]) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported("no native window on web"))
    }
}

#[cfg(test)]
mod startup_tests {
    use super::{StartupPresenter, startup_presenter};

    #[test]
    fn startup_decision_table() {
        assert_eq!(startup_presenter(true), StartupPresenter::Factory);
        assert_eq!(startup_presenter(false), StartupPresenter::CpuFallback);
    }
}

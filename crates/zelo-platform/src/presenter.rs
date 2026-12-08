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

/// Presents finished RGBA8 frames to a native window.
pub trait Presenter {
    /// Sizes the presentation surface (called before presenting a new extent).
    fn resize(&mut self, width: u32, height: u32) -> Result<(), PlatformError>;

    /// Presents `rgba` (`width * height * 4` bytes at the last resized extent).
    fn present(&mut self, rgba: &[u8]) -> Result<(), PlatformError>;
}

/// Default presenter: `softbuffer` over the winit window.
#[cfg(not(target_arch = "wasm32"))]
pub struct SoftbufferPresenter {
    _context: Context<Arc<Window>>,
    surface: Surface<Arc<Window>, Arc<Window>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Debug for SoftbufferPresenter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoftbufferPresenter")
            .finish_non_exhaustive()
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

        for (dst, packed) in buffer.iter_mut().zip(pack_rgba(rgba)) {
            *dst = packed;
        }

        buffer
            .present()
            .map_err(|err| PlatformError::PresentFailed(err.to_string()))
    }
}

/// Packs RGBA8 bytes into softbuffer's `0x00_RR_GG_BB` u32 pixels.
/// Trailing partial pixels are dropped (zip semantics at the call site).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn pack_rgba(rgba: &[u8]) -> Vec<u32> {
    let (chunks, _) = rgba.as_chunks::<4>();
    chunks
        .iter()
        .map(|&[r, g, b, _]| (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b))
        .collect()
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
        assert_eq!(
            pack_rgba(&[255, 0, 0, 128, 0, 255, 0, 255]),
            [0x00FF_0000, 0x0000_FF00]
        );
        assert!(
            pack_rgba(&[1, 2, 3]).is_empty(),
            "partial pixels are dropped"
        );
        assert!(pack_rgba(&[]).is_empty());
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

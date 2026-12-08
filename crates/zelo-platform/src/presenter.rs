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

        // Convert RGBA8 bytes into softbuffer's 0x00_RR_GG_BB u32 pixels.
        let (chunks, _) = rgba.as_chunks::<4>();
        for (dst, &[r, g, b, _]) in buffer.iter_mut().zip(chunks) {
            *dst = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
        }

        buffer
            .present()
            .map_err(|err| PlatformError::PresentFailed(err.to_string()))
    }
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

//! Canvas 2D presenter: dirty-rect `putImageData` over CPU surfaces.

use crate::state::PresentStatus;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};
use zelo_cpu::SurfaceBuffer;

pub(crate) fn clipped_crop(
    (x, y, w, h): (i32, i32, u32, u32),
    width: u32,
    height: u32,
) -> Option<(u32, u32, u32, u32)> {
    let clip = |origin: i32, len: u32, limit: u32| {
        let start = origin.max(0) as u32;
        let end = (i64::from(origin) + i64::from(len)).clamp(0, i64::from(limit)) as u32;
        (start, end.saturating_sub(start))
    };
    let (x, w) = clip(x, w, width);
    let (y, h) = clip(y, h, height);
    (w > 0 && h > 0).then_some((x, y, w, h))
}

pub(crate) fn log_error(context: &str, error: &str) {
    web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&format!(
        "{context}: {error}"
    )));
}

pub(crate) fn js_err(value: wasm_bindgen::JsValue) -> String {
    value
        .as_string()
        .unwrap_or_else(|| "web canvas error".to_owned())
}

/// Presents CPU surfaces on a 2D canvas context, dirty-rectangle first.
///
/// The inherent [`CanvasPresenter::present`] is the dirty-cropped path the
/// web runtime drives. The `Presenter` trait impl below necessarily takes a
/// whole RGBA frame (the trait carries no dirty extent) and therefore
/// uploads the full canvas; prefer the inherent path on web.
pub struct CanvasPresenter {
    context: CanvasRenderingContext2d,
    canvas: HtmlCanvasElement,
    extent: (u32, u32),
}

impl std::fmt::Debug for CanvasPresenter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CanvasPresenter").finish_non_exhaustive()
    }
}

impl CanvasPresenter {
    /// Acquires the canvas 2D context or reports why it is unavailable.
    pub fn new(canvas: HtmlCanvasElement) -> Result<Self, String> {
        let context = canvas
            .get_context("2d")
            .map_err(js_err)?
            .ok_or_else(|| "2d canvas context unavailable".to_owned())?
            .dyn_into::<CanvasRenderingContext2d>()
            .map_err(|_| "2d canvas context has the wrong type".to_owned())?;
        let extent = (canvas.width().max(1), canvas.height().max(1));
        Ok(Self {
            context,
            canvas,
            extent,
        })
    }

    /// Blits `surface`, restricted to `dirty` (physical pixels) when given.
    /// Dirty presents upload only the dirty rows (cropped `ImageData`), so a
    /// hover-sized repaint copies a hover-sized slice, not the whole frame.
    pub fn present(
        &self,
        surface: &SurfaceBuffer,
        dirty: Option<(i32, i32, u32, u32)>,
    ) -> Result<(), String> {
        self.present_status(surface, dirty).map(|_| ())
    }

    pub(crate) fn present_status(
        &self,
        surface: &SurfaceBuffer,
        dirty: Option<(i32, i32, u32, u32)>,
    ) -> Result<PresentStatus, String> {
        let width = surface.width();
        let height = surface.height();
        let Some((x0, y0, w, h)) =
            clipped_crop(dirty.unwrap_or((0, 0, width, height)), width, height)
        else {
            return Ok(PresentStatus::Skipped);
        };
        if w != width || h != height {
            let mut cropped = Vec::with_capacity(w as usize * h as usize * 4);
            let stride = width as usize * 4;
            for row in 0..h as usize {
                let start = (y0 as usize + row) * stride + x0 as usize * 4;
                let end = start + w as usize * 4;
                if let Some(bytes) = surface.pixels().get(start..end) {
                    cropped.extend_from_slice(bytes);
                }
            }
            let image = web_sys::ImageData::new_with_u8_clamped_array_and_sh(
                wasm_bindgen::Clamped(&cropped),
                w,
                h,
            )
            .map_err(js_err)?;
            self.context
                .put_image_data(&image, f64::from(x0), f64::from(y0))
                .map_err(js_err)?;
        } else {
            let image = web_sys::ImageData::new_with_u8_clamped_array_and_sh(
                wasm_bindgen::Clamped(surface.pixels()),
                width,
                height,
            )
            .map_err(js_err)?;
            self.context
                .put_image_data(&image, 0.0, 0.0)
                .map_err(js_err)?;
        }
        Ok(PresentStatus::Uploaded)
    }

    /// Returns the HTML canvas that receives the presented pixels.
    #[must_use]
    pub fn canvas(&self) -> &HtmlCanvasElement {
        &self.canvas
    }
}

impl zelo::platform::Presenter for CanvasPresenter {
    fn resize(&mut self, width: u32, height: u32) -> Result<(), zelo::platform::PlatformError> {
        // Same cap as the mount path: a hostile extent must not force a
        // gigantic canvas allocation (or overflow the length check below).
        let width = width.clamp(1, crate::state::MAX_CANVAS_DIM);
        let height = height.clamp(1, crate::state::MAX_CANVAS_DIM);
        self.canvas.set_width(width);
        self.canvas.set_height(height);
        self.extent = (width, height);
        Ok(())
    }

    fn present(&mut self, rgba: &[u8]) -> Result<(), zelo::platform::PlatformError> {
        let (width, height) = self.extent;
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return Err(zelo::platform::PlatformError::PresentFailed(format!(
                "frame length {} does not match {width}x{height} RGBA extent",
                rgba.len()
            )));
        }
        let image = web_sys::ImageData::new_with_u8_clamped_array_and_sh(
            wasm_bindgen::Clamped(rgba),
            width,
            height,
        )
        .map_err(|error| zelo::platform::PlatformError::PresentFailed(js_err(error)))?;
        self.context
            .put_image_data(&image, 0.0, 0.0)
            .map_err(|error| zelo::platform::PlatformError::PresentFailed(js_err(error)))
    }
}

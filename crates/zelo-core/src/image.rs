//! Backend-agnostic image handles and RGBA8 texture storage.
//!
//! `Node` carries only a lightweight [`ImageId`] and [`ImageFit`] so rebuilding
//! a view never copies pixel buffers. The renderer owns the backing
//! [`ImageStore`] and blits pixels directly inside the active dirty/clip rect.

use std::sync::Arc;

use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

/// Opaque handle referencing an uploaded RGBA8 image inside [`ImageStore`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ImageId(u64);

impl ImageId {
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

/// Computes the destination rect and normalized source rect for `fit`
/// of an `image_size` image inside `box_rect` (all in the box's space).
///
/// The single shared implementation behind both backends (CPU reference
/// semantics): `Fill` stretches to the box, `Contain` letterboxes the
/// whole image, `Cover` fills the box and crops the source symmetrically.
/// Degenerate image sizes fall back to the full box with a full source.
#[must_use]
pub fn fit_into(
    box_rect: crate::geometry::Rect,
    image_size: crate::geometry::Size,
    fit: ImageFit,
) -> (crate::geometry::Rect, crate::geometry::Rect) {
    use crate::geometry::Rect;
    let full_source = Rect::new(0.0, 0.0, 1.0, 1.0);
    let (iw, ih) = (image_size.width, image_size.height);
    if !(iw.is_finite() && ih.is_finite() && iw > 0.0 && ih > 0.0) {
        return (box_rect, full_source);
    }
    let (bw, bh) = (box_rect.width.max(0.0), box_rect.height.max(0.0));
    match fit {
        ImageFit::Fill => (box_rect, full_source),
        ImageFit::Contain => {
            let scale = (bw / iw).min(bh / ih);
            let (dw, dh) = (iw * scale, ih * scale);
            (
                Rect::new(
                    box_rect.x + (bw - dw) * 0.5,
                    box_rect.y + (bh - dh) * 0.5,
                    dw,
                    dh,
                ),
                full_source,
            )
        }
        ImageFit::Cover => {
            let scale = (bw / iw).max(bh / ih);
            if !(scale.is_finite() && scale > 0.0) {
                return (box_rect, full_source);
            }
            let src_w = (bw / (iw * scale)).clamp(0.0, 1.0);
            let src_h = (bh / (ih * scale)).clamp(0.0, 1.0);
            (
                box_rect,
                Rect::new((1.0 - src_w) * 0.5, (1.0 - src_h) * 0.5, src_w, src_h),
            )
        }
    }
}

/// How an image fits inside its laid-out element bounds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImageFit {
    /// Scales uniformly so the whole image is visible (letterboxed if aspect differs).
    #[default]
    Contain,
    /// Scales uniformly to fill the box completely, cropping overflow.
    Cover,
    /// Stretches independently on X and Y to fill the exact box.
    Fill,
}

/// Validated RGBA8 pixel buffer shared cheaply via `Arc<[u8]>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageData {
    width: u32,
    height: u32,
    pixels: Arc<[u8]>,
}

impl ImageData {
    /// Creates an RGBA8 image when `width > 0`, `height > 0`, and
    /// `pixels.len() == width * height * 4`.
    #[must_use]
    pub fn from_rgba(width: u32, height: u32, pixels: impl Into<Arc<[u8]>>) -> Option<Self> {
        let pixels: Arc<[u8]> = pixels.into();
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if width == 0 || height == 0 || pixels.len() != expected {
            return None;
        }
        Some(Self {
            width,
            height,
            pixels,
        })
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
}

/// Retained store mapping [`ImageId`] handles to RGBA8 [`ImageData`].
#[derive(Debug, Default)]
pub struct ImageStore {
    next_id: u64,
    images: FxHashMap<ImageId, ImageData>,
}

impl ImageStore {
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_id: 1,
            images: FxHashMap::default(),
        }
    }

    /// Inserts validated RGBA8 pixels and returns their handle, or [`None`] if
    /// dimensions are zero or the byte length does not match `width * height * 4`.
    pub fn insert_rgba(
        &mut self,
        width: u32,
        height: u32,
        pixels: impl Into<Arc<[u8]>>,
    ) -> Option<ImageId> {
        let data = ImageData::from_rgba(width, height, pixels)?;
        let id = ImageId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let _ = self.images.insert(id, data);
        Some(id)
    }

    #[must_use]
    pub fn get(&self, id: ImageId) -> Option<&ImageData> {
        self.images.get(&id)
    }

    /// Releases an image handle, freeing its pixel buffer once no clones remain.
    pub fn remove(&mut self, id: ImageId) -> bool {
        self.images.remove(&id).is_some()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.images.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_into_modes() {
        use crate::geometry::{Rect, Size};
        let boxed = Rect::new(10.0, 20.0, 100.0, 100.0);
        let img = Size::new(40.0, 20.0);

        let (dst, src) = fit_into(boxed, img, ImageFit::Fill);
        assert_eq!(dst, boxed);
        assert_eq!(src, Rect::new(0.0, 0.0, 1.0, 1.0));

        let (dst, src) = fit_into(boxed, img, ImageFit::Contain);
        assert_eq!(dst, Rect::new(10.0, 45.0, 100.0, 50.0), "letterboxed");
        assert_eq!(src, Rect::new(0.0, 0.0, 1.0, 1.0));

        let (dst, src) = fit_into(boxed, img, ImageFit::Cover);
        assert_eq!(dst, boxed);
        assert_eq!(src, Rect::new(0.25, 0.0, 0.5, 1.0), "center crop");

        // Degenerate sizes never divide by zero.
        let (dst, src) = fit_into(boxed, Size::new(0.0, 0.0), ImageFit::Cover);
        assert_eq!(dst, boxed);
        assert_eq!(src, Rect::new(0.0, 0.0, 1.0, 1.0));
        let (dst, _) = fit_into(boxed, Size::new(f32::NAN, 10.0), ImageFit::Contain);
        assert_eq!(dst, boxed);
    }

    #[test]
    fn store_validates_dimensions_and_manages_handles() {
        let mut store = ImageStore::new();
        assert!(store.is_empty());
        assert_eq!(store.insert_rgba(0, 4, vec![]), None);
        assert_eq!(store.insert_rgba(2, 2, vec![0; 12]), None);

        let id = store.insert_rgba(2, 2, vec![255; 16]);
        let Some(id) = id else {
            assert_eq!(store.len(), 999, "a well-formed 2x2 RGBA image must insert");
            return;
        };
        assert_eq!(store.len(), 1);
        assert_eq!(store.get(id).map(ImageData::width), Some(2));
        assert_eq!(store.get(id).map(ImageData::height), Some(2));
        assert!(store.remove(id));
        assert!(store.is_empty());
    }
}

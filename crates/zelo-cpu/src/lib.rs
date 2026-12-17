//! Dirty-rect clipped CPU rasterizer backing both production windows and headless tests.

pub mod gradient;
pub mod image;
pub mod path;
mod repaint;
pub mod resources;
mod shadow;
mod shapes;
mod surface;
pub mod text;

#[cfg(test)]
#[path = "png_tests.rs"]
mod png_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_scratch_alpha;

use std::convert::Infallible;
use std::sync::Arc;

use zelo_core::{Color, ImageId, ImageStore, PathData, PathId, PathStore, Point, Rect};
use zelo_paint::{DirtyRegions, PaintList, Renderer};

use crate::image::decode_png;
use crate::shapes::IconCache;

pub use resources::{RenderBackend, RenderResources};
pub(crate) use surface::{DrawContext, clip_row_safe, clip_safe_x0, clip_safe_x1};
pub use surface::{SurfaceBuffer, SurfaceError};
pub use text::{
    DecorationRect, EngineMeasure, FallbackScript, FontPolicy, GlyphAtlas, MeasureStyle, TextDraw,
    TextEngine, boost_for_dark_ink,
};

/// Bundled Inter font bytes (SIL OFL 1.1; see `assets/Inter-OFL.txt` in this
/// crate), available with the `bundled-font` feature. Registering it makes
/// text shaping/rendering identical on every machine and OS.
#[cfg(feature = "bundled-font")]
pub const BUNDLED_SANS: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");
/// Bundled Inter Medium (SIL OFL 1.1, same license file as Regular):
/// a narrower Latin-subset face built from the Inter 3.19 desktop
/// OTF (see `docs/TYPOGRAPHY.md` for ranges, provenance and the web
/// size budget), so weight 500 shapes with a real face instead of
/// a dilated Regular (fix-batch P1/A2).
#[cfg(feature = "bundled-font")]
pub const BUNDLED_SANS_MEDIUM: &[u8] = include_bytes!("../assets/Inter-Medium.otf");
/// Bundled Inter SemiBold (SIL OFL 1.1): same subset provenance as
/// [`BUNDLED_SANS_MEDIUM`]; weight 600 shapes with its real face
/// instead of resolving to Bold 700.
#[cfg(feature = "bundled-font")]
pub const BUNDLED_SANS_SEMIBOLD: &[u8] = include_bytes!("../assets/Inter-SemiBold.otf");
/// Bundled Inter Bold (SIL OFL 1.1, same license file as Regular):
/// a Latin-subset face built from the Inter 3.19 desktop OTF (see
/// `docs/TYPOGRAPHY.md` for the subset ranges and command), so
/// bundled builds shape real bold instead of synthesizing it.
#[cfg(feature = "bundled-font")]
pub const BUNDLED_SANS_BOLD: &[u8] = include_bytes!("../assets/Inter-Bold.otf");
/// Bundled Inter Italic (SIL OFL 1.1): same subset provenance as
/// [`BUNDLED_SANS_BOLD`]; bundled italic runs use the real face.
#[cfg(feature = "bundled-font")]
pub const BUNDLED_SANS_ITALIC: &[u8] = include_bytes!("../assets/Inter-Italic.otf");
/// Embedded IBM Plex Mono (OFL, see `assets/IBMPlexMono-OFL.txt`), registered
/// as the monospace generic so code renders identically on every OS.
pub const BUNDLED_MONO: &[u8] = include_bytes!("../assets/IBMPlexMono-Regular.ttf");

/// Desktop-only monochrome emoji fallback: Noto Emoji subset (OFL, byte-identical to web `emoji.ttf`).
/// Host colour emoji rasterizes blank in the CPU atlas; never compiled into wasm (P2).
#[cfg(all(feature = "bundled-font", not(target_arch = "wasm32")))]
pub const FALLBACK_EMOJI: &[u8] = include_bytes!("../assets/NotoEmoji-Regular-subset.ttf");

/// One clip-stack entry: (rect clip, innermost rounded box + radius,
/// parent rounded box + radius) in physical pixels (T37a).
type ClipEntry = ([u32; 4], [f32; 4], f32, [f32; 4], f32);

/// CPU rasterizer implementing [`Renderer`] over a pooled [`SurfaceBuffer`] and [`TextEngine`].
#[derive(Debug)]
pub struct CpuRenderer {
    surface: SurfaceBuffer,
    resources: RenderResources,
    /// Reused clip stack, so a frame never allocates one per render.
    clip_stack: Vec<ClipEntry>,
    /// Reused transform stack for the same reason.
    transform_stack: Vec<(Point, f32)>,
    /// Reused coalesced-dirty-region scratch for per-region repaints.
    dirty_scratch: Vec<Rect>,
    /// Bounded icon-mask cache (T37d).
    icon_cache: IconCache,
}

impl CpuRenderer {
    #[must_use]
    pub fn new(physical_width: u32, physical_height: u32) -> Self {
        Self {
            surface: SurfaceBuffer::new(physical_width, physical_height),
            resources: RenderResources::new(),
            clip_stack: Vec::new(),
            transform_stack: Vec::new(),
            dirty_scratch: Vec::new(),
            icon_cache: IconCache::default(),
        }
    }

    #[must_use]
    pub fn images(&self) -> &ImageStore {
        self.resources.images()
    }

    #[must_use]
    pub fn images_mut(&mut self) -> &mut ImageStore {
        self.resources.images_mut()
    }

    /// Uploads raw RGBA8 pixels into the renderer's texture store.
    pub fn insert_image_rgba(
        &mut self,
        width: u32,
        height: u32,
        pixels: impl Into<Arc<[u8]>>,
    ) -> Option<ImageId> {
        self.resources
            .images_mut()
            .insert_rgba(width, height, pixels)
    }

    /// Decodes a PNG byte slice and uploads it into the renderer's texture store.
    pub fn insert_image_png(&mut self, bytes: &[u8]) -> Result<ImageId, String> {
        let (width, height, rgba) = decode_png(bytes)?;
        self.resources
            .images_mut()
            .insert_rgba(width, height, rgba)
            .ok_or_else(|| "decoded PNG had invalid dimensions".to_owned())
    }

    /// Registers the bundled Inter stack + Plex Mono as the generics
    /// (idempotent; engines already do this under `bundled-font`).
    /// System/lazy fallback behind the bundled faces is NOT disabled:
    /// Latin resolves to Inter, other scripts fall through (P2).
    #[cfg(feature = "bundled-font")]
    pub fn use_bundled_font(&mut self) {
        register_bundled_fonts(self.resources.text_engine_mut());
    }

    /// Capacities of the reused clip and transform stacks.
    ///
    /// A frame that keeps repainting the same tree never grows these, which is
    /// how the perf budget proves the paint path allocates nothing.
    #[must_use]
    pub fn scratch_capacity(&self) -> (usize, usize) {
        (self.clip_stack.capacity(), self.transform_stack.capacity())
    }

    pub fn resize(&mut self, physical_width: u32, physical_height: u32) {
        self.surface.resize(physical_width, physical_height);
    }

    /// Zeroes the whole surface (mask scratchpads reuse one renderer).
    pub fn clear_surface(&mut self) {
        self.surface.pixels_mut().fill(0);
    }

    #[must_use]
    pub fn surface(&self) -> &SurfaceBuffer {
        &self.surface
    }

    #[must_use]
    pub fn text_engine(&self) -> &TextEngine {
        self.resources.text_engine()
    }

    #[must_use]
    pub fn text_engine_mut(&mut self) -> &mut TextEngine {
        self.resources.text_engine_mut()
    }

    /// Disjoint mutable access to both the text engine and image store.
    #[must_use]
    pub fn text_and_images_mut(&mut self) -> (&mut TextEngine, &mut ImageStore) {
        self.resources.text_and_images_mut()
    }

    /// Disjoint mutable access to the text engine, image store, and path store.
    #[must_use]
    pub fn render_resources_mut(&mut self) -> &mut RenderResources {
        &mut self.resources
    }

    #[must_use]
    pub fn resources(&self) -> &RenderResources {
        &self.resources
    }

    /// Takes the renderer's resources out (leaving fresh empty ones), so an
    /// embedding backend can share one store between two renderer faces.
    pub fn take_resources(&mut self) -> RenderResources {
        std::mem::take(&mut self.resources)
    }

    /// Replaces the renderer's resources with a previously taken bundle.
    pub fn install_resources(&mut self, resources: RenderResources) {
        self.resources = resources;
    }

    #[must_use]
    pub fn paths(&self) -> &PathStore {
        self.resources.paths()
    }

    #[must_use]
    pub fn paths_mut(&mut self) -> &mut PathStore {
        self.resources.paths_mut()
    }

    /// Uploads a vector path into the renderer's path store.
    pub fn insert_path(&mut self, data: PathData) -> Option<PathId> {
        self.resources.paths_mut().insert(data)
    }

    /// Removes a path from the store *and* evicts its cached masks at every
    /// scale, so a removed path cannot leak stale mask entries. Returns
    /// `true` when the path existed. (Previously the mask cache had an
    /// eviction method nobody called, and removed paths leaked entries.)
    pub fn remove_path(&mut self, id: PathId) -> bool {
        let existed = self.resources.paths_mut().remove(id).is_some();
        self.resources.path_masks_mut().remove_path(id);
        existed
    }

    /// Number of cached path masks (one per path and device scale).
    #[must_use]
    pub fn cached_path_masks(&self) -> usize {
        self.resources.cached_path_masks()
    }

    fn clear_region(&mut self, clip: [u32; 4], color: Color) {
        if color.is_opaque() {
            // A whole-window repaint is mostly this fill, so it writes rows.
            for y in clip[1]..clip[3] {
                self.surface.fill_run(clip[0], clip[2], y, color);
            }
            return;
        }
        for y in clip[1]..clip[3] {
            for x in clip[0]..clip[2] {
                self.surface.blend_pixel(x, y, color, 1.0);
            }
        }
    }
}

impl Renderer for CpuRenderer {
    type Error = Infallible;

    fn render(
        &mut self,
        paint: &PaintList<'_>,
        dirty: &DirtyRegions,
        clear_color: Color,
    ) -> Result<(), Self::Error> {
        let scale = paint.scale_factor();
        let full_clip = [0, 0, self.surface.width(), self.surface.height()];

        let full_box = [
            0.0_f32,
            0.0_f32,
            self.surface.width() as f32,
            self.surface.height() as f32,
        ];

        if dirty.is_empty() {
            // Manual harness paints pass no dirty regions: repaint all.
            self.repaint_region(paint, full_clip, clear_color, scale, full_box);
            return Ok(());
        }

        // Repaint each coalesced region separately: the clean gap between
        // two distant changes is neither cleared nor redrawn. Regions are
        // merged disjoint first, so translucent draws never blend twice.
        let mut regions = std::mem::take(&mut self.dirty_scratch);
        dirty.merged_into(&mut regions);
        for region in &regions {
            let clip = [
                ((region.x * scale).floor().max(0.0) as u32).min(full_clip[2]),
                ((region.y * scale).floor().max(0.0) as u32).min(full_clip[3]),
                ((region.right() * scale).ceil().max(0.0) as u32).min(full_clip[2]),
                ((region.bottom() * scale).ceil().max(0.0) as u32).min(full_clip[3]),
            ];
            if clip[0] < clip[2] && clip[1] < clip[3] {
                self.repaint_region(paint, clip, clear_color, scale, full_box);
            }
        }
        regions.clear();
        self.dirty_scratch = regions;
        Ok(())
    }
}

/// Registers the bundled sans + monospace faces on `engine` (idempotent:
/// re-registering the same faces just re-points the generics). The sans
/// generic carries Regular+Medium+SemiBold+Bold+Italic together so
/// parley resolves real faces per weight/style (fix-batch P1/A2);
/// the monospace generic stays Regular-only.
#[cfg(feature = "bundled-font")]
pub(crate) fn register_bundled_fonts(engine: &mut TextEngine) {
    engine.register_sans_font_datas(&[
        BUNDLED_SANS,
        BUNDLED_SANS_MEDIUM,
        BUNDLED_SANS_SEMIBOLD,
        BUNDLED_SANS_BOLD,
        BUNDLED_SANS_ITALIC,
    ]);
    engine.register_mono_font_data(BUNDLED_MONO.to_vec());
}

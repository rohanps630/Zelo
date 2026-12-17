//! Renderer-owned resources shared by every backend face: the text engine,
//! image store, path store, and path-mask cache.
//!
//! Extracting them from `CpuRenderer` lets the runtime own the seam: a
//! swappable renderer borrows the same resources instead of carrying its own
//! copies, so text shaping, textures, and path masks survive a backend swap.

use zelo_core::{ImageStore, PathStore};

use crate::path::PathMaskCache;
use crate::text::{FontPolicy, TextEngine};

/// All renderer-owned resource stores, in one swappable bundle.
#[derive(Debug)]
pub struct RenderResources {
    text: TextEngine,
    images: ImageStore,
    paths: PathStore,
    path_masks: PathMaskCache,
}

impl Default for RenderResources {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderResources {
    #[must_use]
    pub fn new() -> Self {
        Self::with_policy(FontPolicy::default())
    }

    /// Resources whose text engine uses `policy` (fix-batch P2;
    /// see `text::FontPolicy`).
    #[must_use]
    pub fn with_policy(policy: FontPolicy) -> Self {
        Self {
            text: TextEngine::with_policy(policy),
            images: ImageStore::new(),
            paths: PathStore::new(),
            path_masks: PathMaskCache::new(),
        }
    }

    #[must_use]
    pub fn text_engine(&self) -> &TextEngine {
        &self.text
    }

    #[must_use]
    pub fn text_engine_mut(&mut self) -> &mut TextEngine {
        &mut self.text
    }

    #[must_use]
    pub fn images(&self) -> &ImageStore {
        &self.images
    }

    #[must_use]
    pub fn images_mut(&mut self) -> &mut ImageStore {
        &mut self.images
    }

    #[must_use]
    pub fn paths(&self) -> &PathStore {
        &self.paths
    }

    #[must_use]
    pub fn paths_mut(&mut self) -> &mut PathStore {
        &mut self.paths
    }

    #[must_use]
    pub fn path_masks_mut(&mut self) -> &mut PathMaskCache {
        &mut self.path_masks
    }

    /// Number of cached path masks (one per path and device scale).
    #[must_use]
    pub fn cached_path_masks(&self) -> usize {
        self.path_masks.len()
    }

    /// Disjoint access to the path store and its mask cache (drawing reads one
    /// while rasterizing into the other).
    #[must_use]
    pub fn path_and_masks_mut(&mut self) -> (&PathStore, &mut PathMaskCache) {
        (&self.paths, &mut self.path_masks)
    }

    /// Disjoint mutable access to the text engine and image store.
    #[must_use]
    pub fn text_and_images_mut(&mut self) -> (&mut TextEngine, &mut ImageStore) {
        (&mut self.text, &mut self.images)
    }

    /// Disjoint mutable access to every store a frame touches.
    #[must_use]
    pub fn split_mut(&mut self) -> (&mut TextEngine, &mut ImageStore, &mut PathStore) {
        (&mut self.text, &mut self.images, &mut self.paths)
    }
}

impl crate::CpuRenderer {
    /// CPU renderer whose text engine uses `policy` (fix-batch P2).
    #[must_use]
    pub fn with_policy(physical_width: u32, physical_height: u32, policy: FontPolicy) -> Self {
        Self {
            surface: crate::SurfaceBuffer::new(physical_width, physical_height),
            resources: RenderResources::with_policy(policy),
            clip_stack: Vec::new(),
            transform_stack: Vec::new(),
            dirty_scratch: Vec::new(),
            icon_cache: crate::shapes::IconCache::default(),
        }
    }
}

/// A renderer the runtime can drive: the paint trait plus the resource and
/// surface access the frame loop needs. `CpuRenderer` is the default backend;
/// a GPU backend implements this instead of being hard-wired into `Runtime`.
pub trait RenderBackend: zelo_paint::Renderer<Error: std::fmt::Display> {
    fn new_surface(physical_width: u32, physical_height: u32) -> Self
    where
        Self: Sized;
    fn resources(&mut self) -> &mut RenderResources;
    fn surface(&self) -> &crate::SurfaceBuffer;
    /// Frees an uploaded path and its cached masks (T37c). Default: the
    /// backend keeps no path store (its caches are byte-bounded anyway).
    fn remove_path(&mut self, _id: zelo_core::PathId) -> bool {
        false
    }
    fn resize_surface(&mut self, physical_width: u32, physical_height: u32);
    /// Requested surface dims when clamped/failed (T37l), for reporting.
    fn surface_clamp_info(&self) -> Option<(u32, u32)> {
        self.surface().clamp_info()
    }
    /// Clip/transform scratch capacities, for allocation assertions.
    fn scratch_capacity(&self) -> (usize, usize) {
        (0, 0)
    }

    /// Registers the bundled deterministic font, where the backend has one
    /// (CPU backend with the `bundled-font` feature). Default: no-op.
    fn use_bundled_font(&mut self) {}

    /// Called on a frame that painted nothing (the idle fast path or an
    /// emission with no dirty nodes): the renderer keeps its last frame as
    /// the frame to present (P0-01). The GPU direct-present backend
    /// re-presents its retained target; the CPU surface already holds the
    /// last frame. Default: no-op.
    fn frame_unchanged(&mut self) {}

    /// True when the backend's presented surface was invalidated behind
    /// the runtime's back — a GPU device/presenter rebuild dropped the
    /// retained target — so the next frame must render in full instead of
    /// taking the idle fast path (P0-01). Default: `false` (the CPU
    /// surface is always current).
    fn surface_stale(&self) -> bool {
        false
    }
}

impl RenderBackend for crate::CpuRenderer {
    fn new_surface(physical_width: u32, physical_height: u32) -> Self {
        Self::new(physical_width, physical_height)
    }

    fn resources(&mut self) -> &mut RenderResources {
        self.render_resources_mut()
    }

    fn surface(&self) -> &crate::SurfaceBuffer {
        Self::surface(self)
    }

    fn resize_surface(&mut self, physical_width: u32, physical_height: u32) {
        Self::resize(self, physical_width, physical_height)
    }

    fn remove_path(&mut self, id: zelo_core::PathId) -> bool {
        Self::remove_path(self, id)
    }

    fn scratch_capacity(&self) -> (usize, usize) {
        Self::scratch_capacity(self)
    }

    fn use_bundled_font(&mut self) {
        #[cfg(feature = "bundled-font")]
        Self::use_bundled_font(self);
    }
}

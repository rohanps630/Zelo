//! Vector path handles and the renderer-owned path store.
//!
//! A `Node` carries only a lightweight [`PathId`], mirroring images:
//! rebuilding a view never copies segment lists, and each renderer uploads
//! (or rasterizes) the path once behind the cached-mask contract, so the CPU
//! and a future GPU backend agree pixel-for-pixel.

use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use crate::geometry::{Color, Point};

/// One segment of a [`PathData`] outline, in local (node-origin) coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PathSegment {
    MoveTo(Point),
    LineTo(Point),
    /// Quadratic bezier: control point, then end point.
    QuadTo(Point, Point),
    /// Cubic bezier: two control points, then end point.
    CubicTo(Point, Point, Point),
    Close,
}

/// How a path is painted: filled, or stroked with a width in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PathStyle {
    Fill(Color),
    Stroke { color: Color, width: f32 },
}

impl PathStyle {
    #[must_use]
    pub const fn color(self) -> Color {
        match self {
            Self::Fill(color) | Self::Stroke { color, .. } => color,
        }
    }
}

/// A segment outline plus the style it paints with.
#[derive(Debug, Clone, PartialEq)]
pub struct PathData {
    pub segments: Vec<PathSegment>,
    pub style: PathStyle,
}

impl PathData {
    #[must_use]
    pub fn new(segments: Vec<PathSegment>, style: PathStyle) -> Self {
        Self { segments, style }
    }

    /// A filled polygon through `points` (closed automatically).
    #[must_use]
    pub fn polygon(points: Vec<Point>, color: Color) -> Self {
        let mut segments = Vec::with_capacity(points.len() + 1);
        for (index, point) in points.into_iter().enumerate() {
            segments.push(if index == 0 {
                PathSegment::MoveTo(point)
            } else {
                PathSegment::LineTo(point)
            });
        }
        segments.push(PathSegment::Close);
        Self::new(segments, PathStyle::Fill(color))
    }
}

/// Opaque handle referencing an uploaded path inside [`PathStore`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PathId(u64);

impl PathId {
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

/// Renderer-owned store of uploaded paths, keyed by [`PathId`].
#[derive(Debug, Default)]
pub struct PathStore {
    paths: FxHashMap<PathId, PathData>,
    next: u64,
}

impl PathStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Stores `data` and returns its stable handle; empty outlines are refused.
    pub fn insert(&mut self, data: PathData) -> Option<PathId> {
        if data.segments.is_empty() {
            return None;
        }
        let id = PathId(self.next);
        self.next = self.next.saturating_add(1);
        self.paths.insert(id, data);
        Some(id)
    }

    #[must_use]
    pub fn get(&self, id: PathId) -> Option<&PathData> {
        self.paths.get(&id)
    }

    /// Removes and returns a stored path, freeing its slot.
    pub fn remove(&mut self, id: PathId) -> Option<PathData> {
        self.paths.remove(&id)
    }

    /// Number of stored paths.
    #[must_use]
    pub fn len(&self) -> usize {
        self.paths.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_issues_stable_ids_and_refuses_empty_paths() {
        let mut store = PathStore::new();
        assert!(store.is_empty());
        assert_eq!(
            store.insert(PathData::new(Vec::new(), PathStyle::Fill(Color::WHITE))),
            None
        );

        let triangle = PathData::polygon(
            vec![
                Point::new(0.0, 0.0),
                Point::new(4.0, 0.0),
                Point::new(2.0, 3.0),
            ],
            Color::WHITE,
        );
        let id = store.insert(triangle.clone());
        assert!(id.is_some());
        assert_eq!(store.len(), 1);
        assert_eq!(id.and_then(|id| store.get(id)), Some(&triangle));
        assert_eq!(PathStyle::Fill(Color::WHITE).color(), Color::WHITE);
    }
}

//! Path bound computation and segment shifting for mask rasterization.

use zelo_core::{PathData, PathSegment, Point};

pub(crate) fn path_bounds(data: &PathData) -> (Point, Point) {
    let mut min = Point::new(f32::INFINITY, f32::INFINITY);
    let mut max = Point::new(f32::NEG_INFINITY, f32::NEG_INFINITY);
    let mut visit = |p: Point| {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    };
    for segment in &data.segments {
        match *segment {
            PathSegment::MoveTo(p) | PathSegment::LineTo(p) => visit(p),
            PathSegment::QuadTo(c, p) => {
                visit(c);
                visit(p);
            }
            PathSegment::CubicTo(c1, c2, p) => {
                visit(c1);
                visit(c2);
                visit(p);
            }
            PathSegment::Close => {}
        }
    }
    if !min.x.is_finite() {
        return (Point::ZERO, Point::ZERO);
    }
    (min, max)
}

pub(crate) fn shifted_path(data: &PathData, delta: Point) -> PathData {
    let shift = |p: Point| Point::new(p.x + delta.x, p.y + delta.y);
    let segments = data
        .segments
        .iter()
        .map(|segment| match *segment {
            PathSegment::MoveTo(p) => PathSegment::MoveTo(shift(p)),
            PathSegment::LineTo(p) => PathSegment::LineTo(shift(p)),
            PathSegment::QuadTo(c, p) => PathSegment::QuadTo(shift(c), shift(p)),
            PathSegment::CubicTo(c1, c2, p) => PathSegment::CubicTo(shift(c1), shift(c2), shift(p)),
            PathSegment::Close => PathSegment::Close,
        })
        .collect();
    PathData::new(segments, data.style)
}

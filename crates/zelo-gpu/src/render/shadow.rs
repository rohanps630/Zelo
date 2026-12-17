//! Analytic shadow draw encoding (pure move from `render.rs`).

use crate::{
    Draw,
    encode::{DrawUniforms, rgba},
};
use zelo_core::{BoxShadow, Point, Rect};

/// Encodes one CPU-parity shadow draw. Outer shadows grow the box by spread
/// and project along the offset; inset shadows shrink it and use shader kind
/// 4, which inverts the rounded-box SDF inside the surface.
pub(super) fn push_box_shadow(
    draws: &mut Vec<Draw>,
    mut base: DrawUniforms,
    rect: Rect,
    radius: f32,
    shadow: BoxShadow,
    offset: Point,
    scale: f32,
) {
    let expanded = if shadow.inset {
        Rect::new(
            rect.x + offset.x + shadow.spread,
            rect.y + offset.y + shadow.spread,
            (rect.width - shadow.spread * 2.0).max(0.0),
            (rect.height - shadow.spread * 2.0).max(0.0),
        )
    } else {
        Rect::new(
            rect.x + offset.x + shadow.offset_x - shadow.spread,
            rect.y + offset.y + shadow.offset_y - shadow.spread,
            rect.width + shadow.spread * 2.0,
            rect.height + shadow.spread * 2.0,
        )
    };
    base.rect = [
        expanded.x * scale,
        expanded.y * scale,
        expanded.width * scale,
        expanded.height * scale,
    ];
    // Outer spread grows the box, inset spread shrinks it; both clamp at 0.
    let sign = if shadow.inset { -1.0 } else { 1.0 };
    base.radius = (radius * scale + sign * shadow.spread * scale).max(0.0);
    base.kind = if shadow.inset { 4.0 } else { 2.0 };
    base.angle = shadow.blur * scale;
    base.fill = rgba(shadow.color);
    // Geometry quad covers the blur falloff beyond the SDF rect.
    let blur_px = (shadow.blur * scale).max(0.5);
    base.quad = [
        base.rect[0] - blur_px,
        base.rect[1] - blur_px,
        base.rect[2] + blur_px * 2.0,
        base.rect[3] + blur_px * 2.0,
    ];
    draws.push(Draw::Shaded(base));
}

//! Focused-field geometry for the measured text-edit path
//! (extracted from `cx.rs` for the LOC ratchet).

use zelo_core::{FontFamily, FontStyle, FontWeight, Point, TextHitRequest, TextHitTest};

use super::Cx;

/// Laid-out geometry and font of the focused text field, read from
/// the arena node so [`Cx::edit_text`] can supply the kit's measured
/// path (T27d/T35b): inner content width plus the run's font inputs.
#[derive(Debug, Clone, Copy)]
pub(super) struct FieldGeometry {
    pub(super) wrap_width: f32,
    pub(super) font_size: f32,
    pub(super) weight: FontWeight,
    pub(super) family: FontFamily,
    pub(super) font_style: FontStyle,
}

impl Cx<'_> {
    /// Geometry/font of the focused node, if the arena has one laid
    /// out. `wrap_width` is the inner content width (bounds minus
    /// horizontal padding; views encode horizontal scroll into that
    /// padding symmetrically, so the sum stays the well width).
    pub(super) fn focused_field_geometry(&self) -> Option<FieldGeometry> {
        let focused = self.arena.focused()?;
        let node = self.arena.get(focused)?;
        Some(FieldGeometry {
            wrap_width: (node.bounds.width - node.layout.padding.horizontal()).max(0.0),
            font_size: node.font_size,
            weight: node.font_weight,
            family: node.font_family,
            font_style: node.font_style,
        })
    }

    /// Prefix-width measure over the runtime's text engine (T27d):
    /// shaped widths via [`TextHitTest::text_width`], falling back to
    /// the kit's 0.55em approximation when no engine is attached.
    /// Takes the engine slot directly (not `&mut self`) so the
    /// clipboard adapter can borrow its own field alongside.
    pub(super) fn field_measure<'e, 'i>(
        engine: &'e mut Option<&'i mut (dyn TextHitTest + 'i)>,
        geometry: FieldGeometry,
        scale_factor: f32,
    ) -> impl FnMut(&str) -> f32 + 'e {
        move |prefix: &str| {
            let measured = engine.as_mut().and_then(|engine| {
                let request =
                    TextHitRequest::new(prefix, geometry.font_size, Point::ZERO, Point::ZERO)
                        .weight(geometry.weight)
                        .family(geometry.family)
                        .font_style(geometry.font_style)
                        .dpr(scale_factor);
                engine.text_width(&request)
            });
            measured.unwrap_or_else(|| prefix.chars().count() as f32 * geometry.font_size * 0.55)
        }
    }
}

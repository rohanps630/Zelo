//! Node reuse diffing: which dirty flags a rebuilt node earns.

use super::*;

impl Node {
    /// Construction site of the element that planned this node (`file:line:col`),
    /// in debug builds (D10); always `None` in release builds, which carry no
    /// location field. Diagnostics and `zelo inspect` read it from here.
    #[must_use]
    pub fn source(&self) -> Option<&'static std::panic::Location<'static>> {
        #[cfg(debug_assertions)]
        let location = self
            .extras
            .as_deref()
            .and_then(|extras| extras.source_location);
        #[cfg(not(debug_assertions))]
        let location = None;
        location
    }

    /// Stamps the construction site (debug builds; pair of [`Node::source`]).
    #[cfg(debug_assertions)]
    pub fn set_source_location(
        &mut self,
        location: Option<&'static std::panic::Location<'static>>,
    ) {
        self.extras_mut().source_location = location;
    }

    /// Typed message this node delivers on activation (`El::on_press`), if any.
    #[must_use]
    pub fn message(&self) -> Option<&crate::ElMessage> {
        self.extras
            .as_deref()
            .and_then(|extras| extras.message.as_ref())
    }

    /// Sets the activation message carried by this node.
    pub fn set_message(&mut self, message: Option<crate::ElMessage>) {
        self.extras_mut().message = message;
    }

    /// Text-edit instance painted by this node, if any (D3 routing).
    #[must_use]
    pub fn field_id(&self) -> Option<crate::FieldId> {
        self.extras.as_deref().and_then(|extras| extras.field_id)
    }

    /// Sets the text-edit instance painted by this node.
    pub fn set_field_id(&mut self, id: Option<crate::FieldId>) {
        self.extras_mut().field_id = id;
    }

    /// Anchored-overlay declaration of this node, if any (ADR 0010).
    #[must_use]
    pub fn anchor(&self) -> Option<&Anchored> {
        self.extras
            .as_deref()
            .and_then(|extras| extras.anchor.as_ref())
    }

    /// Sets or clears the anchored-overlay declaration of this node.
    pub fn set_anchor(&mut self, anchor: Option<Anchored>) {
        self.extras_mut().anchor = anchor;
    }

    fn extras_mut(&mut self) -> &mut NodeExtras {
        self.extras
            .get_or_insert_with(|| Box::new(NodeExtras::default()))
    }

    /// Folds a rebuilt node into this live one, returning the dirt to schedule.
    ///
    /// `bounds`, `prev_bounds`, the key, and the children are preserved, so
    /// only properties that actually changed are
    /// dirtied: a hover restyle marks `PAINT` alone and never reflows the frame,
    /// while a layout, text, or visibility change marks `LAYOUT | PAINT`.
    pub fn reuse(&mut self, next: Self) -> DirtyFlags {
        let layout_changed = self.layout_differs(&next);
        let paint_changed = self.paint_differs(&next);
        // Offset/opacity move pixels without touching geometry, so they dirty
        // `TRANSFORM` alone — never layout, never a full paint.
        let transform_changed =
            self.offset != next.offset || self.opacity != next.opacity.clamp(0.0, 1.0);
        // The live node keeps its place in the tree: `reconcile_children`
        // re-parents and reorders it, never the plan, which has no parent yet.
        let parent = self.parent;
        let (bounds, prev_bounds, prev_offset) = (self.bounds, self.prev_bounds, self.prev_offset);
        // The committed shadow layers are the last frame's, not the plan's
        // (P1-02): a rebuild between frames must not erase them.
        let (prev_shadow, prev_shadow_secondary) = (self.prev_shadow, self.prev_shadow_secondary);
        // Previous overflow and interaction styles are the last frame's too
        // (F09): a rebuilt node must not erase the old clip/ring extent.
        let (prev_overflow, prev_interaction_styles) =
            (self.prev_overflow, self.prev_interaction_styles.take());
        let text_size = self.text_size;
        let key = self.key;
        let focused = self.focused;
        // Pending dirt from this frame is kept: `mark_dirty` adds the new flags.
        let dirty = self.dirty;
        let children = std::mem::take(&mut self.children);
        *self = next;
        self.parent = parent;
        (self.bounds, self.prev_bounds, self.prev_offset) = (bounds, prev_bounds, prev_offset);
        self.prev_shadow = prev_shadow;
        self.prev_shadow_secondary = prev_shadow_secondary;
        self.prev_overflow = prev_overflow;
        self.prev_interaction_styles = prev_interaction_styles;
        self.opacity = self.opacity.clamp(0.0, 1.0);
        self.text_size = text_size;
        self.key = key;
        // A control that just became disabled drops focus instead of keeping it.
        self.focused = focused && !self.disabled;
        self.dirty = dirty;
        self.children = children;
        let mut flags = DirtyFlags::NONE;
        if layout_changed {
            flags.insert(DirtyFlags::LAYOUT);
        }
        if paint_changed || layout_changed {
            flags.insert(DirtyFlags::PAINT);
        }
        if transform_changed {
            flags.insert(DirtyFlags::TRANSFORM);
        }
        flags
    }

    /// True when the rebuild would change geometry, text shaping, or visibility.
    pub(crate) fn layout_differs(&self, next: &Self) -> bool {
        // Every input of the text-measure function (text, size, weight,
        // family, spans, wrap) plus the box style must appear here, or a
        // change is misclassified PAINT-only and keeps stale geometry.
        // `LayoutStyle` derives `PartialEq` and carries `text_direction`
        // (B04), so the extra field-wise comparison was redundant.
        self.layout != next.layout
            || self.text != next.text
            || self.visible != next.visible
            || self.font_size != next.font_size
            || self.font_weight != next.font_weight
            || self.font_family != next.font_family
            || self.font_style != next.font_style
            || self.text_spans != next.text_spans
            || self.wrap != next.wrap
            || self.line_height != next.line_height
            || self.letter_spacing != next.letter_spacing
            // Tabular figures change the measured advance of every digit
            // (P1-01): a `PAINT`-only classification kept stale geometry.
            || self.tabular_nums != next.tabular_nums
            // An anchor declaration change reflows beside the anchor and
            // must refresh the retained anchor index (P2-07).
            || self.anchor() != next.anchor()
            || self.text_overflow != next.text_overflow
    }

    /// True when the rebuild would change what this node paints or announces.
    fn paint_differs(&self, next: &Self) -> bool {
        self.bg_color != next.bg_color
            || self.fg_color != next.fg_color
            || self.border_width != next.border_width
            || self.border_color != next.border_color
            || self.radius != next.radius
            || self.shadow != next.shadow
            // Second shadow layer and per-side borders both paint
            // (P1-01): neither reached the change detection before.
            || self.shadow_secondary != next.shadow_secondary
            || self.border_sides != next.border_sides
            || self.icon != next.icon
            || self.gradient != next.gradient
            || self.path != next.path
            || self.image != next.image
            || self.image_fit != next.image_fit
            || self.selection != next.selection
            || self.selection_color != next.selection_color
            || self.caret_color != next.caret_color
            || self.label != next.label
            || self.role != next.role
            || self.focusable != next.focusable
            || self.disabled != next.disabled
            || self.checked != next.checked
            || self.numeric != next.numeric
            || self.expanded != next.expanded
            || self.level != next.level
            || self.invalid != next.invalid
            || self.required != next.required
            || self.description != next.description
            || self.live != next.live
            || self.interaction_styles != next.interaction_styles
            || self.paint_focus_ring != next.paint_focus_ring
            || self.pointer_events != next.pointer_events
            || self.text_align != next.text_align
            || self.center_vertical != next.center_vertical
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caret_or_selection_colour_only_change_is_paint() {
        let red = crate::geometry::Color::rgb(255, 0, 0);
        let blue = crate::geometry::Color::rgb(0, 0, 255);

        let mut node = Node::default();
        let mut next = node.clone();
        next.caret_color = Some(red);
        assert_eq!(
            node.reuse(next),
            DirtyFlags::PAINT,
            "a caret colour change must repaint (paint-only, no layout)"
        );

        let mut node = Node::default();
        let mut next = node.clone();
        next.selection_color = Some(blue);
        assert_eq!(
            node.reuse(next),
            DirtyFlags::PAINT,
            "a selection colour change must repaint (paint-only, no layout)"
        );

        let mut node = Node::default();
        assert_eq!(
            node.reuse(node.clone()),
            DirtyFlags::NONE,
            "an unchanged node dirties nothing"
        );
    }
}

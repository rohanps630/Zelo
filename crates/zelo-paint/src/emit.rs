//! Post-layout arena walk: dirty-region recording and `PaintIR` emission.

use zelo_core::{Arena, Color, DirtyFlags, NodeId, Overflow, Point, Rect, Size};

use super::{DirtyRegions, PaintList, TextRunSpec};

mod helpers;
mod hidden;
mod surface;

use helpers::{dirty_bounds, focus_ring_of, focus_ring_radius};
use hidden::dirty_hidden_subtree;

/// Walks the post-layout `Arena` read-only, recording dirty regions and emitting `PaintIR`.
pub fn emit_arena(
    arena: &Arena,
    root: NodeId,
    paint: &mut PaintList<'_>,
    dirty: &mut DirtyRegions,
) {
    emit_arena_with_interaction(arena, root, paint, dirty, None, None);
}

/// Like [`emit_arena`], with the runtime's current hover/press targets so
/// declarative [`InteractionStyles`](zelo_core::InteractionStyles) resolve
/// per node at emission. Focus comes from the arena itself.
pub fn emit_arena_with_interaction(
    arena: &Arena,
    root: NodeId,
    paint: &mut PaintList<'_>,
    dirty: &mut DirtyRegions,
    hovered: Option<NodeId>,
    pressed: Option<NodeId>,
) {
    emit_arena_with_caret(arena, root, paint, dirty, hovered, pressed, true);
}

/// Like [`emit_arena_with_interaction`], plus the caret-blink phase
/// (Phase 7/J8): while `caret_visible` is false, collapsed selections
/// (carets) paint with a transparent caret colour — selection ranges
/// still highlight. The runtime owns the ~0.53 s toggle.
#[allow(clippy::too_many_arguments)]
pub fn emit_arena_with_caret(
    arena: &Arena,
    root: NodeId,
    paint: &mut PaintList<'_>,
    dirty: &mut DirtyRegions,
    hovered: Option<NodeId>,
    pressed: Option<NodeId>,
    caret_visible: bool,
) {
    let focused = arena.focused();
    emit_tree(
        arena,
        paint,
        dirty,
        EmitFrame {
            id: root,
            clip: None,
            accum: Point::ZERO,
            caret_visible,
            interaction: InteractionIds {
                hovered,
                pressed,
                focused,
            },
            inherited: InheritedInteraction::default(),
            entered: false,
            total: Point::ZERO,
            clipped: false,
            transformed: false,
            child_clip: None,
            child_inherited: InheritedInteraction::default(),
            next_child: 0,
            prev_accum: Point::ZERO,
            prev_clip: None,
            prev_child_clip: None,
        },
    );
}

/// Effective `(bg, fg, border_width, border_color)` for one node under the
/// current interaction state. Fills resolve active > hover > focus > base;
/// borders resolve focus > active > hover, so a focused control under the
/// pointer (or a press) keeps its focus colour instead of the hover grey
/// (B3). Disabled nodes never override.
fn resolve_paint(
    node: &zelo_core::Node,
    hovered: bool,
    pressed: bool,
    focused: bool,
) -> (Option<Color>, Option<Color>, f32, Color) {
    let base = (
        node.bg_color,
        node.fg_color,
        node.border_width,
        node.border_color,
    );
    if node.disabled {
        return base;
    }
    let Some(styles) = node.interaction_styles.as_deref() else {
        return base;
    };
    let pick = |active: Option<Color>, hover: Option<Color>, focus: Option<Color>| {
        if pressed && let Some(color) = active {
            return Some(color);
        }
        if hovered && let Some(color) = hover {
            return Some(color);
        }
        if focused && let Some(color) = focus {
            return Some(color);
        }
        None
    };
    // Borders are focus-first (B3): the ring colour wins over hover/active
    // border colours whenever the control is focused, per property.
    let pick_border_width = |active: Option<f32>, hover: Option<f32>, focus: Option<f32>| {
        if focused && let Some(w) = focus {
            return Some(w);
        }
        if pressed && let Some(w) = active {
            return Some(w);
        }
        if hovered && let Some(w) = hover {
            return Some(w);
        }
        None
    };
    let pick_border_color = |active: Option<Color>, hover: Option<Color>, focus: Option<Color>| {
        if focused && let Some(color) = focus {
            return Some(color);
        }
        if pressed && let Some(color) = active {
            return Some(color);
        }
        if hovered && let Some(color) = hover {
            return Some(color);
        }
        None
    };
    (
        pick(styles.active_bg, styles.hover_bg, styles.focus_bg).or(base.0),
        pick(styles.active_fg, styles.hover_fg, styles.focus_fg).or(base.1),
        pick_border_width(
            styles.active_border_width,
            styles.hover_border_width,
            styles.focus_border_width,
        )
        .unwrap_or(base.2),
        pick_border_color(
            styles.active_border_color,
            styles.hover_border_color,
            styles.focus_border_color,
        )
        .unwrap_or(base.3),
    )
}

/// Emits one node and its subtree, with the screen-space ancestor clip and the
/// accumulated ancestor transform that bound its pixels.
/// The interaction targets emission resolves declarative styles against.
#[derive(Debug, Clone, Copy)]
struct InteractionIds {
    hovered: Option<NodeId>,
    pressed: Option<NodeId>,
    focused: Option<NodeId>,
}

/// Interaction state inherited from an interactive ancestor: a control's
/// parts (a checkbox's box, a slider's thumb) resolve their declarative
/// styles against the control they belong to, even though only the control
/// itself is the hover/press/focus target. Inheritance stops at a nested
/// interactive boundary, whose parts belong to that control instead.
#[derive(Debug, Clone, Copy, Default)]
struct InheritedInteraction {
    hovered: bool,
    pressed: bool,
    focused: bool,
}

/// Whether `node` is a control boundary for inheritance (mirrors the
/// hit-test's notion of interactive).
fn is_interactive_boundary(node: &zelo_core::Node) -> bool {
    !node.disabled
        && (node.focusable
            || node.role.is_control()
            || node.role == zelo_core::SemanticRole::Dialog)
}

/// What a node hands its children, per channel: the effective state flows
/// down through plain parts, and through the target itself, but a different
/// nested control starts clean.
fn pass_down(effective: bool, is_target: bool, boundary: bool) -> bool {
    effective && (is_target || !boundary)
}

/// One in-flight emission frame (explicit stack, so deep trees never
/// overflow the call stack — T10c). `entered` runs the node's own paint
/// once; children then emit in order; `clipped`/`transformed` record the
/// matching pops owed on exit.
struct EmitFrame {
    id: NodeId,
    clip: Option<Rect>,
    accum: Point,
    /// Caret-blink phase for the whole tree (Phase 7/J8).
    caret_visible: bool,
    interaction: InteractionIds,
    inherited: InheritedInteraction,
    entered: bool,
    total: Point,
    clipped: bool,
    transformed: bool,
    child_clip: Option<Rect>,
    child_inherited: InheritedInteraction,
    next_child: usize,
    /// Accumulated `prev_offset`s of the ancestors above this node, and
    /// the previous-frame ancestor clip: the hidden-subtree path needs
    /// where the subtree *was* painted, which the current offsets and
    /// clip cannot reconstruct once an ancestor moved this frame.
    prev_accum: Point,
    prev_clip: Option<Rect>,
    prev_child_clip: Option<Rect>,
}

fn emit_tree(
    arena: &Arena,
    paint: &mut PaintList<'_>,
    dirty: &mut DirtyRegions,
    initial: EmitFrame,
) {
    let mut stack = vec![initial];
    while !stack.is_empty() {
        let top = stack.len() - 1;
        let id = stack[top].id;
        let Some(node) = arena.get(id) else {
            stack.pop();
            continue;
        };
        if !stack[top].entered {
            stack[top].entered = true;
            if !node.visible {
                // The subtree emits no paint now, but the pixels it
                // painted in the last frame are still on screen —
                // including descendants' extents (a child's shadow, a
                // focus ring) past this node's own previous bounds.
                // Dirty the whole subtree's previous pixels; after
                // paint commits their `prev_bounds` are empty, so a
                // still-hidden subtree does not re-dirty every frame.
                dirty_hidden_subtree(
                    arena,
                    id,
                    stack[top].prev_accum,
                    stack[top].prev_clip,
                    dirty,
                );
                stack.pop();
                continue;
            }

            // A node repaints when its own pixels changed (`PAINT`,
            // `TRANSFORM`) or when layout moved it. A `LAYOUT`-only flag
            // is the ancestor bubble of a child's reflow: the ancestor's
            // pixels did not change, and every descendant that moved
            // records its own region, so repainting the whole ancestor
            // here would turn a one-row scroll into a full-window repaint.
            let total = stack[top].accum + node.offset;
            stack[top].total = total;
            let opacity = node.opacity.clamp(0.0, 1.0);
            let transformed = node.offset != Point::ZERO || opacity != 1.0;
            stack[top].transformed = transformed;
            let visual = node.dirty.contains(DirtyFlags::PAINT)
                || node.dirty.contains(DirtyFlags::TRANSFORM);
            if visual
                || node.prev_bounds != node.bounds
                || node.prev_offset != node.offset
                || stack[top].prev_accum != stack[top].accum
            {
                // Both the previous and the current screen positions
                // repaint: a moved transform (ours or an ancestor's)
                // leaves its old pixels behind exactly like a layout move.
                // Clipping differs per frame, so record each rect with its
                // own clip and never union an empty (zero) rect in.
                let reach = focus_ring_of(node).map_or(0.0, |(reach, _, _)| reach);
                let previous = node
                    .prev_bounds
                    .translated(stack[top].prev_accum + node.prev_offset);
                let current = node.bounds.translated(total);
                if !previous.is_empty() {
                    dirty_bounds(previous, node.shadow, reach, stack[top].prev_clip, dirty);
                }
                if !current.is_empty() {
                    dirty_bounds(current, node.shadow, reach, stack[top].clip, dirty);
                }
            }

            // Transform-only motion: the subtree paints in local
            // coordinates inside a pushed transform, so the renderer moves
            // it without any layout having run.
            if transformed {
                paint.push_transform(node.offset, opacity);
            }

            // Elevation paints behind the surface and outside its own
            // clip, so a clipped card still casts its shadow onto the
            // canvas below it.
            if !node.bounds.is_empty() {
                surface::push_outer_shadows(paint, node);
            }

            // Effective state: this node is the target, or it is a part
            // of the target control (state inherited down through
            // non-interactive parts).
            let interaction = stack[top].interaction;
            let own_hovered = interaction.hovered == Some(id);
            let own_pressed = interaction.pressed == Some(id);
            let own_focused = interaction.focused == Some(id);
            // A nested control boundary starts clean: it only ever
            // resolves its own target state, never an ancestor's.
            let boundary = is_interactive_boundary(node);
            let hovered = own_hovered || (stack[top].inherited.hovered && !boundary);
            let pressed = own_pressed || (stack[top].inherited.pressed && !boundary);
            let focused = own_focused || (stack[top].inherited.focused && !boundary);
            let (bg, fg, border_width, border_color) =
                resolve_paint(node, hovered, pressed, focused);

            // Outer focus ring (Phase 3): a stroked rounded rect past the
            // bounds, pushed *before* this node's own clip so `overflow`
            // on the control itself cannot clip its ring — ancestor clips
            // (scroll viewports, panels) still apply, consistently. A
            // styled specimen (`paint_focus_ring`) paints it without
            // holding arena focus; several specimens can coexist.
            if !node.disabled
                && !node.bounds.is_empty()
                && (focused || node.paint_focus_ring)
                && let Some((reach, width, color)) = focus_ring_of(node)
            {
                let ring_rect = Rect::new(
                    node.bounds.x - reach,
                    node.bounds.y - reach,
                    node.bounds.width + reach * 2.0,
                    node.bounds.height + reach * 2.0,
                );
                paint.push_rounded_rect(
                    ring_rect,
                    focus_ring_radius(node.radius, node.bounds, reach),
                    Color::TRANSPARENT,
                    width,
                    color,
                );
            }

            // Scrolling and hidden containers clip their content to
            // their own bounds.
            let clipped = !node.bounds.is_empty()
                && matches!(
                    node.layout.overflow,
                    Overflow::Hidden | Overflow::Clip | Overflow::Scroll
                );
            stack[top].clipped = clipped;
            if clipped {
                paint.push_clip(node.bounds, node.radius);
            }
            let has_fill = bg.is_some_and(|c| c.a > 0);
            let has_border = border_width > 0.0 && border_color.a > 0;
            let gradient = node.gradient.as_ref().filter(|g| g.is_visible());
            if !node.bounds.is_empty() {
                if let Some(gradient) = gradient {
                    paint.push_linear_gradient(node.bounds, node.radius, gradient);
                    if has_border {
                        paint.push_rounded_rect(
                            node.bounds,
                            node.radius,
                            Color::TRANSPARENT,
                            border_width,
                            border_color,
                        );
                    }
                } else if has_fill || has_border {
                    paint.push_rounded_rect(
                        node.bounds,
                        node.radius,
                        bg.unwrap_or(Color::TRANSPARENT),
                        border_width,
                        border_color,
                    );
                }
            }

            // Inset highlights and per-side hairlines sit on top of the
            // fill; the rounded clip above keeps both inside its corners.
            if !node.bounds.is_empty() {
                surface::push_inset_shadows(paint, node);
                surface::push_border_sides(paint, node, border_color);
            }

            if !node.bounds.is_empty()
                && let Some(path) = node.path
            {
                paint.push_path(Point::new(node.bounds.x, node.bounds.y), path);
            }

            if !node.bounds.is_empty()
                && let Some(image) = node.image
            {
                paint.push_image(node.bounds, node.radius, image, node.image_fit);
            }

            if !node.bounds.is_empty()
                && let Some(kind) = node.icon
            {
                let color = fg.unwrap_or(Color::WHITE);
                paint.push_icon(node.bounds, kind, color);
            }

            if let Some(ref text) = node.text {
                let color = fg.unwrap_or(Color::WHITE);
                let padding = node.layout.padding;
                let origin = Point::new(node.bounds.x + padding.left, node.bounds.y + padding.top);
                let inner_w = (node.bounds.width - padding.horizontal()).max(0.0);
                let inner_h = (node.bounds.height - padding.vertical()).max(0.0);
                // A collapsed selection is a caret: it paints only while
                // this node (or its control) holds focus, so declarative
                // text fields can set the caret unconditionally and let
                // focus gate it. Real ranges (highlights) paint regardless.
                let selection = node
                    .selection
                    .filter(|(start, end)| start != end || focused);
                let mut spec = TextRunSpec::new(origin, text, node.font_size, color)
                    .weight(node.font_weight)
                    .family(node.font_family)
                    .frame(Size::new(inner_w, inner_h))
                    .wrap(node.wrap)
                    .align(node.text_align)
                    .center_vertical(node.center_vertical)
                    .selection(selection)
                    .spans(&node.text_spans);
                spec.font_style = node.font_style;
                spec.tabular_nums = node.tabular_nums;
                spec.line_height = node.line_height;
                spec.letter_spacing = node.letter_spacing;
                spec.text_overflow = node.text_overflow;
                spec.selection_color = node.selection_color;
                spec.caret_color = if stack[top].caret_visible {
                    node.caret_color
                } else {
                    Some(Color::TRANSPARENT)
                };
                paint.push_text_run(spec);
            }

            stack[top].child_clip = if clipped {
                // `clip` is screen-space; this node's own clip joins it
                // translated by the accumulated transform, matching the
                // pushed clip command.
                let screen_bounds = node.bounds.translated(total);
                Some(match stack[top].clip {
                    Some(clip) => clip.intersect(screen_bounds),
                    None => screen_bounds,
                })
            } else {
                stack[top].clip
            };
            // The previous-frame counterpart of `child_clip`, from this
            // node's previous bounds and offsets, for hidden subtrees.
            stack[top].prev_child_clip = if matches!(
                node.layout.overflow,
                Overflow::Hidden | Overflow::Clip | Overflow::Scroll
            ) && !node.prev_bounds.is_empty()
            {
                let screen_bounds = node
                    .prev_bounds
                    .translated(stack[top].prev_accum + node.prev_offset);
                Some(match stack[top].prev_clip {
                    Some(clip) => clip.intersect(screen_bounds),
                    None => screen_bounds,
                })
            } else {
                stack[top].prev_clip
            };
            stack[top].child_inherited = InheritedInteraction {
                hovered: pass_down(hovered, own_hovered, boundary),
                pressed: pass_down(pressed, own_pressed, boundary),
                focused: pass_down(focused, own_focused, boundary),
            };
            stack[top].next_child = 0;
        }
        let child_count = node.children.len();
        if stack[top].next_child < child_count {
            let index = stack[top].next_child;
            stack[top].next_child += 1;
            let Some(&child_id) = node.children.get(index) else {
                continue;
            };
            stack.push(EmitFrame {
                id: child_id,
                clip: stack[top].child_clip,
                accum: stack[top].total,
                caret_visible: stack[top].caret_visible,
                interaction: stack[top].interaction,
                inherited: stack[top].child_inherited,
                entered: false,
                total: Point::ZERO,
                clipped: false,
                transformed: false,
                child_clip: None,
                child_inherited: InheritedInteraction::default(),
                next_child: 0,
                prev_accum: stack[top].prev_accum + node.prev_offset,
                prev_clip: stack[top].prev_child_clip,
                prev_child_clip: None,
            });
            continue;
        }
        let (clipped, transformed) = (stack[top].clipped, stack[top].transformed);
        stack.pop();
        if clipped {
            paint.pop_clip();
        }
        if transformed {
            paint.pop_transform();
        }
    }
}

/// Emits `PaintIR` and returns the coalesced dirty regions for this frame.
#[must_use]
pub fn emit_arena_regions(arena: &Arena, root: NodeId, paint: &mut PaintList<'_>) -> DirtyRegions {
    let mut dirty = DirtyRegions::new();
    emit_arena(arena, root, paint, &mut dirty);
    dirty.coalesce();
    dirty
}

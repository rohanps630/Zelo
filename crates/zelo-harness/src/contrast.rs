//! Per-state contrast checks (T31a): hover/press/focus foreground and
//! background pairings from `InteractionStyles`, judged with the same
//! WCAG thresholds as the base state.

use zelo_core::{Arena, Color, FontWeight, Node, NodeId};

use crate::{InvariantViolation, effective_background};

/// Composites `top` over the ancestor chain starting at `from` until
/// opaque; `None` when the backdrop stays unknowable.
fn over_ancestors(arena: &Arena, from: Option<NodeId>, top: Color) -> Option<Color> {
    let mut accumulated = top;
    if accumulated.is_opaque() {
        return Some(accumulated);
    }
    let mut current = from;
    let mut depth = 0usize;
    while let Some(id) = current {
        depth += 1;
        if depth > 64 {
            break;
        }
        let node = arena.get(id)?;
        if let Some(bg) = node.bg_color {
            accumulated = accumulated.over(bg);
            if accumulated.is_opaque() {
                return Some(accumulated);
            }
        }
        current = node.parent;
    }
    None
}

/// Checks each interaction-state colour pairing present on `node`
/// (hover, active/pressed, focus) against the same contrast floors as
/// the base state. Disabled has no style slot and is WCAG-exempt.
pub(crate) fn check_state_contrast(
    arena: &Arena,
    id: NodeId,
    node: &Node,
    found: &mut Vec<(InvariantViolation, NodeId)>,
) {
    let Some(styles) = node.interaction_styles.as_deref() else {
        return;
    };
    let large =
        node.font_size >= 18.0 || (node.font_size >= 14.0 && node.font_weight == FontWeight::Bold);
    let min_required = if large { 3.0 } else { 4.5 };
    let states = [
        (styles.hover_fg, styles.hover_bg),
        (styles.active_fg, styles.active_bg),
        (styles.focus_fg, styles.focus_bg),
    ];
    for (state_fg, state_bg) in states {
        if state_fg.is_none() && state_bg.is_none() {
            continue;
        }
        let Some(fg) = state_fg.or(node.fg_color) else {
            continue;
        };
        let bg = match state_bg {
            Some(bg) => over_ancestors(arena, node.parent, bg),
            None => effective_background(arena, Some(id)),
        };
        let Some(bg) = bg else {
            continue;
        };
        let ratio = fg.over(bg).contrast_ratio(bg);
        if ratio < min_required {
            found.push((
                InvariantViolation::LowContrast {
                    label: node.label.clone(),
                    ratio,
                    min_required,
                },
                id,
            ));
        }
    }
}

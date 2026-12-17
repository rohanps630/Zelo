//! Interaction-state paint resolution (pure move from `emit.rs`), with
//! optional paint-only colour transitions sampled at emission time.

use zelo_core::{Color, Node, NodeId};

use crate::{TransitionCache, transitions::Channel};

/// Effective `(bg, fg, border_width, border_color)` for one node under the
/// current interaction state. Fills resolve active > hover > focus > base;
/// borders resolve focus > active > hover, so a focused control under the
/// pointer (or a press) keeps its focus colour instead of the hover grey.
/// Disabled nodes never override.
pub(super) fn resolve_paint(
    node: &Node,
    id: NodeId,
    hovered: bool,
    pressed: bool,
    focused: bool,
    transitions: Option<&mut TransitionCache>,
    reduced: bool,
) -> (Option<Color>, Option<Color>, f32, Color) {
    let base = (
        node.bg_color,
        node.fg_color,
        node.border_width,
        node.border_color,
    );
    if node.disabled {
        return sample(base, id, transitions, reduced, focused);
    }
    let Some(styles) = node.interaction_styles.as_deref() else {
        return sample(base, id, transitions, reduced, focused);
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
    let resolved = (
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
    );
    sample(resolved, id, transitions, reduced, focused)
}

fn sample(
    (bg, fg, width, border): (Option<Color>, Option<Color>, f32, Color),
    id: NodeId,
    transitions: Option<&mut TransitionCache>,
    reduced: bool,
    focused: bool,
) -> (Option<Color>, Option<Color>, f32, Color) {
    // Focus indication (especially the crisp inset ring on rows) must be
    // immediate for keyboard users; only hover/press fills ease over 90ms.
    if focused {
        return (bg, fg, width, border);
    }
    let Some(transitions) = transitions else {
        return (bg, fg, width, border);
    };
    (
        bg.map(|c| transitions.sample(id, Channel::Bg, c, reduced)),
        fg.map(|c| transitions.sample(id, Channel::Fg, c, reduced)),
        width,
        transitions.sample(id, Channel::Border, border, reduced),
    )
}

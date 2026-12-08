//! Small helpers shared by the catalog shell, its reducer, and its pages.

use crate::app::Cx;

/// PNG bytes the image page decodes at startup, so the page renders a texture
/// that really went through the PNG decoder rather than a pre-baked gradient.
pub(super) const MARK_PNG: &[u8] = include_bytes!("assets/catalog-mark.png");

/// Folds a `bool` into the runtime's update enum.
pub(super) fn rebuild_if(changed: bool) -> crate::app::Update {
    if changed {
        crate::app::Update::Rebuild
    } else {
        crate::app::Update::None
    }
}

/// Moves focus onto the first visible control carrying `label`.
pub(super) fn focus_label(cx: &mut Cx<'_>, label: &str) -> bool {
    let target = cx
        .arena
        .iter()
        .find(|(_, node)| {
            node.visible && node.focusable && !node.disabled && node.label.as_deref() == Some(label)
        })
        .map(|(id, _)| id);
    let Some(target) = target else {
        return false;
    };
    if cx.arena.focused() == Some(target) {
        return false;
    }
    cx.focus_node(Some(target));
    true
}

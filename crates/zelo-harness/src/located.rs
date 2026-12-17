//! Located invariant violations (D11): the same walk as
//! [`check_invariants`](crate::check_invariants), but every violation keeps
//! the node that produced it, so it can carry a stable code, an actionable
//! fix, and (debug builds) the construction site of the offending element.
//! [`check_invariants`](crate::check_invariants) is this walk projected down
//! to the bare violations, so ordering and results are identical.

use serde_json::{Value, json};
use zelo_core::{Arena, Diagnostic, FontWeight, NodeId, Rect, SemanticRole, Severity};

use crate::InvariantViolation;
use crate::contrast;
use crate::{clipped_by_ancestor, effective_background};

/// One invariant violation plus its diagnostic (code, message, fix, node).
#[derive(Debug, Clone, PartialEq)]
pub struct Located {
    /// The bare violation, exactly as [`check_invariants`](crate::check_invariants) reports it.
    pub violation: InvariantViolation,
    /// The agent-grade diagnostic built from it.
    pub diagnostic: Diagnostic,
}

/// Default entry cap for [`report_json`] when the caller passes `0`.
pub const DEFAULT_REPORT_CAP: usize = 20;

/// Runs the invariant walk, keeping the offending node on every finding.
///
/// Codes are `ZELO-017`…`ZELO-022` by kind (see `docs/ERRORS.md`); severity
/// ranks blocking problems (offscreen focus, overlaps, clipping) as errors
/// and polish problems (zero size, contrast, text overflow) as warnings.
/// `(visible, disabled)` for `id` and its ancestors. Visibility gates the
/// paint walk; disabled nodes still paint, so they stay in layout/paint
/// checks — only contrast is WCAG-exempt for them.
fn paint_state(arena: &Arena, id: NodeId) -> (bool, bool) {
    let mut cursor = Some(id);
    let mut steps = 0usize;
    let mut disabled = false;
    while let Some(current) = cursor {
        steps += 1;
        if steps > arena.len() {
            return (false, disabled);
        }
        let Some(node) = arena.get(current) else {
            return (false, disabled);
        };
        if !node.visible {
            return (false, disabled);
        }
        disabled |= node.disabled;
        cursor = node.parent;
    }
    (true, disabled)
}

#[must_use]
pub fn check_invariants_located(arena: &Arena, viewport: Rect) -> Vec<Located> {
    let mut found: Vec<(InvariantViolation, NodeId)> = Vec::new();
    let mut interactive = Vec::new();

    for (id, node) in arena.iter() {
        // A hidden subtree paints nothing. A disabled one still does, so
        // only the WCAG contrast checks below skip it.
        let (visible, disabled) = paint_state(arena, id);
        if !visible {
            continue;
        }
        if node.bounds.is_empty() && (node.focusable || node.label.is_some()) {
            found.push((
                InvariantViolation::ZeroSizedVisible {
                    label: node.label.clone(),
                    role: node.role,
                },
                id,
            ));
        }
        // Text wider/taller than its own box — unless an ancestor clips
        // it on purpose (code wells, search triggers with overflow
        // hidden), in visible-overflow contexts it paints outside.
        if node.text.is_some()
            && !node.bounds.is_empty()
            && !clipped_by_ancestor(arena, node.parent)
        {
            let overflow_w = (node.text_size.width - node.bounds.width).max(0.0);
            let overflow_h = (node.text_size.height - node.bounds.height).max(0.0);
            if overflow_w > 2.0 || overflow_h > 2.0 {
                found.push((
                    InvariantViolation::TextOverflow {
                        label: node.label.clone(),
                        overflow_w,
                        overflow_h,
                    },
                    id,
                ));
            }
        }
        if node.focused && !viewport.intersects(node.bounds) {
            found.push((
                InvariantViolation::OffscreenFocus {
                    label: node.label.clone(),
                    bounds: node.bounds,
                },
                id,
            ));
        }
        // Contrast against the *effective* background: the node's own fill
        // composited over its ancestors' (the usual pattern — muted text in
        // a bare child of a card — used to escape this check entirely).
        // Large text (WCAG: >= 18px, or >= 14px bold) requires only 3:1.
        if !disabled
            && let Some(fg) = node.fg_color
            && let Some(bg) = effective_background(arena, Some(id))
        {
            let large = node.font_size >= 18.0
                || (node.font_size >= 14.0 && node.font_weight == FontWeight::Bold);
            let min_required = if large { 3.0 } else { 4.5 };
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
        if !disabled {
            contrast::check_state_contrast(arena, id, node, &mut found);
        }
        if let Some(parent_id) = node.parent
            && let Some(parent) = arena.get(parent_id)
            && !parent.bounds.is_empty()
            && !node.bounds.is_empty()
            && parent.layout.overflow == zelo_core::Overflow::Visible
        {
            let overflow_right = (node.bounds.right() - parent.bounds.right()).max(0.0);
            let overflow_bottom = (node.bounds.bottom() - parent.bounds.bottom()).max(0.0);
            let overflow_left = (parent.bounds.x - node.bounds.x).max(0.0);
            let overflow_top = (parent.bounds.y - node.bounds.y).max(0.0);
            let overflow = overflow_right
                .max(overflow_bottom)
                .max(overflow_left)
                .max(overflow_top);
            if overflow > 0.5 {
                found.push((
                    InvariantViolation::ClippedByParent {
                        child_label: node.label.clone(),
                        parent_label: parent.label.clone(),
                        overflow_px: overflow,
                    },
                    id,
                ));
            }
        }
        if node.focusable && !node.bounds.is_empty() {
            interactive.push((id, node.label.clone(), node.bounds));
        }
    }

    // Overlap rule (T31a): flag focusable pairs overlapping by more
    // than half the smaller bounds, excluding ancestor/descendant
    // pairs, overlay scopes, and non-paint-order-sibling pairs
    // (scroll/shrink neighbours share a few edge pixels legitimately).
    for i in 0..interactive.len() {
        for j in (i + 1)..interactive.len() {
            let (a_id, a_label, a_bounds) = &interactive[i];
            let (b_id, b_label, b_bounds) = &interactive[j];
            if is_ancestor(arena, *a_id, *b_id) || is_ancestor(arena, *b_id, *a_id) {
                continue;
            }
            if !paint_order_siblings(arena, *a_id, *b_id) {
                continue;
            }
            if inside_overlay_scope(arena, *a_id) || inside_overlay_scope(arena, *b_id) {
                continue;
            }
            let intersection = a_bounds.intersect(*b_bounds);
            if intersection.is_empty() {
                continue;
            }
            let area = |b: &Rect| (b.width * b.height).max(0.0);
            let smaller = area(a_bounds).min(area(b_bounds));
            if smaller > 0.0 && intersection.width * intersection.height > smaller * 0.5 {
                found.push((
                    InvariantViolation::OverlappingInteractiveTargets {
                        first_label: a_label.clone(),
                        second_label: b_label.clone(),
                    },
                    *a_id,
                ));
            }
        }
    }

    found
        .into_iter()
        .map(|(violation, node_id)| Located {
            diagnostic: describe(&violation, arena, node_id),
            violation,
        })
        .collect()
}

/// Stable kind name of a violation, used in reports and sorting.
#[must_use]
pub fn kind_name(violation: &InvariantViolation) -> &'static str {
    match violation {
        InvariantViolation::ZeroSizedVisible { .. } => "ZeroSizedVisible",
        InvariantViolation::OffscreenFocus { .. } => "OffscreenFocus",
        InvariantViolation::OverlappingInteractiveTargets { .. } => "OverlappingInteractiveTargets",
        InvariantViolation::ClippedByParent { .. } => "ClippedByParent",
        InvariantViolation::LowContrast { .. } => "LowContrast",
        InvariantViolation::TextOverflow { .. } => "TextOverflow",
    }
}

fn code_for(violation: &InvariantViolation) -> &'static str {
    match violation {
        InvariantViolation::ZeroSizedVisible { .. } => "ZELO-017",
        InvariantViolation::OffscreenFocus { .. } => "ZELO-018",
        InvariantViolation::OverlappingInteractiveTargets { .. } => "ZELO-019",
        InvariantViolation::ClippedByParent { .. } => "ZELO-020",
        InvariantViolation::LowContrast { .. } => "ZELO-021",
        InvariantViolation::TextOverflow { .. } => "ZELO-022",
    }
}

fn severity_for(violation: &InvariantViolation) -> Severity {
    match violation {
        InvariantViolation::ZeroSizedVisible { .. }
        | InvariantViolation::LowContrast { .. }
        | InvariantViolation::TextOverflow { .. } => Severity::Warning,
        InvariantViolation::OffscreenFocus { .. }
        | InvariantViolation::OverlappingInteractiveTargets { .. }
        | InvariantViolation::ClippedByParent { .. } => Severity::Error,
    }
}

fn quoted(label: &Option<String>) -> String {
    match label {
        Some(label) => format!("\"{label}\""),
        None => "<unlabeled>".to_owned(),
    }
}

fn message_for(violation: &InvariantViolation) -> String {
    match violation {
        InvariantViolation::ZeroSizedVisible { label, role } => {
            format!(
                "{role:?} node {} is visible but has zero size",
                quoted(label)
            )
        }
        InvariantViolation::OffscreenFocus { label, .. } => {
            format!("focused node {} lies outside the viewport", quoted(label))
        }
        InvariantViolation::OverlappingInteractiveTargets {
            first_label,
            second_label,
        } => format!(
            "interactive targets {} and {} overlap by more than half the smaller target",
            quoted(first_label),
            quoted(second_label)
        ),
        InvariantViolation::ClippedByParent {
            child_label,
            parent_label,
            overflow_px,
        } => format!(
            "node {} extends {overflow_px:.1}px past its parent {}",
            quoted(child_label),
            quoted(parent_label)
        ),
        InvariantViolation::LowContrast {
            label,
            ratio,
            min_required,
        } => format!(
            "node {} has contrast ratio {ratio:.2}:1, below the {min_required:.1}:1 required",
            quoted(label)
        ),
        InvariantViolation::TextOverflow {
            label,
            overflow_w,
            overflow_h,
        } => format!(
            "text in node {} overflows its bounds by {overflow_w:.1}px x {overflow_h:.1}px",
            quoted(label)
        ),
    }
}

fn fix_for(violation: &InvariantViolation) -> &'static str {
    match violation {
        InvariantViolation::ZeroSizedVisible { .. } => {
            "give the node a size (.w(..)/.h(..) or layout) or hide it (.visible(false))"
        }
        InvariantViolation::OffscreenFocus { .. } => {
            "scroll or resize so the focused control stays in the viewport; \
             check focus is not restored to an offscreen row"
        }
        InvariantViolation::OverlappingInteractiveTargets { .. } => {
            "separate the two controls (layout gap or stack) so their bounds no longer overlap"
        }
        InvariantViolation::ClippedByParent { .. } => {
            "give the parent .overflow(Overflow::Scroll) or reduce the child's .w(..)"
        }
        InvariantViolation::LowContrast { .. } => {
            "darken or lighten the text or its background until the contrast \
             ratio meets the requirement (check the theme tokens)"
        }
        InvariantViolation::TextOverflow { .. } => {
            "shorten the text, widen the node, or clip it deliberately \
             (.overflow(Overflow::Hidden))"
        }
    }
}

/// Builds the diagnostic for one violation on `node_id` (when it has one).
fn describe(violation: &InvariantViolation, arena: &Arena, node_id: NodeId) -> Diagnostic {
    let fix = fix_for(violation);
    let mut diagnostic = Diagnostic::new(code_for(violation), message_for(violation))
        .with_severity(severity_for(violation))
        .with_fix(fix);
    if let Some(node) = arena.get(node_id) {
        diagnostic = diagnostic.with_node(node_id);
        if let Some(key) = node.key {
            diagnostic = diagnostic.with_node_key(key);
        }
        diagnostic = diagnostic.with_node_role(node.role);
        if let Some(label) = &node.label {
            diagnostic = diagnostic.with_node_label(label.clone());
        }
        diagnostic = diagnostic.with_at(node.source());
        if let Some(at) = diagnostic.at_text() {
            diagnostic = diagnostic.with_fix(format!("{fix}; declared at {at}"));
        }
    }
    diagnostic
}

/// Renders located violations as a ranked JSON report: errors before
/// warnings, then by kind, capped at `cap` entries (0 = default cap) with
/// the remainder counted in `"omitted"`.
#[must_use]
pub fn report_json(located: &[Located], cap: usize) -> String {
    let cap = if cap == 0 { DEFAULT_REPORT_CAP } else { cap };
    let mut order: Vec<usize> = (0..located.len()).collect();
    order.sort_by(|&a, &b| {
        located[a]
            .diagnostic
            .severity
            .cmp(&located[b].diagnostic.severity)
            .then_with(|| kind_name(&located[a].violation).cmp(kind_name(&located[b].violation)))
            .then_with(|| a.cmp(&b))
    });
    let shown = cap.min(order.len());
    let entries: Vec<Value> = order[..shown]
        .iter()
        .map(|&index| entry_json(&located[index]))
        .collect();
    let value = json!({
        "diagnostics": entries,
        "omitted": order.len() - shown,
        "total": order.len(),
    });
    serde_json::to_string_pretty(&value)
        .unwrap_or_else(|_| "{\"diagnostics\":[],\"omitted\":0,\"total\":0}".to_owned())
}

fn entry_json(located: &Located) -> Value {
    let diagnostic = &located.diagnostic;
    json!({
        "code": diagnostic.code,
        "kind": kind_name(&located.violation),
        "severity": diagnostic.severity.as_str(),
        "message": diagnostic.message,
        "fix": diagnostic.fix,
        "at": diagnostic.at_text(),
        "node": diagnostic.node.map(|id| json!({
            "id": id.raw(),
            "key": diagnostic.node_key.map(|key| key.raw()),
            "role": diagnostic.node_role.map(|role| format!("{role:?}")),
            "label": diagnostic.node_label,
        })),
    })
}

/// True when `ancestor` is a strict ancestor of `node`.
fn is_ancestor(arena: &Arena, ancestor: NodeId, node: NodeId) -> bool {
    let mut current = arena.get(node).and_then(|n| n.parent);
    let mut steps = 0usize;
    while let Some(id) = current {
        if id == ancestor {
            return true;
        }
        steps += 1;
        if steps > arena.len() + 1 {
            return false;
        }
        current = arena.get(id).and_then(|n| n.parent);
    }
    false
}

/// True when `node` is or sits inside a Dialog/Menu/Popover scope.
fn inside_overlay_scope(arena: &Arena, node: NodeId) -> bool {
    let mut current = Some(node);
    let mut steps = 0usize;
    while let Some(id) = current {
        steps += 1;
        if steps > arena.len() + 1 {
            return false;
        }
        let Some(current_node) = arena.get(id) else {
            return false;
        };
        if matches!(
            current_node.role,
            SemanticRole::Dialog | SemanticRole::Menu | SemanticRole::Popover
        ) {
            return true;
        }
        current = current_node.parent;
    }
    false
}

/// True when `a` and `b` are paint-order siblings (shared ancestor within two levels).
fn paint_order_siblings(arena: &Arena, a: NodeId, b: NodeId) -> bool {
    fn chain(arena: &Arena, mut node: NodeId) -> Vec<NodeId> {
        let mut out = vec![node];
        let mut steps = 0usize;
        while let Some(parent) = arena.get(node).and_then(|n| n.parent) {
            out.push(parent);
            node = parent;
            steps += 1;
            if steps > arena.len() + 1 {
                break;
            }
        }
        out
    }
    let a_chain = chain(arena, a);
    let b_chain = chain(arena, b);
    for (depth_a, ancestor) in a_chain.iter().enumerate() {
        if let Some(depth_b) = b_chain.iter().position(|id| id == ancestor) {
            return depth_a <= 2 && depth_b <= 2;
        }
    }
    false
}

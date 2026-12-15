//! Read-only inspection dumps for any app (Task 7D): the tree, layout,
//! focus and accessibility summaries `zelo inspect` prints for the
//! catalog, generalized over any [`HarnessTarget`] agent so an agent can
//! inspect its own app without writing a test first. Paint, frame, cache,
//! theme and manifest dumps stay in the CLI (they need the catalog or the
//! runtime internals).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::driver::{Agent, HarnessTarget};
use crate::located::{check_invariants_located, report_json};

/// Inspection topics [`inspect`] can dump for any agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectTopic {
    /// Node/role counts and a label sample.
    Tree,
    /// Invariant violations by kind, with the ranked D11 report.
    Layout,
    /// Focusable population and the currently focused node.
    Focus,
    /// Semantic-tree role/state counts.
    A11y,
    /// Located invariant report plus the runtime's current diagnostics.
    Diagnostics,
}

/// Dumps one inspection topic for `agent` as a JSON object.
///
/// Node-carrying entries include the construction site (`at`) when the
/// element has one (debug builds, D10).
#[must_use]
pub fn inspect<T: HarnessTarget>(agent: &Agent<T>, topic: InspectTopic) -> Value {
    match topic {
        InspectTopic::Tree => tree_payload(agent),
        InspectTopic::Layout => layout_payload(agent),
        InspectTopic::Focus => focus_payload(agent),
        InspectTopic::A11y => a11y_payload(agent),
        InspectTopic::Diagnostics => diagnostics_payload(agent),
    }
}

fn tree_payload<T: HarnessTarget>(agent: &Agent<T>) -> Value {
    let arena = agent.arena();
    let mut roles: BTreeMap<String, usize> = BTreeMap::new();
    let mut focusable = 0usize;
    let mut visible = 0usize;
    let mut labels: Vec<String> = Vec::new();
    for (_, node) in arena.iter() {
        *roles.entry(format!("{:?}", node.role)).or_insert(0) += 1;
        if node.focusable {
            focusable += 1;
        }
        if node.visible {
            visible += 1;
        }
        if labels.len() < 20
            && let Some(label) = &node.label
        {
            labels.push(label.clone());
        }
    }
    // Max depth by iterative walk from the root (arena-capped at 512).
    let mut max_depth = 0u32;
    if let Some(root) = arena.root() {
        let mut stack: Vec<(zelo_core::NodeId, u32)> = vec![(root, 0)];
        while let Some((id, depth)) = stack.pop() {
            max_depth = max_depth.max(depth);
            if let Some(node) = arena.get(id) {
                for child in &node.children {
                    stack.push((*child, depth + 1));
                }
            }
        }
    }
    json!({
        "topic": "tree",
        "nodes": arena.len(),
        "visible_nodes": visible,
        "focusable_nodes": focusable,
        "max_depth": max_depth,
        "roles": roles,
        "labels_sample": labels,
    })
}

fn layout_payload<T: HarnessTarget>(agent: &Agent<T>) -> Value {
    let located = check_invariants_located(agent.arena(), agent.viewport_rect());
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    for entry in &located {
        let kind = match &entry.violation {
            crate::InvariantViolation::ZeroSizedVisible { .. } => "zero_sized_visible",
            crate::InvariantViolation::OffscreenFocus { .. } => "offscreen_focus",
            crate::InvariantViolation::OverlappingInteractiveTargets { .. } => {
                "overlapping_interactive_targets"
            }
            crate::InvariantViolation::ClippedByParent { .. } => "clipped_by_parent",
            crate::InvariantViolation::LowContrast { .. } => "low_contrast",
            crate::InvariantViolation::TextOverflow { .. } => "text_overflow",
        };
        *by_kind.entry(kind.to_owned()).or_insert(0) += 1;
    }
    json!({
        "topic": "layout",
        "nodes": agent.arena().len(),
        "violations": located.len(),
        "violations_by_kind": by_kind,
        "diagnostics": serde_json::from_str::<Value>(&report_json(&located, 0)).unwrap_or_default(),
    })
}

fn focus_payload<T: HarnessTarget>(agent: &Agent<T>) -> Value {
    let arena = agent.arena();
    let focusable = arena.iter().filter(|(_, node)| node.focusable).count();
    let focused = arena.focused().and_then(|id| arena.get(id)).map(|node| {
        json!({
            "label": node.label,
            "role": format!("{:?}", node.role),
            "key": node.key.as_ref().map(|k| format!("{k:?}")),
            "at": node.source().map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column())),
        })
    });
    json!({
        "topic": "focus",
        "focusable_nodes": focusable,
        "focused": focused,
    })
}

fn a11y_payload<T: HarnessTarget>(agent: &Agent<T>) -> Value {
    let dumped = crate::dump_semantic_json(agent.arena()).unwrap_or_default();
    let nodes: Vec<Value> = serde_json::from_str(&dumped).unwrap_or_default();
    let count_true = |field: &str| {
        nodes
            .iter()
            .filter(|node| node.get(field) == Some(&Value::Bool(true)))
            .count()
    };
    let mut roles: BTreeMap<String, usize> = BTreeMap::new();
    for node in &nodes {
        if let Some(role) = node.get("role").and_then(Value::as_str) {
            *roles.entry(role.to_owned()).or_insert(0) += 1;
        }
    }
    json!({
        "topic": "a11y",
        "semantic_nodes": nodes.len(),
        "roles": roles,
        "checked": count_true("checked"),
        "numeric": nodes.iter().filter(|n| !n.get("numeric_value").is_none_or(Value::is_null)).count(),
        "expanded_true": count_true("expanded"),
        "disabled": count_true("disabled"),
        "invalid": count_true("invalid"),
        "required": count_true("required"),
        "focused_nodes": count_true("focused"),
    })
}

fn diagnostics_payload<T: HarnessTarget>(agent: &Agent<T>) -> Value {
    let located = check_invariants_located(agent.arena(), agent.viewport_rect());
    let runtime: Vec<Value> = agent
        .target()
        .diagnostics()
        .iter()
        .map(|diagnostic| {
            json!({
                "code": diagnostic.code,
                "severity": diagnostic.severity.as_str(),
                "message": diagnostic.message,
                "fix": diagnostic.fix,
                "at": diagnostic.at_text(),
                "node_label": diagnostic.node_label,
            })
        })
        .collect();
    json!({
        "topic": "diagnostics",
        "report": serde_json::from_str::<Value>(&report_json(&located, 0)).unwrap_or_default(),
        "runtime": runtime,
    })
}

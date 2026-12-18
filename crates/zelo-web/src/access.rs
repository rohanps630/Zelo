//! Semantic accessibility mirror for the web target (Phase 4b, V6-1).
//!
//! A hidden `#zelo-a11y` container mirroring the visible semantic
//! tree (kept arena nodes, ARIA role/name/state, focus marked;
//! semantically empty wrappers pruned, plain text has no role).
//! The canvas keeps keyboard/IME/pointer input; the mirror is the
//! tree assistive technology reads. A mirror, not a DOM renderer.
//!
//! Mirror elements carry names in `aria-label` only (never text
//! content), so browser find cannot match the hidden tree (Phase 8).
//! The mirror is built from the same arena with the same rules as
//! `zelo-paint::access::build_tree_update` (visible nodes only,
//! synthesised names for unlabeled controls, one-name rule for
//! labelled rows, selected-vs-checked mapping), rather than from a
//! `TreeUpdate` value: `zelo-web` cannot name `accesskit` types
//! without a new `Cargo.toml` dependency (outside the Phase 4
//! allow-list), while the arena is the single semantic source of
//! truth both trees derive from. Action forwarding (see
//! `register_mirror_bridge` in `state.rs`) follows the same
//! constraint: Click is synthesised as a primary press/release at
//! the node's centre through the runtime pointer path, and Focus
//! by tabbing the runtime to the node — there is no second action
//! model, and Increment/Decrement/Expand/Collapse/SetTextSelection
//! are not forwarded on web in this phase (helpers in `state.rs`).

use std::collections::{HashMap, HashSet};

use web_sys::{Document, Element, HtmlCanvasElement};
use zelo_core::{Arena, Live, NodeId, Point, Rect, SemanticRole};

/// One mirrored node: the pure (DOM-free) form of an arena node.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MirrorNode {
    /// Arena identity (`NodeId::raw`), the reconciliation key.
    pub id: u64,
    /// Included parent's id, or `None` for the root.
    pub parent: Option<u64>,
    pub role: SemanticRole,
    /// `None` means no `role` attribute (plain text elements).
    pub aria_role: Option<&'static str>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub value: Option<String>,
    pub checked: Option<bool>,
    /// Selection (Tab/MenuItem/TableRow/ListItem/TreeItem only, as in AccessKit).
    pub selected: Option<bool>,
    pub expanded: Option<bool>,
    pub disabled: bool,
    pub invalid: bool,
    pub required: bool,
    pub level: Option<u32>,
    pub live: Option<Live>,
    pub numeric: Option<(f64, Option<f64>, Option<f64>)>,
    pub text: Option<String>,
    pub supports_click: bool,
    pub supports_focus: bool,
    pub bounds: Rect,
    pub center: Point,
}

/// ARIA role per semantic role. `Text` maps to `None` (no ARIA
/// `text` role exists); ScrollView maps to `region`.
#[must_use]
pub(crate) const fn aria_role(role: SemanticRole) -> Option<&'static str> {
    Some(match role {
        SemanticRole::Container => "generic",
        SemanticRole::Text => return None,
        SemanticRole::Button => "button",
        SemanticRole::Checkbox => "checkbox",
        SemanticRole::Radio => "radio",
        SemanticRole::Switch => "switch",
        SemanticRole::Slider => "slider",
        SemanticRole::Tab => "tab",
        SemanticRole::Menu => "menu",
        SemanticRole::MenuItem => "menuitem",
        SemanticRole::TextInput => "textbox",
        SemanticRole::ScrollView => "region",
        SemanticRole::Dialog | SemanticRole::Popover => "dialog",
        SemanticRole::Heading => "heading",
        SemanticRole::TreeItem => "treeitem",
        SemanticRole::TableRow => "row",
        SemanticRole::ProgressBar => "progressbar",
        SemanticRole::ComboBox => "combobox",
        SemanticRole::RadioGroup => "radiogroup",
        SemanticRole::List => "list",
        SemanticRole::ListItem => "listitem",
        SemanticRole::Table => "table",
        SemanticRole::Cell => "cell",
        SemanticRole::ColumnHeader => "columnheader",
        SemanticRole::Group => "group",
    })
}

/// True when a Container/Group/ScrollView carries no semantics
/// worth an element (no name/description/text/value/state, not
/// interactive): pure layout noise for a virtual cursor. Its
/// descendants reparent to the nearest kept ancestor.
fn is_empty_wrapper(node: &zelo_core::Node, name: &Option<String>) -> bool {
    matches!(
        node.role,
        SemanticRole::Container | SemanticRole::Group | SemanticRole::ScrollView
    ) && name.is_none()
        && node.description.is_none()
        && node.text.is_none()
        && node.checked.is_none()
        && node.numeric.is_none()
        && node.expanded.is_none()
        && node.level.is_none()
        && node.live.is_none()
        && !node.invalid
        && !node.required
        && !node.disabled
        && !node.focusable
        && !node.role.is_control()
}

/// Mirror nodes for the visible tree under `root`, pre-order.
/// Invisible subtrees are skipped; empty wrappers are pruned.
#[must_use]
pub(crate) fn mirror_nodes(arena: &Arena, root: NodeId) -> Vec<MirrorNode> {
    let mut out = Vec::new();
    // F12: carry the inherited disabled state down the tree so an
    // enabled-looking child inside a disabled ancestor is never exposed
    // as actionable to browser accessibility consumers.
    let mut stack: Vec<(NodeId, Option<u64>, bool)> = vec![(root, None, false)];
    while let Some((id, parent, inherited_disabled)) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        if !node.visible {
            continue;
        }
        let disabled = inherited_disabled || node.disabled;
        let name = match &node.label {
            Some(label) => Some(label.clone()),
            None if node.role.is_control() => zelo::paint::access::descendant_text(arena, id),
            None => None,
        };
        let dup_name: Option<String> = if node.role.is_control() {
            name.clone()
        } else {
            None
        };
        let bounds = zelo_core::effective_bounds(arena, id).unwrap_or(node.bounds);
        let center = Point::new(
            bounds.x + bounds.width * 0.5,
            bounds.y + bounds.height * 0.5,
        );
        let selected = match node.role {
            SemanticRole::Tab
            | SemanticRole::MenuItem
            | SemanticRole::TableRow
            | SemanticRole::ListItem
            | SemanticRole::TreeItem => node.checked,
            _ => None,
        };
        let checked = match node.role {
            SemanticRole::Tab
            | SemanticRole::MenuItem
            | SemanticRole::TableRow
            | SemanticRole::ListItem
            | SemanticRole::TreeItem => None,
            _ => node.checked,
        };
        let prune = is_empty_wrapper(node, &name);
        let kept_parent = if prune { parent } else { Some(id.raw()) };
        if !prune {
            out.push(MirrorNode {
                id: id.raw(),
                parent,
                role: node.role,
                aria_role: aria_role(node.role),
                name,
                description: node.description.clone(),
                value: matches!(node.role, SemanticRole::TextInput | SemanticRole::Slider)
                    .then(|| node.text.clone())
                    .flatten(),
                checked,
                selected,
                expanded: node.expanded,
                disabled,
                invalid: node.invalid,
                required: node.required,
                level: node.level,
                live: node.live,
                numeric: node
                    .numeric
                    .map(|value| (value.value, value.min, value.max)),
                text: matches!(node.role, SemanticRole::Text | SemanticRole::TextInput)
                    .then(|| node.text.clone().or_else(|| node.label.clone()))
                    .flatten(),
                supports_click: node.role.is_control()
                    && node.role != SemanticRole::TextInput
                    && !disabled,
                supports_focus: node.focusable && !disabled,
                bounds,
                center,
            });
        }
        let mut effective: Vec<NodeId> = node
            .children
            .iter()
            .copied()
            .filter(|child| arena.get(*child).is_some_and(|child| child.visible))
            .filter(|child| {
                !zelo::paint::access::is_duplicate_name_child(arena, *child, dup_name.as_deref())
            })
            .collect();
        effective.reverse();
        for child in effective {
            stack.push((child, kept_parent, disabled));
        }
    }
    out
}

fn opt_bool_text(value: Option<bool>) -> Option<&'static str> {
    value.map(|value| if value { "true" } else { "false" })
}

fn live_text(live: Live) -> &'static str {
    match live {
        Live::Polite => "polite",
        Live::Assertive => "assertive",
    }
}

fn aria_level(level: u32) -> String {
    (usize::try_from(level).unwrap_or(0) + 1).to_string()
}

/// No `aria-valuetext` is emitted: there is no display-text field,
/// and a raw `f64` string would announce "0.6200000047683716".
fn value_text(_value: f64) -> Option<String> {
    None
}

fn set_attr(element: &Element, name: &str, value: Option<&str>) {
    match value {
        Some(value) => {
            let _ = element.set_attribute(name, value);
        }
        None => {
            let _ = element.remove_attribute(name);
        }
    }
}

/// Container role/name: a named group root (not `application`).
pub(crate) const CONTAINER_ROLE: &str = "group";
pub(crate) const CONTAINER_LABEL: &str = "Application controls";

/// The mounted mirror, reconciled by arena id on each sync.
pub(crate) struct AccessMirror {
    container: Element,
    elements: HashMap<u64, Element>,
    nodes: Vec<MirrorNode>,
}

impl AccessMirror {
    /// Creates the hidden container next to `canvas` and labels it.
    pub(crate) fn mount(doc: &Document, canvas: &HtmlCanvasElement) -> Option<Self> {
        let container = doc.create_element("div").ok()?;
        let _ = container.set_attribute("id", "zelo-a11y");
        let _ = container.set_attribute("role", CONTAINER_ROLE);
        let _ = container.set_attribute("aria-label", CONTAINER_LABEL);
        // Visually hidden but present in the accessibility tree:
        // the standard clipped 1px pattern. `display:none` or
        // `visibility:hidden` would remove it from the tree.
        let _ = container.set_attribute(
            "style",
            "position:absolute;width:1px;height:1px;overflow:hidden;\
             clip-path:inset(50%);white-space:nowrap",
        );
        let host: web_sys::Node = canvas
            .parent_element()
            .map(web_sys::Node::from)
            .or_else(|| doc.body().map(web_sys::Node::from))?;
        let _ = host.append_child(&container);
        Some(Self {
            container,
            elements: HashMap::new(),
            nodes: Vec::new(),
        })
    }

    pub(crate) fn container(&self) -> Element {
        self.container.clone()
    }

    pub(crate) fn nodes(&self) -> &[MirrorNode] {
        &self.nodes
    }

    fn element_for(&mut self, doc: &Document, node: &MirrorNode) -> Option<Element> {
        if let Some(existing) = self.elements.get(&node.id) {
            return Some(existing.clone());
        }
        let element = doc.create_element("div").ok()?;
        let _ = element.set_attribute("data-zelo-node", &node.id.to_string());
        let _ = element.set_attribute("tabindex", "-1");
        self.elements.insert(node.id, element.clone());
        Some(element)
    }

    /// Reconciles DOM elements by id and marks the focused node.
    pub(crate) fn sync(&mut self, doc: &Document, nodes: &[MirrorNode], focused: Option<u64>) {
        let live: HashSet<u64> = nodes.iter().map(|node| node.id).collect();
        let stale: Vec<u64> = self
            .elements
            .keys()
            .copied()
            .filter(|id| !live.contains(id))
            .collect();
        for id in stale {
            if let Some(element) = self.elements.remove(&id)
                && let Some(parent) = element.parent_node()
            {
                let _ = parent.remove_child(&element);
            }
        }
        for node in nodes {
            let Some(element) = self.element_for(doc, node) else {
                continue;
            };
            let set = |name: &str, value: Option<&str>| set_attr(&element, name, value);
            set("role", node.aria_role);
            // Phase 8 (G3/J10): names ride in `aria-label`, never in
            // text content — browser find must not match the hidden
            // mirror (it reported 1/1 on an invisible 1px target).
            // Plain-text nodes therefore label from their text.
            set("aria-label", node.name.as_deref().or(node.text.as_deref()));
            set("aria-description", node.description.as_deref());
            set("aria-checked", opt_bool_text(node.checked));
            set("aria-selected", opt_bool_text(node.selected));
            set("aria-expanded", opt_bool_text(node.expanded));
            set("aria-disabled", node.disabled.then_some("true"));
            set("aria-invalid", node.invalid.then_some("true"));
            set("aria-required", node.required.then_some("true"));
            set("aria-level", node.level.map(aria_level).as_deref());
            set("aria-live", node.live.map(live_text));
            match node.numeric {
                Some((value, min, max)) => {
                    set("aria-valuenow", Some(&value.to_string()));
                    set("aria-valuemin", min.map(|v| v.to_string()).as_deref());
                    set("aria-valuemax", max.map(|v| v.to_string()).as_deref());
                    set("aria-valuetext", value_text(value).as_deref());
                }
                None => {
                    for attr in [
                        "aria-valuenow",
                        "aria-valuemin",
                        "aria-valuemax",
                        "aria-valuetext",
                    ] {
                        let _ = element.remove_attribute(attr);
                    }
                }
            }
            set(
                "data-zelo-focused",
                (focused == Some(node.id)).then_some("true"),
            );
            let parent_element = node
                .parent
                .and_then(|parent_id| self.elements.get(&parent_id).cloned())
                .unwrap_or_else(|| self.container.clone());
            let _ = parent_element.append_child(&element);
        }
        self.nodes = nodes.to_vec();
    }
}

impl Drop for AccessMirror {
    fn drop(&mut self) {
        if let Some(parent) = self.container.parent_node() {
            let _ = parent.remove_child(&self.container);
        }
        self.elements.clear();
    }
}

#[cfg(test)]
#[path = "access/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "access/parity_tests.rs"]
mod parity_tests;

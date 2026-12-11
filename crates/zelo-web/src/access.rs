//! Semantic accessibility mirror for the web target (Phase 4b, V6-1).
//!
//! A hidden `#zelo-a11y` container mirroring the visible semantic
//! tree (one element per visible arena node, ARIA role/name/state,
//! runtime focus marked). The canvas keeps keyboard/IME/pointer
//! input; the mirror is the tree assistive technology reads. This
//! is a mirror, not a DOM renderer — layout/paint stay on canvas.
//!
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
//! are not forwarded on web in this phase. The two shared pure
//! helpers (duplicate-name rule, descendant-text synthesis) live in
//! `state.rs` next to the focus bridge they share a file-size
//! budget with (pure-move extraction, per-file LOC ratchet).

use std::collections::{HashMap, HashSet};

use web_sys::{Document, Element, HtmlCanvasElement};
use zelo::app::AppEvent;
use zelo_core::{Arena, Live, NodeId, Point, Rect, SemanticRole};

/// One mirrored node: the pure (DOM-free) form of a visible arena
/// node, tested natively and projected onto a DOM element on wasm.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MirrorNode {
    /// Arena identity (`NodeId::raw`), the reconciliation key.
    pub id: u64,
    /// Included parent's id, or `None` for the root.
    pub parent: Option<u64>,
    pub role: SemanticRole,
    pub aria_role: &'static str,
    pub name: Option<String>,
    pub description: Option<String>,
    /// String value for TextInput/Slider nodes (the node's text).
    pub value: Option<String>,
    /// Raw checked state (checkbox/radio/switch/tab/row/item).
    pub checked: Option<bool>,
    /// Selected state derived like the AccessKit sync: only
    /// Tab/MenuItem/TableRow/TreeItem announce selection.
    pub selected: Option<bool>,
    pub expanded: Option<bool>,
    pub disabled: bool,
    pub invalid: bool,
    pub required: bool,
    pub level: Option<u32>,
    pub live: Option<Live>,
    pub numeric: Option<(f64, Option<f64>, Option<f64>)>,
    /// Text content for leaf text-bearing nodes (Text/TextInput).
    pub text: Option<String>,
    pub supports_click: bool,
    pub supports_focus: bool,
    /// Effective (painted) bounds and their centre, for synthesis.
    pub bounds: Rect,
    pub center: Point,
}

/// ARIA role for a semantic role (AccessKit mapping, ARIA edition;
/// `text` is the de-facto role screen readers expose for label
/// nodes, and ScrollView has no ARIA role so it maps to `region`).
#[must_use]
pub(crate) const fn aria_role(role: SemanticRole) -> &'static str {
    match role {
        SemanticRole::Container => "generic",
        SemanticRole::Text => "text",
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
    }
}

/// Builds the mirror node list for the visible tree under `root`,
/// in pre-order (parents before children). Invisible subtrees are
/// skipped entirely, matching the AccessKit sync; virtualized
/// content is simply whatever rows are mounted (visible).
#[must_use]
pub(crate) fn mirror_nodes(arena: &Arena, root: NodeId) -> Vec<MirrorNode> {
    let mut out = Vec::new();
    let mut stack: Vec<(NodeId, Option<u64>)> = vec![(root, None)];
    while let Some((id, parent)) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        if !node.visible {
            continue;
        }
        let name = match &node.label {
            Some(label) => Some(label.clone()),
            None if node.role.is_control() => crate::state::descendant_text(arena, id),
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
            | SemanticRole::TreeItem => node.checked,
            _ => None,
        };
        let checked = match node.role {
            SemanticRole::Tab
            | SemanticRole::MenuItem
            | SemanticRole::TableRow
            | SemanticRole::TreeItem => None,
            _ => node.checked,
        };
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
            disabled: node.disabled,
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
                && !node.disabled,
            supports_focus: node.focusable && !node.disabled,
            bounds,
            center,
        });
        let mut effective: Vec<NodeId> = node
            .children
            .iter()
            .copied()
            .filter(|child| arena.get(*child).is_some_and(|child| child.visible))
            .filter(|child| {
                !crate::state::is_duplicate_name_child(arena, *child, dup_name.as_deref())
            })
            .collect();
        effective.reverse();
        for child in effective {
            stack.push((child, Some(id.raw())));
        }
    }
    out
}

/// The runtime pointer events that activate a mirror node by Click:
/// move to its centre, press, release — the same path a real
/// pointer click takes (`handle_app_event` PointerDown/Up).
#[must_use]
pub(crate) fn click_events(node: &MirrorNode) -> Vec<AppEvent> {
    vec![
        AppEvent::PointerMoved(node.center),
        AppEvent::PointerDown {
            button: zelo_core::PointerButton::Primary,
            position: node.center,
        },
        AppEvent::PointerUp {
            button: zelo_core::PointerButton::Primary,
            position: node.center,
        },
    ]
}

/// Upper bound for Focus forwarding by tabbing: one full cycle of
/// the focus ring plus slack, counted from the arena.
#[must_use]
pub(crate) fn focus_budget(arena: &Arena) -> usize {
    arena
        .iter()
        .filter(|(_, node)| node.visible && node.focusable && !node.disabled)
        .count()
        .saturating_add(2)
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

/// Arena levels are 0-based; ARIA levels are 1-based.
fn aria_level(level: u32) -> String {
    (usize::try_from(level).unwrap_or(0) + 1).to_string()
}

/// Sets an attribute, or removes it when `value` is `None`.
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

/// The mounted mirror: the `#zelo-a11y` container plus one element
/// per mirrored node, reconciled by arena id on each sync.
pub(crate) struct AccessMirror {
    container: Element,
    elements: HashMap<u64, Element>,
    /// Last synced pure nodes (the action-forwarding cache).
    nodes: Vec<MirrorNode>,
}

impl AccessMirror {
    /// Creates the hidden container next to `canvas` (its parent,
    /// else the document body) and labels it for assistive tech.
    pub(crate) fn mount(doc: &Document, canvas: &HtmlCanvasElement) -> Option<Self> {
        let container = doc.create_element("div").ok()?;
        let _ = container.set_attribute("id", "zelo-a11y");
        let _ = container.set_attribute("aria-label", "Application controls");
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

    /// The container element (event delegation attaches here).
    pub(crate) fn container(&self) -> Element {
        self.container.clone()
    }

    /// Last synced nodes (action forwarding reads centres/flags).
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

    /// Reconciles the DOM tree with `nodes`: creates/updates/
    /// removes elements by id, nests by parent, and marks the
    /// runtime-focused node with `data-zelo-focused="true"` (DOM
    /// focus itself stays on the canvas, which owns keyboard/IME).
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
            let _ = element.set_attribute("role", node.aria_role);
            let set = |name: &str, value: Option<&str>| set_attr(&element, name, value);
            set("aria-label", node.name.as_deref());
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
                    set("aria-valuetext", Some(&value.to_string()));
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
            if let Some(text) = &node.text {
                element.set_text_content(Some(text));
            }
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
        // Unmount removes the mirror from the document entirely.
        if let Some(parent) = self.container.parent_node() {
            let _ = parent.remove_child(&self.container);
        }
        self.elements.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_core::{
        FlexDirection, FramePhase, LayoutStyle, Node, NumericValue, Size, compute_layout,
    };

    fn fixture() -> Result<(Arena, NodeId, NodeId, NodeId), Box<dyn std::error::Error>> {
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            layout: LayoutStyle {
                direction: FlexDirection::Column,
                gap: 4.0,
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let h24 = LayoutStyle {
            height: Some(24.0),
            ..LayoutStyle::default()
        };
        // Labelled checkbox row: label on the row, same words in a
        // text child (must not be mirrored twice).
        let check = arena.insert(Node {
            role: SemanticRole::Checkbox,
            focusable: true,
            label: Some("Agree".to_owned()),
            checked: Some(true),
            layout: h24.clone(),
            ..Node::default()
        })?;
        let check_text = arena.insert(Node {
            role: SemanticRole::Text,
            text: Some("Agree".to_owned()),
            layout: h24.clone(),
            ..Node::default()
        })?;
        arena.append_child(check, check_text)?;
        let slider = arena.insert(Node {
            role: SemanticRole::Slider,
            focusable: true,
            label: Some("Volume".to_owned()),
            numeric: Some(NumericValue::between(0.25, 0.0, 1.0)),
            layout: h24.clone(),
            ..Node::default()
        })?;
        let hidden = arena.insert(Node {
            visible: false,
            label: Some("Ghost".to_owned()),
            ..Node::default()
        })?;
        let field = arena.insert(Node {
            role: SemanticRole::TextInput,
            focusable: true,
            label: Some("Email".to_owned()),
            text: Some("a@b.c".to_owned()),
            invalid: true,
            required: true,
            description: Some("Enter a valid email address.".to_owned()),
            layout: h24.clone(),
            ..Node::default()
        })?;
        let status = arena.insert(Node {
            role: SemanticRole::Text,
            text: Some("Saved".to_owned()),
            live: Some(Live::Assertive),
            ..Node::default()
        })?;
        let tree_item = arena.insert(Node {
            role: SemanticRole::TreeItem,
            focusable: true,
            label: Some("src".to_owned()),
            level: Some(1),
            expanded: Some(false),
            ..Node::default()
        })?;
        for child in [check, slider, hidden, field, status, tree_item] {
            arena.append_child(root, child)?;
        }
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(400.0, 400.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;
        Ok((arena, root, check, check_text))
    }

    #[test]
    fn mirror_carries_roles_names_states_and_skips_hidden_and_duplicates()
    -> Result<(), Box<dyn std::error::Error>> {
        let (arena, root, check, check_text) = fixture()?;
        let nodes = mirror_nodes(&arena, root);
        let by_name = |name: &str| nodes.iter().find(|node| node.name.as_deref() == Some(name));

        assert!(
            nodes
                .iter()
                .all(|node| node.name.as_deref() != Some("Ghost")),
            "invisible nodes are not mirrored"
        );
        assert!(
            nodes.iter().all(|node| node.id != check_text.raw()),
            "the duplicate label text child is not mirrored"
        );
        let agree = by_name("Agree").ok_or("checkbox missing")?;
        assert_eq!(agree.id, check.raw());
        assert_eq!(agree.aria_role, "checkbox");
        assert_eq!(agree.checked, Some(true));
        assert_eq!(
            agree.selected, None,
            "checkboxes announce checked, not selected"
        );
        assert!(agree.supports_click && agree.supports_focus);
        assert_eq!(agree.parent, Some(root.raw()));

        let volume = by_name("Volume").ok_or("slider missing")?;
        assert_eq!(volume.aria_role, "slider");
        assert_eq!(volume.numeric, Some((0.25, Some(0.0), Some(1.0))));

        let email = by_name("Email").ok_or("field missing")?;
        assert_eq!(email.aria_role, "textbox");
        assert_eq!(email.value.as_deref(), Some("a@b.c"));
        assert!(email.invalid && email.required);
        assert_eq!(
            email.description.as_deref(),
            Some("Enter a valid email address.")
        );
        assert!(!email.supports_click, "text inputs advertise no Click");
        assert!(email.supports_focus);

        let saved = nodes
            .iter()
            .find(|node| node.text.as_deref() == Some("Saved"))
            .ok_or("status missing")?;
        assert_eq!(saved.live, Some(Live::Assertive));

        let src = by_name("src").ok_or("tree item missing")?;
        assert_eq!(src.aria_role, "treeitem");
        assert_eq!(src.level, Some(1));
        assert_eq!(src.expanded, Some(false));

        // Click synthesis: move/press/release at the painted centre.
        let bounds = agree.bounds;
        assert!(!bounds.is_empty(), "laid-out checkbox has bounds");
        let events = click_events(agree);
        assert_eq!(events.len(), 3);
        assert_eq!(events[0], AppEvent::PointerMoved(agree.center));
        assert_eq!(
            events[1],
            AppEvent::PointerDown {
                button: zelo_core::PointerButton::Primary,
                position: agree.center,
            }
        );
        assert_eq!(
            events[2],
            AppEvent::PointerUp {
                button: zelo_core::PointerButton::Primary,
                position: agree.center,
            }
        );
        assert_eq!(focus_budget(&arena), 6, "4 focusable + slack");
        Ok(())
    }
}

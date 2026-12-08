//! Declarative, chained pure-Rust element builder that mounts into the `Arena`.

mod transform;
mod visual;

use std::hash::Hash;

use zelo_core::{
    ActionId, AlignItems, AlignSelf, Arena, BoxShadow, Color, Display, Edges, FlexDirection,
    FlexWrap, FontWeight, GridTemplate, GridTrack, IconKind, ImageFit, ImageId, Inset,
    JustifyContent, Node, NodeId, NodeKey, NumericValue, Overflow, PhaseError, Position,
    SemanticRole, TextAlign,
};

pub use crate::style::Style;

/// Declarative, chained pure-Rust UI builder that mounts directly into [`Arena`].
#[derive(Debug, Clone)]
pub struct El {
    node: Node,
    children: Vec<El>,
}

impl El {
    /// Empty element with default styling.
    #[must_use]
    pub fn new() -> Self {
        Self {
            node: Node::default(),
            children: Vec::new(),
        }
    }

    /// Column flex container (the default Zelo layout direction).
    #[must_use]
    pub fn col() -> Self {
        Self::new()
    }

    /// Row flex container.
    #[must_use]
    pub fn row() -> Self {
        Self::new().direction(FlexDirection::Row)
    }

    /// CSS Grid container with the given column tracks and `gap` spacing.
    #[must_use]
    pub fn grid(columns: impl Into<Vec<GridTrack>>) -> Self {
        let mut el = Self::new();
        el.node.layout.display = Display::Grid;
        el.node.layout.grid = Some(GridTemplate::columns(columns));
        el
    }

    /// Text leaf with wrapping and intrinsic measurement enabled.
    #[must_use]
    pub fn text(content: impl Into<String>) -> Self {
        let s = content.into();
        let mut el = Self::new();
        el.node.role = SemanticRole::Text;
        el.node.label = Some(s.clone());
        el.node.text = Some(s);
        el.node.wrap = true;
        el
    }

    /// Focusable button label centered inside its own bounds.
    #[must_use]
    pub fn button(label: impl Into<String>) -> Self {
        let s = label.into();
        let mut el = Self::new();
        el.node.role = SemanticRole::Button;
        el.node.focusable = true;
        el.node.label = Some(s.clone());
        el.node.text = Some(s);
        el.node.text_align = TextAlign::Center;
        el.node.center_vertical = true;
        el.node.layout.padding = Edges::xy(14.0, 8.0);
        el.node.layout.height = Some(36.0);
        el.node.layout.align = AlignItems::Center;
        el.node.layout.justify = JustifyContent::Center;
        el
    }

    /// Applies a [`Style`] bundle in one call.
    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.node.layout.padding = style.padding;
        self.node.layout.gap = style.gap;
        self.node.radius = style.radius;
        self.node.bg_color = style.fill;
        self.node.border_width = style.border_width;
        if let Some(color) = style.border_color {
            self.node.border_color = color;
        }
        self
    }

    #[must_use]
    pub fn p(mut self, padding: f32) -> Self {
        self.node.layout.padding = Edges::all(padding);
        self
    }

    #[must_use]
    pub fn px(mut self, horizontal: f32, vertical: f32) -> Self {
        self.node.layout.padding = Edges::xy(horizontal, vertical);
        self
    }

    /// Sets each padding edge independently (used for text-field scrolling).
    #[must_use]
    pub fn padding(mut self, padding: Edges) -> Self {
        self.node.layout.padding = padding;
        self
    }

    #[must_use]
    pub fn gap(mut self, gap: f32) -> Self {
        self.node.layout.gap = gap;
        self
    }

    #[must_use]
    pub fn direction(mut self, direction: FlexDirection) -> Self {
        self.node.layout.direction = direction;
        self
    }

    #[must_use]
    pub fn display(mut self, display: Display) -> Self {
        self.node.layout.display = display;
        self
    }

    #[must_use]
    pub fn align(mut self, align: AlignItems) -> Self {
        self.node.layout.align = align;
        self
    }

    #[must_use]
    pub fn align_self(mut self, align: AlignSelf) -> Self {
        self.node.layout.align_self = align;
        self
    }

    /// Centers children on both axes (dialogs, toasts, empty states).
    #[must_use]
    pub fn center(mut self) -> Self {
        self.node.layout.justify = JustifyContent::Center;
        self.node.layout.align = AlignItems::Center;
        self
    }

    #[must_use]
    pub fn justify(mut self, justify: JustifyContent) -> Self {
        self.node.layout.justify = justify;
        self
    }

    #[must_use]
    pub fn wrap(mut self, wrap: FlexWrap) -> Self {
        self.node.layout.wrap = wrap;
        self
    }

    #[must_use]
    pub fn overflow(mut self, overflow: Overflow) -> Self {
        self.node.layout.overflow = overflow;
        self
    }

    /// Removes the node from flow so it can be positioned against its parent.
    #[must_use]
    pub fn absolute(mut self) -> Self {
        self.node.layout.position = Position::Absolute;
        self
    }

    /// Sets the four absolute insets used when the node is out of flow.
    #[must_use]
    pub fn inset(mut self, top: f32, right: f32, bottom: f32, left: f32) -> Self {
        self.node.layout.position = Position::Absolute;
        self.node.layout.inset = Inset::new(top, right, bottom, left);
        self
    }

    /// Positions an out-of-flow node from its top-left corner, leaving the far
    /// edge `auto` so an explicit size is preserved.
    #[must_use]
    pub fn at(mut self, top: f32, left: f32) -> Self {
        self.node.layout.position = Position::Absolute;
        self.node.layout.inset = Inset::at(top, left);
        self
    }

    /// Out-of-flow scroll layer stretched horizontally and shifted vertically by
    /// `top` (which may be negative to shift scrolled content above the viewport).
    #[must_use]
    pub fn scroll_offset(mut self, top: f32) -> Self {
        self.node.layout.position = Position::Absolute;
        self.node.layout.inset = Inset::top_stretch(top);
        self
    }

    /// Out-of-flow full-bleed layer covering the parent's box (dialogs, toasts, menus).
    #[must_use]
    pub fn overlay(mut self) -> Self {
        self.node.layout.position = Position::Absolute;
        self.node.layout.inset = Inset::ZERO;
        self.node.layout.overflow = Overflow::Visible;
        self
    }

    #[must_use]
    pub fn w(mut self, width: f32) -> Self {
        self.node.layout.width = Some(width);
        self
    }

    #[must_use]
    pub fn h(mut self, height: f32) -> Self {
        self.node.layout.height = Some(height);
        self
    }

    #[must_use]
    pub fn min_w(mut self, width: f32) -> Self {
        self.node.layout.min_width = Some(width);
        self
    }

    #[must_use]
    pub fn max_w(mut self, width: f32) -> Self {
        self.node.layout.max_width = Some(width);
        self
    }

    #[must_use]
    pub fn min_h(mut self, height: f32) -> Self {
        self.node.layout.min_height = Some(height);
        self
    }

    #[must_use]
    pub fn max_h(mut self, height: f32) -> Self {
        self.node.layout.max_height = Some(height);
        self
    }

    #[must_use]
    pub fn flex_grow(mut self, grow: f32) -> Self {
        self.node.layout.flex_grow = grow;
        self
    }

    /// Starting size before free space is distributed; `0.0` splits a row evenly.
    #[must_use]
    pub fn flex_basis(mut self, basis: f32) -> Self {
        self.node.layout.flex_basis = Some(basis);
        self
    }

    #[must_use]
    pub fn flex_shrink(mut self, shrink: f32) -> Self {
        self.node.layout.flex_shrink = shrink;
        self
    }

    #[must_use]
    pub fn radius(mut self, radius: f32) -> Self {
        self.node.radius = radius;
        self
    }

    #[must_use]
    pub fn bg(mut self, color: Color) -> Self {
        self.node.bg_color = Some(color);
        self
    }

    #[must_use]
    pub fn fg(mut self, color: Color) -> Self {
        self.node.fg_color = Some(color);
        self
    }

    #[must_use]
    pub fn border(mut self, width: f32, color: Color) -> Self {
        self.node.border_width = width;
        self.node.border_color = color;
        self
    }

    #[must_use]
    pub fn font_size(mut self, size: f32) -> Self {
        self.node.font_size = size;
        self
    }

    /// Weight of the element's text (regular body copy through bold headings).
    #[must_use]
    pub fn font_weight(mut self, weight: FontWeight) -> Self {
        self.node.font_weight = weight;
        self
    }

    /// Soft analytic drop shadow painted behind this element's surface.
    #[must_use]
    pub fn shadow(mut self, shadow: BoxShadow) -> Self {
        self.node.shadow = Some(shadow);
        self
    }

    #[must_use]
    pub fn text_align(mut self, align: TextAlign) -> Self {
        self.node.text_align = align;
        self
    }

    #[must_use]
    pub fn center_vertical(mut self, center: bool) -> Self {
        self.node.center_vertical = center;
        self
    }

    #[must_use]
    pub fn text_wrap(mut self, wrap: bool) -> Self {
        self.node.wrap = wrap;
        self
    }

    /// Sets the element's text content (used by text inputs and labels).
    #[must_use]
    pub fn text_display(mut self, text: &str) -> Self {
        self.node.text = Some(text.to_owned());
        self
    }

    /// Selected byte range of the element's text, highlighted behind the glyphs.
    #[must_use]
    pub fn selection(mut self, selection: Option<(usize, usize)>) -> Self {
        self.node.selection = selection;
        self
    }

    #[must_use]
    pub fn role(mut self, role: SemanticRole) -> Self {
        self.node.role = role;
        self
    }

    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.node.focusable = focusable;
        self
    }

    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.node.focused = focused;
        self
    }

    /// Refuses pointer, keyboard, and assistive input for this control.
    ///
    /// A disabled control never takes focus, never shows hover or press styling,
    /// and never fires a pointer, key, or `AccessClick` activation, so a view
    /// needs no extra guard around it.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.node.disabled = disabled;
        if disabled {
            self.node.focused = false;
        }
        self
    }

    /// Checked state announced for a checkbox, switch, radio option, or tab.
    #[must_use]
    pub fn checked(mut self, checked: bool) -> Self {
        self.node.checked = Some(checked);
        self
    }

    /// Value and bounds of a range control, announced as a numeric value.
    #[must_use]
    pub fn numeric(mut self, value: f64, min: f64, max: f64) -> Self {
        self.node.numeric = Some(NumericValue::between(value, min, max));
        self
    }

    /// Expanded state of a disclosure or menu trigger.
    #[must_use]
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.node.expanded = Some(expanded);
        self
    }

    #[must_use]
    pub fn visible(mut self, visible: bool) -> Self {
        self.node.visible = visible;
        self
    }

    #[must_use]
    pub fn pointer_events(mut self, enabled: bool) -> Self {
        self.node.pointer_events = enabled;
        self
    }

    #[must_use]
    pub fn icon(mut self, kind: IconKind) -> Self {
        self.node.icon = Some(kind);
        self
    }

    /// Attaches an uploaded RGBA8 texture handle to paint inside this element.
    #[must_use]
    pub fn image(mut self, id: ImageId) -> Self {
        self.node.image = Some(id);
        self
    }

    /// Controls how [`El::image`] scales inside this element's laid-out bounds.
    #[must_use]
    pub fn image_fit(mut self, fit: ImageFit) -> Self {
        self.node.image_fit = fit;
        self
    }

    /// Explicit stable identity across rebuilds.
    ///
    /// Two steppers with identical `"+"` labels need distinct keys, and a
    /// reordered list needs a key per row, so reconciliation reuses the right
    /// node instead of matching by position or label string.
    #[must_use]
    pub fn key(mut self, value: impl Hash) -> Self {
        self.node.key = Some(NodeKey::of(value));
        self
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.node.label = Some(label.into());
        self
    }

    /// Routes activation of this control to `App::on_action(action, cx)`.
    ///
    /// A view declares its intent next to the widget; the app owns the reducer,
    /// so no `match label.as_str()` is needed for typed commands.
    #[must_use]
    pub fn action(mut self, action: ActionId) -> Self {
        self.node.action = Some(action);
        self
    }

    #[must_use]
    pub fn child(mut self, child: El) -> Self {
        self.children.push(child);
        self
    }

    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = El>) -> Self {
        self.children.extend(children);
        self
    }

    /// Access to the underlying retained node (advanced styling).
    #[must_use]
    pub fn node(&self) -> &Node {
        &self.node
    }

    /// Turns the view into a reconcilable plan, assigning stable keys.
    ///
    /// An explicit `El::key(..)` is scoped under its parent's key so sibling
    /// containers can reuse the same local key without colliding; anything else
    /// falls back to its parent's key plus its position.
    #[must_use]
    pub fn into_plan(self) -> PlannedNode {
        self.into_plan_at(None, 0)
    }

    fn into_plan_at(mut self, parent: Option<NodeKey>, index: usize) -> PlannedNode {
        let key = match self.node.key {
            Some(local) => NodeKey::scoped(parent, local),
            None => NodeKey::child(parent, index),
        };
        self.node.key = Some(key);
        let children = self
            .children
            .into_iter()
            .enumerate()
            .map(|(child_index, child)| child.into_plan_at(Some(key), child_index))
            .collect();
        PlannedNode {
            node: self.node,
            key,
            children,
        }
    }

    /// Mounts this element subtree into `arena` and returns the root [`NodeId`].
    pub fn mount(self, arena: &mut Arena) -> Result<NodeId, PhaseError> {
        self.into_plan().mount(arena)
    }
}

/// A view element that has not been mounted yet, ready for reconciliation.
#[derive(Debug, Clone)]
pub struct PlannedNode {
    pub node: Node,
    /// Stable identity used to match this element against a live node.
    pub key: NodeKey,
    pub children: Vec<Self>,
}

impl PlannedNode {
    /// Number of nodes this subtree would mount.
    #[must_use]
    pub fn node_count(&self) -> usize {
        1 + self.children.iter().map(Self::node_count).sum::<usize>()
    }

    /// Mounts this subtree as fresh nodes, keeping the planned keys.
    pub fn mount(self, arena: &mut Arena) -> Result<NodeId, PhaseError> {
        let id = arena.insert(self.node)?;
        for child in self.children {
            let child_id = child.mount(arena)?;
            arena.append_child(id, child_id)?;
        }
        Ok(id)
    }
}

impl Default for El {
    fn default() -> Self {
        Self::new()
    }
}

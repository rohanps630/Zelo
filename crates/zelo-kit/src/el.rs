//! Declarative, chained pure-Rust element builder that mounts into the `Arena`.

mod a11y;
mod anchor;
mod conditional;
mod field;
mod interaction;
mod message;
mod plan;
mod text_style;
mod transform;
mod visual;

pub use plan::PlannedNode;

use std::hash::Hash;

use zelo_core::{
    ActionId, AlignItems, AlignSelf, Arena, Color, Direction, Display, Edges, FlexDirection,
    FlexWrap, GridTemplate, GridTrack, IconKind, ImageFit, ImageId, Inset, JustifyContent, Node,
    NodeId, NodeKey, Overflow, PhaseError, Position, SemanticRole, TextAlign,
};

pub use crate::style::Style;

/// Maximum element-tree depth `into_plan`/`mount` will build. Deeper
/// subtrees are truncated (their children dropped) instead of recursing
/// mount/reconcile/emit until the stack overflows — a data-driven nested
/// tree (file explorer, org chart) is exactly the shape that gets deep.
pub const MAX_EL_DEPTH: usize = 512;

/// Declarative, chained pure-Rust UI builder that mounts directly into [`Arena`].
#[derive(Debug, Clone)]
pub struct El {
    node: Node,
    children: Vec<El>,
}

impl Drop for El {
    /// Iterative teardown: dropping a deep tree walks a worklist instead of
    /// recursing one stack frame per level (which overflows around ~10⁴).
    fn drop(&mut self) {
        let mut stack = std::mem::take(&mut self.children);
        while let Some(mut child) = stack.pop() {
            stack.append(&mut child.children);
        }
    }
}

impl El {
    /// Empty element with default styling.
    #[must_use]
    #[track_caller]
    pub fn new() -> Self {
        #[cfg(debug_assertions)]
        let node = {
            let mut node = Node::default();
            node.set_source_location(Some(std::panic::Location::caller()));
            node
        };
        #[cfg(not(debug_assertions))]
        let node = Node::default();
        Self {
            node,
            children: Vec::new(),
        }
    }

    /// Column flex container (the default Zelo layout direction).
    #[must_use]
    #[track_caller]
    pub fn col() -> Self {
        Self::new()
    }

    /// Row flex container.
    #[must_use]
    #[track_caller]
    pub fn row() -> Self {
        Self::new().direction(FlexDirection::Row)
    }

    /// CSS Grid container with the given column tracks and `gap` spacing.
    #[must_use]
    #[track_caller]
    pub fn grid(columns: impl Into<Vec<GridTrack>>) -> Self {
        let mut el = Self::new();
        el.node.layout.display = Display::Grid;
        el.node.layout.grid = Some(GridTemplate::columns(columns));
        el
    }

    /// Text leaf with wrapping and intrinsic measurement enabled.
    #[must_use]
    #[track_caller]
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
    ///
    /// The label never wraps: a button that runs out of width clips its
    /// label instead of spilling a second line outside its fixed height.
    #[must_use]
    #[track_caller]
    pub fn button(label: impl Into<String>) -> Self {
        let s = label.into();
        let mut el = Self::new();
        el.node.role = SemanticRole::Button;
        el.node.wrap = false;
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

    /// Sets the row gap only (column gap falls back to `.gap(..)`, T32d).
    #[must_use]
    pub fn gap_x(mut self, gap: f32) -> Self {
        self.node.layout.gap_x = finite_some(gap);
        self
    }

    /// Sets the column gap only (row gap falls back to `.gap(..)`, T32d).
    #[must_use]
    pub fn gap_y(mut self, gap: f32) -> Self {
        self.node.layout.gap_y = finite_some(gap);
        self
    }

    /// Sets all margin edges (space outside the box, T32a). NaN reads as 0.
    #[must_use]
    pub fn m(mut self, margin: f32) -> Self {
        self.node.layout.margin = Edges::all(finite_or_zero(margin));
        self
    }

    /// Sets horizontal margins (left+right, T32a).
    #[must_use]
    pub fn mx(mut self, margin: f32) -> Self {
        self.node.layout.margin.left = finite_or_zero(margin);
        self.node.layout.margin.right = finite_or_zero(margin);
        self
    }

    /// Sets vertical margins (top+bottom, T32a).
    #[must_use]
    pub fn my(mut self, margin: f32) -> Self {
        self.node.layout.margin.top = finite_or_zero(margin);
        self.node.layout.margin.bottom = finite_or_zero(margin);
        self
    }

    /// Sets each margin edge independently (T32a).
    #[must_use]
    pub fn margin(mut self, margin: Edges) -> Self {
        self.node.layout.margin = Edges {
            left: finite_or_zero(margin.left),
            right: finite_or_zero(margin.right),
            top: finite_or_zero(margin.top),
            bottom: finite_or_zero(margin.bottom),
        };
        self
    }

    /// Width as a fraction of the parent's content width (0.5 = 50%, T32b).
    /// Wins over `.w(..)` when set; NaN is ignored.
    #[must_use]
    pub fn w_pct(mut self, fraction: f32) -> Self {
        self.node.layout.width_pct = finite_some(fraction);
        self
    }

    /// Height as a fraction of the parent's content height (T32b).
    #[must_use]
    pub fn h_pct(mut self, fraction: f32) -> Self {
        self.node.layout.height_pct = finite_some(fraction);
        self
    }

    /// Preferred aspect ratio (width / height, T32c). Non-positive or
    /// NaN values are ignored (the ratio stays unset).
    #[must_use]
    pub fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.node.layout.aspect_ratio = finite_some(ratio).filter(|r| *r > 0.0);
        self
    }

    /// Cross-axis line distribution for wrapping containers (T32e).
    #[must_use]
    pub fn align_content(mut self, align: JustifyContent) -> Self {
        self.node.layout.align_content = Some(align);
        self
    }

    #[must_use]
    pub fn direction(mut self, direction: FlexDirection) -> Self {
        self.node.layout.direction = direction;
        self
    }

    /// Sets text direction for flow mirroring (ADR 0008): `Rtl` reverses
    /// row/grid main-axis flow; padding stays physical.
    #[must_use]
    pub fn text_direction(mut self, direction: Direction) -> Self {
        self.node.layout.text_direction = direction;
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

    /// Paints the outer focus ring (`focus_ring_*` styles) at emission
    /// even when this node does not hold arena focus — for styled
    /// specimens whose focused state is baked into the plan. Live
    /// controls never need this: arena focus drives the ring.
    #[must_use]
    pub fn paint_focus_ring(mut self, paint: bool) -> Self {
        self.node.paint_focus_ring = paint;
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

    /// Appends one child element.
    ///
    /// Identity is by [`NodeKey`]: an explicit `.key(..)`
    /// (scoped under this parent), or — when unkeyed — the child's
    /// *position* among its siblings. Positional identity is the
    /// documented contract for unkeyed children: inserting or removing
    /// an unkeyed sibling shifts every later sibling's identity (focus,
    /// springs, and interaction state follow the slot, not the data).
    /// Dynamic lists whose items can change order or membership must
    /// give each item a stable `.key(..)`.
    #[must_use]
    pub fn child(mut self, child: El) -> Self {
        self.children.push(child);
        self
    }

    /// Appends child elements; see [`El::child`] for the identity contract
    /// (key dynamic lists explicitly or identity follows position).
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

    /// Mounts this element subtree into `arena` and returns the root [`NodeId`].
    pub fn mount(self, arena: &mut Arena) -> Result<NodeId, PhaseError> {
        self.into_plan().mount(arena)
    }
}

pub(crate) fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

fn finite_some(value: f32) -> Option<f32> {
    value.is_finite().then_some(value)
}

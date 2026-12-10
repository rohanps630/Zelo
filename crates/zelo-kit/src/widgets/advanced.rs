//! Advanced stateful widgets: drawers, popovers, context menus, trees,
//! comboboxes, and a colour picker — each a small state struct plus a view
//! function that paints from it, mirroring the rest of the kit.

use zelo_core::{FontWeight, Overflow, Point, Rect, SemanticRole};

#[cfg(test)]
use zelo_core::Color;

use super::menus::{MenuItem, menu};
use crate::{El, InteractionState, Theme};

/// Gap between a popover and the anchor it floats under.
const POPOVER_GAP: f32 = 4.0;
/// Width of the drawer panel.
const DRAWER_WIDTH: f32 = 280.0;
// ---------------------------------------------------------------------------
// Drawer / sheet

/// Open state of a slide-over drawer panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DrawerState {
    open: bool,
    title: &'static str,
}

impl DrawerState {
    #[must_use]
    pub const fn new(title: &'static str) -> Self {
        Self { open: false, title }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    #[must_use]
    pub const fn title(&self) -> &'static str {
        self.title
    }

    pub fn open(&mut self) -> bool {
        let changed = !self.open;
        self.open = true;
        changed
    }

    pub fn close(&mut self) -> bool {
        let changed = self.open;
        self.open = false;
        changed
    }

    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.open
    }
}

/// Full-height slide-over panel pinned to the left edge (a "sheet" when the
/// app anchors it differently). Closed drawers mount nothing.
#[must_use]
pub fn drawer(theme: &Theme, state: &DrawerState, body: El) -> El {
    if !state.is_open() {
        return El::new().w(0.0).h(0.0).pointer_events(false);
    }
    crate::row().overlay().gap(0.0).children([
        crate::col()
            .role(SemanticRole::Dialog)
            .label(state.title())
            .w(DRAWER_WIDTH)
            .p(theme.space_lg)
            .gap(theme.space_md)
            .bg(theme.surface_elevated)
            .border(theme.border_hairline, theme.border)
            .shadow(theme.shadow_lg)
            .overflow(Overflow::Hidden)
            .children([
                crate::text(state.title())
                    .font_size(theme.font_lg)
                    .font_weight(FontWeight::SemiBold)
                    .fg(theme.text),
                body,
            ])
            .flex_shrink(0.0),
        El::new().flex_grow(1.0).bg(theme.scrim),
    ])
}

// ---------------------------------------------------------------------------
// Popover

/// Open state of an anchored popover panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PopoverState {
    open: bool,
}

impl PopoverState {
    #[must_use]
    pub const fn new() -> Self {
        Self { open: false }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.open
    }

    pub fn close(&mut self) -> bool {
        let changed = self.open;
        self.open = false;
        changed
    }
}

/// Anchored floating panel shown while `state` is open (mounts nothing when
/// closed). The app positions it with the returned out-of-flow layer.
#[must_use]
pub fn popover(theme: &Theme, anchor: Rect, state: &PopoverState, content: El) -> El {
    popover_with_label(theme, anchor, state, "Popover", content)
}

/// [`popover`] with an overridable accessible label. The panel uses the
/// non-trapping `Popover` role: it never becomes a Tab scope and is
/// never announced modal (T28g).
#[must_use]
pub fn popover_with_label(
    theme: &Theme,
    anchor: Rect,
    state: &PopoverState,
    label: &str,
    content: El,
) -> El {
    if !state.is_open() {
        return El::new().w(0.0).h(0.0).pointer_events(false);
    }
    crate::col()
        .role(SemanticRole::Popover)
        .label(label)
        .at(anchor.bottom() + POPOVER_GAP, anchor.x)
        .p(theme.space_md)
        .gap(theme.space_sm)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .shadow(theme.shadow_lg)
        .overflow(Overflow::Hidden)
        .child(content)
}

// ---------------------------------------------------------------------------
// Context menu

/// Open position of a right-click context menu.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ContextMenuState {
    position: Option<Point>,
}

impl ContextMenuState {
    #[must_use]
    pub const fn new() -> Self {
        Self { position: None }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.position.is_some()
    }

    #[must_use]
    pub const fn position(&self) -> Option<Point> {
        self.position
    }

    pub fn open_at(&mut self, position: Point) -> bool {
        let changed = self.position != Some(position);
        self.position = Some(position);
        changed
    }

    pub fn close(&mut self) -> bool {
        self.position.take().is_some()
    }
}

/// Command menu floating at the position recorded in `state`.
#[must_use]
pub fn context_menu(
    theme: &Theme,
    items: &[MenuItem<'_>],
    state: &ContextMenuState,
    interaction: impl Fn(&str) -> InteractionState,
) -> El {
    let Some(position) = state.position() else {
        return El::new().w(0.0).h(0.0).pointer_events(false);
    };
    menu(theme, items, interaction).at(position.y, position.x)
}

// ---------------------------------------------------------------------------
// Tree

// ---------------------------------------------------------------------------
// Combobox

/// Combobox state: open panel plus the chosen option index.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ComboboxState {
    open: bool,
    selected: Option<usize>,
}

impl ComboboxState {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            open: false,
            selected: None,
        }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    #[must_use]
    pub const fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.open
    }

    /// Chooses `index` and closes the panel.
    pub fn choose(&mut self, index: usize) -> bool {
        let changed = self.selected != Some(index) || self.open;
        self.selected = Some(index);
        self.open = false;
        changed
    }
}

/// Select field with an in-flow option panel while open; filtering is the
/// app's `TextEdit` query applied before calling this.
#[must_use]
pub fn combobox(
    theme: &Theme,
    options: &[&str],
    state: &ComboboxState,
    interaction: InteractionState,
) -> El {
    combobox_styled(
        theme,
        "Choose an option",
        options,
        220.0,
        state,
        interaction,
        |_| InteractionState::IDLE,
    )
}

/// [`combobox`] with a custom placeholder, menu width, and per-option
/// interaction states (hover/press/focus paint on the popup rows).
#[must_use]
pub fn combobox_styled(
    theme: &Theme,
    placeholder: &str,
    options: &[&str],
    width: f32,
    state: &ComboboxState,
    interaction: InteractionState,
    option_interaction: impl Fn(&str) -> InteractionState,
) -> El {
    let selected = state
        .selected()
        .and_then(|index| options.get(index).copied());
    let field =
        super::select::select(theme, placeholder, selected, interaction).expanded(state.is_open());
    let mut column = crate::col()
        .role(SemanticRole::Container)
        .gap(theme.space_xs)
        .child(field);
    if state.is_open() {
        column = column.child(super::select::select_menu(
            theme,
            options,
            selected,
            width,
            option_interaction,
        ));
    }
    column
}

// ---------------------------------------------------------------------------
// Colour picker

#[cfg(test)]
mod tests {
    use super::super::{ColorPickerState, TreeNode, TreeState, color_picker, tree};
    use super::*;
    use crate::col;
    use zelo_core::{Arena, FramePhase, Node, Size, compute_layout};

    fn mount(el: El) -> Result<Arena, zelo_core::PhaseError> {
        let mut arena = Arena::new();
        let root = el.w(480.0).h(480.0).mount(&mut arena)?;
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(480.0, 480.0))?;
        Ok(arena)
    }

    #[test]
    fn hsv_round_trips_through_rgb() {
        for color in [
            Color::rgb(255, 0, 0),
            Color::rgb(0, 200, 40),
            Color::rgb(30, 60, 240),
            Color::rgb(128, 128, 128),
        ] {
            let state = ColorPickerState::new(color);
            assert_eq!(state.color(), color, "{color:?} round-trips");
        }
        let mut picker = ColorPickerState::new(Color::rgb(255, 0, 0));
        assert!(picker.set_hue(120.0));
        assert_eq!(picker.color(), Color::rgb(0, 255, 0));
    }

    #[test]
    fn tree_state_toggles_expansion_by_path() {
        let mut state = TreeState::new();
        assert!(!state.is_expanded(&[0]));
        assert!(state.toggle(&[0]));
        assert!(state.is_expanded(&[0]));
        assert!(!state.toggle(&[0]));
    }

    fn by_label<'a>(arena: &'a Arena, label: &str) -> Option<&'a Node> {
        arena
            .iter()
            .find(|(_, node)| node.label.as_deref() == Some(label))
            .map(|(_, node)| node)
    }

    #[test]
    fn advanced_widgets_carry_state_position_and_visibility()
    -> Result<(), Box<dyn std::error::Error>> {
        let theme = Theme::dark();

        // Drawer: closed mounts no dialog; open mounts one titled "Settings".
        let closed = DrawerState::new("Settings");
        let arena = mount(drawer(&theme, &closed, crate::text("Body")))?;
        assert!(
            by_label(&arena, "Settings").is_none(),
            "closed drawer mounts nothing"
        );
        let mut opened = DrawerState::new("Settings");
        opened.open();
        let arena = mount(drawer(&theme, &opened, crate::text("Body")))?;
        assert!(
            by_label(&arena, "Settings").is_some(),
            "open drawer mounts its title"
        );

        // Popover floats 4px below its anchor.
        let mut popover_state = PopoverState::new();
        popover_state.toggle();
        let anchor = Rect::new(10.0, 10.0, 80.0, 30.0);
        let arena = mount(popover(&theme, anchor, &popover_state, crate::text("Hi")))?;
        let panel = by_label(&arena, "Popover").ok_or("popover panel")?;
        assert!(
            (panel.bounds.y - (anchor.bottom() + 4.0)).abs() < 0.01,
            "popover sits below the anchor: {:?}",
            panel.bounds
        );

        // Context menu lands exactly on its recorded position.
        let mut menu_state = ContextMenuState::new();
        menu_state.open_at(Point::new(40.0, 60.0));
        let arena = mount(context_menu(
            &theme,
            &[MenuItem::new("Cut")],
            &menu_state,
            |_| InteractionState::IDLE,
        ))?;
        let menu_node = arena
            .iter()
            .find(|(_, node)| node.role == SemanticRole::Menu)
            .map(|(_, node)| node)
            .ok_or("context menu panel")?;
        assert_eq!((menu_node.bounds.x, menu_node.bounds.y), (40.0, 60.0));

        // Tree: collapsed hides children; expanded shows them indented, and
        // only branch rows announce expanded.
        let roots = vec![TreeNode::with_children(
            "src",
            vec![TreeNode::new("main.rs")],
        )];
        let arena = mount(tree(&theme, &roots, &TreeState::new(), |_| {
            InteractionState::IDLE
        }))?;
        assert!(by_label(&arena, "main.rs").is_none());
        let mut expanded = TreeState::new();
        expanded.expand(&[0]);
        let arena = mount(tree(&theme, &roots, &expanded, |_| InteractionState::IDLE))?;
        let src = by_label(&arena, "src").ok_or("src row")?;
        assert_eq!(src.expanded, Some(true));
        let leaf = by_label(&arena, "main.rs").ok_or("leaf row")?;
        assert_eq!(leaf.expanded, None, "leaves leave expanded unset");
        let text_x = |label: &str| {
            arena
                .iter()
                .find(|(_, node)| node.text.as_deref() == Some(label))
                .map(|(_, node)| node.bounds.x)
                .unwrap_or(0.0)
        };
        assert!(
            text_x("main.rs") > text_x("src"),
            "children indent past parents"
        );

        // Combobox: closed shows no options; open shows them; choose closes.
        let mut combo = ComboboxState::new();
        assert!(!combo.is_open());
        combo.toggle();
        let arena = mount(combobox(
            &theme,
            &["Alpha", "Beta"],
            &combo,
            InteractionState::IDLE,
        ))?;
        assert!(
            by_label(&arena, "Beta").is_some(),
            "open combobox lists options"
        );
        assert!(combo.choose(1));
        assert_eq!(combo.selected(), Some(1));
        assert!(!combo.is_open());

        // Colour picker shows the hex of its current colour.
        let arena = mount(color_picker(
            &theme,
            "Tint",
            &ColorPickerState::new(Color::rgb(240, 80, 40)),
            180.0,
            InteractionState::IDLE,
        ))?;
        assert!(
            arena
                .iter()
                .any(|(_, node)| node.text.as_deref() == Some("#F05028")),
            "hex caption shows the current colour"
        );
        Ok(())
    }

    #[test]
    fn advanced_widgets_mount_cleanly() -> Result<(), zelo_core::PhaseError> {
        let theme = Theme::dark();
        let mut drawer_state = DrawerState::new("Settings");
        drawer_state.open();
        let mut popover_state = PopoverState::new();
        popover_state.toggle();
        let mut menu_state = ContextMenuState::new();
        menu_state.open_at(Point::new(40.0, 40.0));
        let roots = vec![TreeNode::with_children(
            "src",
            vec![TreeNode::new("main.rs"), TreeNode::new("lib.rs")],
        )];
        let mut tree_state = TreeState::new();
        tree_state.expand(&[0]);
        let arena = mount(col().children([
            drawer(&theme, &drawer_state, crate::text("Body")),
            popover(
                &theme,
                Rect::new(10.0, 10.0, 80.0, 30.0),
                &popover_state,
                crate::text("Hi"),
            ),
            context_menu(
                &theme,
                &[MenuItem::new("Cut"), MenuItem::new("Copy")],
                &menu_state,
                |_| InteractionState::IDLE,
            ),
            tree(&theme, &roots, &tree_state, |_| InteractionState::IDLE),
            combobox(
                &theme,
                &["Alpha", "Beta"],
                &ComboboxState::default(),
                InteractionState::IDLE,
            ),
            color_picker(
                &theme,
                "Tint",
                &ColorPickerState::new(Color::rgb(240, 80, 40)),
                180.0,
                InteractionState::IDLE,
            ),
        ]))?;
        assert!(arena.len() > 15, "every widget mounted: {}", arena.len());
        Ok(())
    }
}

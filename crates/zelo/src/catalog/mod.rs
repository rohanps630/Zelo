//! CPUI-style component catalog: a grouped sidebar, a `Primary+K` command
//! palette, and one dedicated template page for every core widget Zelo
//! ships (`PageId::ALL`), on the real CPU runtime. See
//! `docs/CATALOG_DESIGN.md` for the rebuild design.
//!
//! The catalog is opt-in (`features = ["catalog"]`), so a consumer never links demo
//! code. It replaces the v0.2 window-wide gallery with the shape a desktop
//! component catalog really has: a resizable sidebar, a scrollable stage, one page
//! per component, and a `⌘K` / `Ctrl+K` filter over the whole set.
//!
//! Every interaction goes through the runtime. Presses and releases resolve by
//! `NodeKey`, keyboard and assistive activation arrive as
//! [`AppEvent::Activate`], and the catalog keeps no hover snapshot of its own: it
//! reads `Cx::state_of` and lets the runtime own hover, press, and focus.

mod events;
mod labels;
mod metrics;
mod page;
mod pages;
mod palette;
mod platform;
mod playground;
mod shell;
mod stage;
mod state;
mod template;
mod text_input;
mod util;
mod worker;

pub use page::{Category, PageId};
use playground::{BUTTON_VARIANT_NAMES, BUTTON_VARIANTS};
pub use worker::CatalogJob;

use zelo_core::Color;
use zelo_core::{
    ActionId, ImageFit, ImageId, Key, KeyChord, NodeKey, Point, Rect, SpringConfig, SpringTrack,
};
use zelo_kit::{
    AccordionState, CollapsibleState, ColorPickerState, ComboboxState, ContextMenuState,
    DrawerState, El, MenuItem, NumberInputState, OverlayHost, PopoverState, RangeSliderState,
    ScrollState, SplitState, TableState, TextEdit, Theme, TreeState, VirtualList, col,
};

use crate::app::{App, AppEvent, Cx, Update, WorkerMessage};

use metrics::Metrics;
use state::{gradient_rgba, scroll_content_height, table_rows};
use util::{MARK_PNG, focus_label, rebuild_if};
use worker::WorkerDemo;

/// Action that moves focus into the sidebar filter (`⌘K`, `Ctrl+K` elsewhere).
const FOCUS_SEARCH: ActionId = ActionId::new("catalog.focus-search");
/// Action that navigates back in page history (`Primary+[`).
const NAV_BACK: ActionId = ActionId::new("catalog.nav-back");
/// Action that navigates forward in page history (`Primary+]`).
const NAV_FORWARD: ActionId = ActionId::new("catalog.nav-forward");

/// Rows in the virtualized list page.
pub(super) const LIST_ROWS: usize = 100_000;
/// Logical height of one virtualized row.
pub(super) const LIST_ROW_H: f32 = 24.0;
/// Height of the list's clipping viewport.
pub(super) const LIST_VIEW_H: f32 = 260.0;

/// Rows the scroll-view page holds.
pub(super) const SCROLL_ROWS: usize = 14;
/// Height of one scroll-view row.
pub(super) const SCROLL_ROW_H: f32 = 26.0;
/// Height of the scroll-view viewport.
pub(super) const SCROLL_VIEW_H: f32 = 168.0;

/// Vertical gap between a trigger and the overlay it opens.
pub(super) const OVERLAY_GAP: f32 = 2.0;
/// Height of one option inside a select panel.
const SELECT_OPTION_H: f32 = 30.0;
/// Height of one command row inside a menu panel.
const MENU_ROW_H: f32 = 28.0;
/// Padding a menu or select panel adds around its rows.
const PANEL_PAD: f32 = 4.0;
/// Gap a panel leaves between two rows.
const PANEL_GAP: f32 = 2.0;

/// Side of the in-memory RGBA8 gradient the image page uploads.
const RGBA_SIZE: u32 = 8;

/// Commands the overlays page's menu offers, shared by the reducer that runs them.
pub(super) const MENU_ITEMS: [MenuItem<'static>; 5] = [
    MenuItem::new("Duplicate").shortcut("⌘D"),
    MenuItem::new("Rename").shortcut("⌘R"),
    MenuItem::divider(),
    MenuItem::new("Delete").shortcut("⌫").destructive(),
    MenuItem::new("Archive").disabled(),
];

/// What the pointer is currently dragging, so a move event knows what to update.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Drag {
    /// Nothing is held.
    #[default]
    None,
    Slider,
    CodeResize,
    SplitOuter,
    SplitInner,
    SplitSidebar,
    PageScrollbar,
    SidebarScrollbar,
    ScrollViewBar,
}

/// The Zelo component catalog application.
#[derive(Debug)]
pub struct Catalog {
    dark: bool,
    page: PageId,
    filter: TextEdit,
    sidebar_open: bool,
    split: SplitState,
    sidebar_scroll: ScrollState,
    stage_scroll: ScrollState,
    metrics: Metrics,
    last_focus: Option<NodeKey>,
    nav_query: Option<String>,
    nav_cache: Vec<(Category, Vec<PageId>)>,
    drag: Drag,
    drag_rect: Rect,
    last_pointer: Point,
    clicks: u32,
    toggle_on: bool,
    switch_on: bool,
    switch_spring: SpringTrack,
    checked: bool,
    radio: usize,
    slider: f32,
    input: TextEdit,
    area: TextEdit,
    select_open: bool,
    select_anchor: Rect,
    selected_option: Option<usize>,
    menu_open: bool,
    menu_anchor: Rect,
    tooltip: bool,
    tooltip_anchor: Rect,
    dialog_open: bool,
    toast: Option<String>,
    image_png: Option<ImageId>,
    image_rgba: Option<ImageId>,
    image_fit: ImageFit,
    progress: f32,
    tab: usize,
    list: VirtualList,
    table: TableState,
    table_rows: Vec<Vec<String>>,
    scroll_view: ScrollState,
    split_outer: SplitState,
    split_inner: SplitState,
    worker: WorkerDemo,
    overlays: OverlayHost,
    stateful_collapsible: CollapsibleState,
    stateful_accordion: AccordionState,
    stateful_number: NumberInputState,
    stateful_number_edit: TextEdit,
    stateful_range: RangeSliderState,
    stateful_combobox: ComboboxState,
    stateful_tree: TreeState,
    stateful_color: ColorPickerState,
    history_back: Vec<PageId>,
    history_forward: Vec<PageId>,
    btn_variant: usize,
    btn_disabled: bool,
    btn_text: TextEdit,
    drawer: DrawerState,
    popover: PopoverState,
    popover_anchor: Rect,
    context_menu: ContextMenuState,
    context_anchor: Rect,
    pg_sample: TextEdit,
    pg_badge: TextEdit,
    badge_accent: bool,
    pg_toast: TextEdit,
    pg_disabled: bool,
    divider_vertical: bool,
    tooltip_hint_text: String,
    scroll_demo: ScrollState,
    ov_name: TextEdit,
    ov_email: TextEdit,
    ov_name_err: Option<String>,
    ov_email_err: Option<String>,
    ov_notify: bool,
    /// Template accessibility-panel state (see `template::A11yPanel`).
    a11y: template::A11yPanel,
    /// Last snippet a template page rendered; the Copy handler reads it.
    copy_snippet: String,
    /// Total `view()` calls (perf tests measure hover rebuilds with it).
    view_calls: u32,
    code_panel: template::CodePanel,
    /// (height, pointer-y) captured when a code-panel resize drag starts.
    code_drag_start: (f32, f32),
    palette_open: bool,
    palette_query: TextEdit,
    palette_active: usize,
    pending_palette_focus: bool,
    recent_pages: Vec<PageId>,
}

impl Catalog {
    /// Catalog on the dark ramp, showing the overview.
    #[must_use]
    pub fn new() -> Self {
        Self::with_page(PageId::Overview, true)
    }

    /// Catalog on the dark ramp when `dark`, else on the light one.
    #[must_use]
    pub fn with_theme(dark: bool) -> Self {
        Self::with_page(PageId::Overview, dark)
    }

    /// Catalog opened straight onto `page`, which `zelo check` uses to sweep
    /// every page without scripting a click for each one.
    #[must_use]
    pub fn with_page(page: PageId, dark: bool) -> Self {
        let mut list = VirtualList::new(LIST_ROWS, LIST_ROW_H).with_overscan(3);
        list.set_viewport_height(LIST_VIEW_H);
        Self {
            dark,
            page,
            filter: TextEdit::single_line().with_placeholder(labels::FILTER),
            sidebar_open: false,
            split: SplitState::new(0.3).with_bounds(0.2, 0.45),
            sidebar_scroll: ScrollState::new(0.0),
            stage_scroll: ScrollState::new(0.0),
            metrics: Metrics::default(),
            last_focus: None,
            nav_query: None,
            nav_cache: Vec::new(),
            drag: Drag::None,
            drag_rect: Rect::ZERO,
            last_pointer: Point::ZERO,
            clicks: 0,
            toggle_on: false,
            switch_on: false,
            switch_spring: SpringTrack::new(0.0, SpringConfig::SNAPPY),
            checked: true,
            radio: 0,
            slider: 0.62,
            input: TextEdit::single_line().with_placeholder(labels::INPUT),
            area: TextEdit::multiline().with_placeholder(labels::AREA),
            select_open: false,
            select_anchor: Rect::ZERO,
            selected_option: None,
            menu_open: false,
            menu_anchor: Rect::ZERO,
            tooltip: false,
            tooltip_anchor: Rect::ZERO,
            dialog_open: false,
            toast: None,
            image_png: None,
            image_rgba: None,
            image_fit: ImageFit::Cover,
            progress: 0.62,
            tab: 0,
            list,
            table: TableState::new(),
            table_rows: table_rows(),
            scroll_view: ScrollState::new(scroll_content_height()),
            scroll_demo: ScrollState::new(220.0),
            ov_name: TextEdit::single_line().with_placeholder(labels::OV_NAME),
            ov_email: TextEdit::single_line().with_placeholder(labels::OV_EMAIL),
            ov_name_err: None,
            ov_email_err: None,
            ov_notify: true,
            split_outer: SplitState::new(0.55).with_bounds(0.2, 0.8),
            split_inner: SplitState::new(0.5).with_bounds(0.15, 0.85),
            worker: WorkerDemo::default(),
            overlays: OverlayHost::new(),
            stateful_collapsible: CollapsibleState::new(true),
            stateful_accordion: AccordionState::new(2),
            stateful_number: NumberInputState::new(2.0, 0.0, 9.0, 1.0),
            stateful_number_edit: TextEdit::single_line()
                .with_placeholder(labels::STATEFUL_NUMBER)
                .with_text("2"),
            stateful_range: RangeSliderState::new(40.0, 0.0, 100.0, 1.0),
            stateful_combobox: ComboboxState::default(),
            stateful_tree: TreeState::new(),
            stateful_color: ColorPickerState::new(Color::rgb(40, 120, 240)),
            history_back: Vec::new(),
            history_forward: Vec::new(),
            btn_variant: 0,
            btn_disabled: false,
            btn_text: TextEdit::single_line()
                .with_placeholder(labels::BUTTON_TEXT_FIELD)
                .with_text("Save changes"),
            drawer: DrawerState::new("Settings"),
            popover: PopoverState::new(),
            popover_anchor: Rect::ZERO,
            context_menu: ContextMenuState::new(),
            context_anchor: Rect::ZERO,
            pg_sample: TextEdit::single_line()
                .with_placeholder(labels::SAMPLE_TEXT)
                .with_text("Zelo paints every glyph on the CPU"),
            pg_badge: TextEdit::single_line()
                .with_placeholder(labels::BADGE_TEXT)
                .with_text("new"),
            badge_accent: true,
            pg_toast: TextEdit::single_line().with_placeholder(labels::TOAST_MSG),
            pg_disabled: false,
            divider_vertical: false,
            tooltip_hint_text: labels::TOOLTIP_HINT.to_owned(),
            a11y: template::A11yPanel {
                role: "—".to_owned(),
                state: "—".to_owned(),
                stale: true,
                ..template::A11yPanel::default()
            },
            copy_snippet: String::new(),
            view_calls: 0,
            code_panel: template::CodePanel::default(),
            code_drag_start: (0.0, 0.0),
            palette_open: false,
            palette_query: TextEdit::single_line().with_placeholder(labels::PALETTE_FIELD),
            palette_active: 0,
            pending_palette_focus: false,
            recent_pages: Vec::new(),
        }
    }

    /// The page currently on the stage.
    #[must_use]
    pub fn page(&self) -> PageId {
        self.page
    }

    /// True when the catalog is on the dark ramp.
    #[must_use]
    pub fn is_dark(&self) -> bool {
        self.dark
    }

    /// Opens `page`, resetting the stage scroll; `true` when the page changed.
    ///
    /// A user navigation pushes the previous page onto the back stack and
    /// clears the forward stack. Programmatic sweeps (`zelo check`) call
    /// this too, which only grows the (invisible-to-them) history.
    pub fn open_page(&mut self, page: PageId) -> bool {
        let changed = self.page != page;
        if changed {
            self.history_back.push(self.page);
            self.history_forward.clear();
        }
        self.show_page(page)
    }

    /// Moves to an already-decided `page` without touching history.
    fn show_page(&mut self, page: PageId) -> bool {
        self.a11y.arm();
        self.a11y.blank();
        if self.page != page {
            self.recent_pages.retain(|recent| *recent != page);
            self.recent_pages.insert(0, page);
            self.recent_pages.truncate(5);
        }
        self.drag = Drag::None;
        self.tooltip = false;
        self.sidebar_open = false;
        let changed = self.page != page;
        self.page = page;
        let scrolled = self.stage_scroll.scroll_to_start();
        changed || scrolled
    }

    /// How many times `view()` has run (perf measurement).
    #[must_use]
    pub fn view_calls(&self) -> u32 {
        self.view_calls
    }

    /// Query the sidebar filter currently holds.
    #[must_use]
    pub fn filter_query(&self) -> &str {
        self.filter.text()
    }

    fn theme(&self) -> Theme {
        if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        }
    }

    /// Label of the theme toggle: the mode it switches to.
    fn theme_label(&self) -> &'static str {
        if self.dark {
            labels::THEME_LIGHT
        } else {
            labels::THEME_DARK
        }
    }
}

impl Default for Catalog {
    fn default() -> Self {
        Self::new()
    }
}

impl App for Catalog {
    fn init(&mut self, cx: &mut Cx<'_>) {
        cx.keymap
            .bind(None, KeyChord::primary(Key::Character('k')), FOCUS_SEARCH);
        cx.keymap
            .bind(None, KeyChord::primary(Key::Character('[')), NAV_BACK);
        cx.keymap
            .bind(None, KeyChord::primary(Key::Character(']')), NAV_FORWARD);
        self.image_rgba = cx.insert_image_rgba(RGBA_SIZE, RGBA_SIZE, gradient_rgba());
        self.image_png = cx.insert_image_png(MARK_PNG).ok();
    }

    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        self.view_calls = self.view_calls.saturating_add(1);
        let theme = self.theme();
        let metrics = Metrics::compute(cx.viewport, self.split.ratio(), &theme);
        self.metrics = metrics;
        self.ensure_focus_visible(cx);
        let page = pages::page(self, &theme, cx, &metrics);
        let body = self.body(&theme, cx, page, &metrics);
        let header = self.top_bar(&theme, cx, &metrics);
        let root = col()
            .w(metrics.width)
            .h(metrics.height)
            .gap(0.0)
            .bg(theme.bg)
            .overflow(zelo_core::Overflow::Hidden)
            .child(header)
            .child(body);
        self.top_layers(root, &theme, cx, &metrics)
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        self.handle_event(event, cx)
    }

    fn on_action(&mut self, action: ActionId, cx: &mut Cx<'_>) -> Update {
        if action == NAV_BACK {
            return rebuild_if(self.go_back());
        }
        if action == NAV_FORWARD {
            return rebuild_if(self.go_forward());
        }
        if action != FOCUS_SEARCH {
            return Update::None;
        }
        // Primary+K opens the command palette (recent pages first).
        self.palette_open = true;
        self.palette_active = 0;
        self.pending_palette_focus = true;
        if focus_label(cx, labels::PALETTE_FIELD) {
            self.palette_query.select_all();
            self.pending_palette_focus = false;
        }
        Update::Rebuild
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        let Ok(job) = message.downcast::<CatalogJob>() else {
            return Update::None;
        };
        rebuild_if(self.worker.apply(*job))
    }

    fn on_tick(&mut self, dt_secs: f32, cx: &mut Cx<'_>) -> Update {
        let mut update = Update::None;
        // Accessibility panel: armed by navigation/props changes. The
        // first armed frame only keeps the loop alive (the arena still
        // holds the pre-change tree); the second recomputes the panel
        // from the tree the previous frame mounted and rebuilds once so
        // the new words paint. Frontends that sleep when idle therefore
        // still converge — a view-side fix-up frame might never run.
        if self.a11y.stale {
            // Fast path (initial mount): the arena already holds this
            // page's tree and its words differ from the blank panel, so
            // one frame suffices. The guard frame below is only needed
            // when the arena may still hold the *previous* tree (words
            // equal to the panel's), where computing now would freeze
            // stale values in.
            let computed = self
                .a11y
                .query
                .clone()
                .map(|label| template::read_panel(cx, &label));
            let differs = computed.as_ref().is_some_and(|(role, state)| {
                (role != "—" || state != "—")
                    && (role != &self.a11y.role || state != &self.a11y.state)
            });
            if self.a11y.second || differs {
                if let Some((role, state)) = computed {
                    self.a11y.role = role;
                    self.a11y.state = state;
                }
                self.a11y.stale = false;
                self.a11y.second = false;
            } else {
                self.a11y.second = true;
            }
            update = Update::Rebuild;
        }
        if !self.switch_spring.is_settled() {
            // Snap the spring's sub-pixel velocity tail: at 120Hz the
            // last 1% of travel takes most of a second to formally
            // settle, repainting the thumb invisibly meanwhile and
            // defeating quiescence waits. Within 1% (~0.2px of track
            // travel) is visually at rest.
            if (self.switch_spring.target - self.switch_spring.value).abs() <= 0.01 {
                self.switch_spring.value = self.switch_spring.target;
                self.switch_spring.velocity = 0.0;
            } else {
                let _ = self.switch_spring.step(dt_secs);
            }
            update = Update::Rebuild;
        }
        // Stage scroll range: the content height is measured from the
        // previous frame's bounds in `view`, so after a page switch (or
        // resize) the stored range is stale — possibly 0, which would
        // swallow the first wheel events entirely now that hovering no
        // longer rebuilds. One extra rebuild once layout settles
        // re-measures and converges.
        if cx
            .bounds_of(labels::PAGE_CONTENT)
            .is_some_and(|rect| (rect.height - self.stage_scroll.content_height()).abs() > 0.5)
        {
            update = Update::Rebuild;
        }
        if self.pending_palette_focus {
            // Keep spending rebuilds until the field exists to focus:
            // the palette mounts in this frame's rebuild, and a frontend
            // that sleeps when idle would otherwise never pump the frame
            // that lands focus (typing would go nowhere on web).
            if focus_label(cx, labels::PALETTE_FIELD) {
                self.palette_query.select_all();
                self.pending_palette_focus = false;
            }
            update = Update::Rebuild;
        }
        update
    }

    fn background(&self) -> zelo_core::Color {
        self.theme().bg
    }

    fn title(&self) -> Option<String> {
        Some(format!("Zelo Catalog — {}", self.page.title()))
    }
}

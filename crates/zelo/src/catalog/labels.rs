//! Semantic labels of every catalog control, in one place.
//!
//! A label is the catalog's interaction identity: `Cx::state_of(label)` reads the
//! runtime's hover/press/focus snapshot by label, and the headless harness clicks
//! a control by the label it paints. Two controls may therefore never share one,
//! so every label below is unique across the whole catalog — including the
//! sidebar, which would otherwise collide with a page titled like its widget.

/// Sidebar search field. Doubles as the field's semantic label.
pub(super) const FILTER: &str = "Filter components…";
/// Command palette search field.
pub(super) const PALETTE_FIELD: &str = "Search components…";
/// Top-bar search trigger that opens the palette (distinct from the
/// palette field's own label so focus lookup stays unambiguous).
pub(super) const OPEN_PALETTE: &str = "Open command palette";
/// Single-line demo input on the text-field page.
pub(super) const INPUT: &str = "Type your name…";
/// Multi-line demo textarea on the text-field page.
pub(super) const AREA: &str = "Write something longer…";
/// Label of the stage's scrollable content column, used to measure its height.
pub(super) const PAGE_CONTENT: &str = "Page content";
/// Draggable scrollbar of the component stage.
pub(super) const PAGE_SCROLLBAR: &str = "Page scrollbar";
/// Draggable scrollbar of the sidebar's page list.
pub(super) const SIDEBAR_SCROLLBAR: &str = "Sidebar scrollbar";
/// Divider handle between the sidebar and the stage.
pub(super) const SIDEBAR_DIVIDER: &str = "Sidebar divider";
/// Compact-viewport button that shows or hides the page list.
pub(super) const COMPONENTS: &str = "Components";
/// Accessible name of the sidebar page list (Phase 6, J2). Distinct from
/// [`COMPONENTS`] so the compact toggle and the list never share a label.
pub(super) const PAGE_LIST: &str = "Pages";

/// Theme toggle: the mode it switches to.
pub(super) const THEME_DARK: &str = "Dark";
/// Theme toggle: the mode it switches to.
pub(super) const THEME_LIGHT: &str = "Light";

/// The slider page's range control.
pub(super) const SLIDER: &str = "Volume";
/// The scroll-view page's draggable scrollbar.
pub(super) const SCROLL_VIEW_BAR: &str = "Scroll view scrollbar";
/// The scroll-view page's clipping viewport, used to route wheel scrolling.
pub(super) const SCROLL_VIEW: &str = "Scroll view box";
/// The split-pane page's outer horizontal handle.
pub(super) const SPLIT_OUTER: &str = "Outer split";
/// The split-pane page's nested vertical handle.
pub(super) const SPLIT_INNER: &str = "Inner split";
/// The virtualized list's viewport, used to route wheel scrolling.
pub(super) const VIRTUAL_LIST: &str = "Virtual list";
/// The virtualized list page's draggable scrollbar (Phase 4, C6).
pub(super) const LIST_SCROLLBAR: &str = "Virtual list scrollbar";
/// The data table, used to route wheel scrolling.
pub(super) const TABLE: &str = "Data table";

/// Options of the select page's dropdown.
pub(super) const SELECT_OPTIONS: [&str; 3] = ["Alpha", "Beta", "Gamma"];

/// Stateful page: number-input label (steppers append increase/decrease).
pub(super) const STATEFUL_NUMBER: &str = "Quantity";
/// Stateful page: range-slider label.
pub(super) const STATEFUL_RANGE: &str = "Range";
/// Stateful page: color-picker hue slider label (the picker's own label).
pub(super) const STATEFUL_COLOR: &str = "Hue";
/// Colour Picker saturation slider (Phase 5, F3; the kit slider's label).
pub(super) const SATURATION: &str = "Saturation";
/// Colour Picker value slider (Phase 5, F3; the kit slider's label).
/// `stage::prop` rows named "Value" elsewhere paint text only — they
/// carry no node label and never take focus.
pub(super) const VALUE: &str = "Value";
/// Stateful page: combobox placeholder.
pub(super) const STATEFUL_COMBO_PLACEHOLDER: &str = "Pick a framework";
/// Stateful page: combobox options.
pub(super) const STATEFUL_COMBO_OPTIONS: [&str; 4] = ["egui", "iced", "Slint", "GPUI"];
/// Placeholder of the select field while nothing is chosen.
pub(super) const SELECT_PLACEHOLDER: &str = "Choose an option";
/// Options of the segmented tab strip on the card page.
pub(super) const TABS: [&str; 3] = ["Preview", "Tokens", "Notes"];

/// Radio options of the selection page.
pub(super) const RADIOS: [&str; 3] = ["Radio A", "Radio B", "Radio C"];

/// Dialog page trigger.
pub(super) const OPEN_DIALOG: &str = "Open dialog";
/// Dialog dismiss action.
pub(super) const CANCEL: &str = "Cancel";
/// Dialog confirm action.
pub(super) const CONFIRM: &str = "Confirm";

/// Toast page trigger.
pub(super) const SHOW_TOAST: &str = "Show toast";
/// Label the toast widget gives its own dismiss pill.
pub(super) const DISMISS_TOAST: &str = "Dismiss toast";

/// Menu page trigger.
pub(super) const OPEN_MENU: &str = "Open menu";

/// The tooltip page's hover target.
pub(super) const TOOLTIP_TARGET: &str = "Tooltip target";
/// The hint the tooltip paints once the pointer rests on its target.
pub(super) const TOOLTIP_HINT: &str = "Wakes the loop; never polls";

/// Worker page trigger.
pub(super) const START_WORKER: &str = "Start worker";

/// Button page: playground text field for the preview's own label.
pub(super) const BUTTON_TEXT_FIELD: &str = "Button text…";
/// Button page: playground checkbox toggling the preview's disabled prop.
/// Distinct from the states strip's `Disabled` copy, whose label the
/// headless tab-stop test looks up.
pub(super) const DISABLED_PREVIEW: &str = "Disabled preview";
/// Shell history: back button.
pub(super) const BACK: &str = "Back";
/// Shell history: forward button.
pub(super) const FORWARD: &str = "Forward";

/// Popover page trigger.
pub(super) const OPEN_POPOVER: &str = "Open popover";
/// Popover dismiss action.
pub(super) const CLOSE_POPOVER: &str = "Close popover";
/// Drawer page trigger.
pub(super) const OPEN_DRAWER: &str = "Open drawer";
/// Drawer dismiss action.
pub(super) const CLOSE_DRAWER: &str = "Close drawer";
/// Context-menu page right-click target.
pub(super) const CONTEXT_TARGET: &str = "Right-click target";
/// Context-menu page playground button (opens at a fixed anchor).
pub(super) const OPEN_CONTEXT: &str = "Open context menu";
/// Text page playground field for the sample copy.
pub(super) const SAMPLE_TEXT: &str = "Sample text…";
/// Badge page playground field for the badge label.
pub(super) const BADGE_TEXT: &str = "Badge label…";
/// Toast page playground field for the toast message.
pub(super) const TOAST_MSG: &str = "Toast message…";
/// Label of the code panel's snippet well (wheel routing + drag bounds).
pub(super) const CODE_SNIPPET: &str = "Code snippet";
/// Label of the code panel's resize handle.
pub(super) const CODE_RESIZE: &str = "Code resize handle";
/// Overview settings sample: name field placeholder.
pub(super) const OV_NAME: &str = "Full name…";
/// Overview settings sample: email field placeholder.
pub(super) const OV_EMAIL: &str = "Email address…";

/// Prefix of the overview's page chips, so a chip never collides with a page's
/// own trigger (a chip reads `Go to Table`, a dialog trigger reads `Open dialog`).
pub(super) const OPEN_PREFIX: &str = "Go to ";

/// Column titles of the data table; clicking one toggles its sort.
pub(super) const COLUMNS: [&str; 3] = ["File", "Size", "Kind"];

/// Row label prefix of the data table, indexed by row.
pub(super) const TABLE_ROW_PREFIX: &str = "Table row ";
/// Row label prefix of the virtualized list, indexed by row.
pub(super) const LIST_ROW_PREFIX: &str = "List row ";

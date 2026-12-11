//! Machine-readable component/contract manifest (Phase 10, A1).
//!
//! The manifest is **generated** from two in-tree sources so it cannot
//! silently drift from the code it describes:
//!
//! - the catalog page rows come straight from [`super::PageId::ALL`]
//!   (title, category, description, and the accessibility badges each
//!   page declares via `PageId::access`);
//! - the component-family rows come from the curated [`COMPONENTS`]
//!   table below, whose `constructors` are prelude names and whose
//!   `roles` were measured from the trees the `*_auto` forms actually
//!   emit (the drift test in `crates/zelo/tests/manifest_drift.rs`
//!   re-measures them and pins the checked-in
//!   `docs/component-manifest.json` byte-for-byte).
//!
//! `zelo manifest` prints this JSON; agents and CI consume it without
//! reading source. See `docs/MANIFEST.md` for the schema.

use super::PageId;

/// Manifest schema version. Bump only on a breaking schema change;
/// additive fields keep the version.
pub const MANIFEST_SCHEMA_VERSION: u32 = 1;

/// Platforms every kit widget row is emitted on: the widgets are pure
/// `El` builders, identical on desktop, web, and the headless harness.
const PLATFORMS: [&str; 3] = ["desktop", "web", "headless"];

/// One component family: its public constructors, the semantic roles
/// its emitted tree carries, the accessibility states/actions it
/// advertises, who owns its state, and the catalog page + tests that
/// exercise it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComponentRow {
    /// Family name (kebab-case slug).
    pub name: &'static str,
    /// Public prelude constructor(s) for the family.
    pub constructors: &'static [&'static str],
    /// [`zelo_core::SemanticRole`] variant names the emitted tree carries.
    pub roles: &'static [&'static str],
    /// Accessibility states the family advertises.
    pub states: &'static [&'static str],
    /// Accessibility actions the family advertises.
    pub actions: &'static [&'static str],
    /// State ownership: Zelo widgets are stateless builders, so the
    /// app owns every value ("controlled") unless noted.
    pub ownership: &'static str,
    /// One-line props/events summary.
    pub props_events: &'static str,
    /// Catalog page title that demonstrates the family.
    pub page: &'static str,
    /// Owning test file(s) / suites.
    pub tests: &'static str,
}

const fn row(
    name: &'static str,
    constructors: &'static [&'static str],
    roles: &'static [&'static str],
    states: &'static [&'static str],
    actions: &'static [&'static str],
    ownership: &'static str,
    props_events: &'static str,
    page: &'static str,
    tests: &'static str,
) -> ComponentRow {
    ComponentRow {
        name,
        constructors,
        roles,
        states,
        actions,
        ownership,
        props_events,
        page,
        tests,
    }
}

/// Curated component-family table. Roles are the primary semantic
/// roles measured from each family's `*_auto` (canonical) form; the
/// drift test re-measures every row marked in its probe table.
pub const COMPONENTS: &[ComponentRow] = &[
    row(
        "container",
        &["col", "row", "grid"],
        &["Container"],
        &[],
        &[],
        "stateless El builder",
        "layout props via El chain (.p/.gap/.bg/.key); no events",
        "Overview",
        "kit el tests; catalog_coverage",
    ),
    row(
        "text",
        &["text"],
        &["Text"],
        &[],
        &[],
        "stateless; app owns the string",
        "content + font/fg El props; no events",
        "Text",
        "a11y_components; catalog_coverage",
    ),
    row(
        "badge",
        &["badge"],
        &["Text"],
        &[],
        &[],
        "stateless",
        "label + accent bool; no events",
        "Badge",
        "catalog_coverage",
    ),
    row(
        "progress",
        &["progress"],
        &["ProgressBar"],
        &["numeric"],
        &[],
        "controlled (app owns value 0.0..=1.0)",
        "value + width props; no events",
        "Progress",
        "catalog_coverage",
    ),
    row(
        "image",
        &["image"],
        &["Container"],
        &[],
        &[],
        "stateless; app owns the ImageStore upload",
        "ImageId + image_fit El props; no events. No dedicated SemanticRole variant exists: the node reports Container",
        "Image",
        "catalog_coverage",
    ),
    row(
        "divider",
        &["divider", "divider_vertical"],
        &["Container"],
        &[],
        &[],
        "stateless",
        "theme only; no events",
        "Divider",
        "catalog_coverage",
    ),
    row(
        "button",
        &["button", "button_auto", "button_styled"],
        &["Button"],
        &["disabled"],
        &["Click", "Focus"],
        "controlled (variant + enabled from app)",
        "label/variant/enabled props; Activate event or .action(..) -> on_action",
        "Button",
        "interaction_matrix; a11y_actions",
    ),
    row(
        "toggle",
        &["toggle", "toggle_auto"],
        &["Switch"],
        &["checked", "disabled"],
        &["Click", "Focus"],
        "controlled (on bool from app)",
        "label + on + enabled; Activate/on_action",
        "Toggle & Switch",
        "interaction_matrix",
    ),
    row(
        "switch",
        &["switch", "switch_auto"],
        &["Switch"],
        &["checked", "disabled"],
        &["Click", "Focus"],
        "controlled (on + thumb from app)",
        "label + on + thumb + enabled; Activate/on_action",
        "Toggle & Switch",
        "interaction_matrix",
    ),
    row(
        "checkbox",
        &["checkbox", "checkbox_auto"],
        &["Checkbox"],
        &["checked", "disabled"],
        &["Click", "Focus"],
        "controlled (checked bool from app)",
        "label + checked + enabled; Activate/on_action",
        "Checkbox & Radio",
        "a11y_components; interaction_matrix",
    ),
    row(
        "radio",
        &["radio", "radio_auto"],
        &["Radio"],
        &["checked", "disabled"],
        &["Click", "Focus"],
        "controlled (selected bool from app)",
        "label + selected + enabled; Activate/on_action",
        "Checkbox & Radio",
        "a11y_components; interaction_matrix",
    ),
    row(
        "slider",
        &["slider", "slider_auto"],
        &["Slider"],
        &["numeric", "disabled"],
        &["Click", "Focus", "Increment", "Decrement"],
        "controlled (value from app)",
        "label + value + width + enabled; Step events and drag",
        "Slider",
        "interaction_matrix; keyboard_nav",
    ),
    row(
        "range-slider",
        &["range_slider", "range_slider_auto"],
        &["Slider"],
        &["numeric", "disabled"],
        &["Click", "Focus", "Increment", "Decrement"],
        "controlled (RangeSliderState in app)",
        "label + RangeSliderState + width + enabled; Step events",
        "Range Slider",
        "interaction_matrix",
    ),
    row(
        "text-field",
        &["text_input", "textarea", "field", "field_with"],
        &["TextInput"],
        &["invalid", "required", "disabled", "selection"],
        &["Focus", "SetTextSelection"],
        "controlled (TextEdit per field in app)",
        "TextEdit + label/validation props; Text/ImePreedit/KeyDown via Cx::edit_text routed by .key(..)",
        "TextInput & Textarea",
        "a11y_text_selection; text_field; reference journeys",
    ),
    row(
        "validation",
        &[
            "required",
            "min_len",
            "max_len",
            "email_basic",
            "first_error",
        ],
        &[],
        &[],
        &[],
        "pure functions (no state)",
        "validator fns &str -> FieldResult; no events",
        "TextInput & Textarea",
        "kit field tests",
    ),
    row(
        "number-input",
        &["number_input", "number_input_auto", "number_input_styled"],
        &["TextInput", "Button"],
        &["numeric", "disabled"],
        &["Click", "Focus"],
        "controlled (NumberInputState + TextEdit in app)",
        "label + NumberInputState + TextEdit + enabled; steppers activate like buttons",
        "Number Input",
        "interaction_matrix",
    ),
    row(
        "select",
        &["select", "select_auto"],
        &["ComboBox"],
        &["expanded", "disabled"],
        &["Click", "Focus", "Expand", "Collapse"],
        "controlled (selected + open bool in app)",
        "placeholder + selected + enabled; menu panel is anchored by the app",
        "Select",
        "a11y_actions",
    ),
    row(
        "select-menu",
        &["select_menu", "select_menu_auto"],
        &["Menu", "MenuItem"],
        &["checked (selected)"],
        &["Click", "Focus"],
        "controlled (selected from app)",
        "options + selected + width; rows activate like menu items",
        "Select",
        "a11y_actions",
    ),
    row(
        "combobox",
        &["combobox", "combobox_auto", "combobox_styled"],
        &["ComboBox", "Menu", "MenuItem"],
        &["expanded", "disabled"],
        &["Click", "Focus", "Expand", "Collapse"],
        "controlled (ComboboxState in app)",
        "placeholder + options + ComboboxState + enabled; panel mounts while open",
        "Combobox",
        "a11y_actions",
    ),
    row(
        "color-picker",
        &["color_picker", "color_picker_auto"],
        &["Slider"],
        &["numeric", "disabled"],
        &["Increment", "Decrement"],
        "controlled (ColorPickerState in app)",
        "label + ColorPickerState + width + enabled; hue slider steps",
        "Colour Picker",
        "catalog_coverage",
    ),
    row(
        "table",
        &["table", "table_auto"],
        &["Table", "TableRow", "Cell", "ColumnHeader"],
        &["checked (selected row)"],
        &["Click", "Focus"],
        "controlled (TableState + rows in app)",
        "columns + rows + TableState; header buttons sort, rows select",
        "Table",
        "a11y_components; reference journeys",
    ),
    row(
        "virtual-list",
        &["VirtualList"],
        &["List", "ListItem"],
        &["position/set-size via ListItem"],
        &["Click", "Focus"],
        "controlled (rows + scroll state in app)",
        "row count/height + viewport; only visible rows mount",
        "VirtualList",
        "catalog_coverage; perf_scale",
    ),
    row(
        "tree",
        &["tree", "tree_auto"],
        &["TreeItem"],
        &["expanded", "checked (selected)", "level"],
        &["Click", "Focus", "Expand", "Collapse"],
        "controlled (TreeState + nodes in app)",
        "roots + TreeState; arrow-key navigation between rows",
        "Tree",
        "a11y_components; keyboard_nav",
    ),
    row(
        "dialog",
        &["dialog"],
        &["Dialog"],
        &["modal"],
        &[],
        "controlled (open bool + content in app)",
        "title + body + actions; traps Tab, Escape delivers Dismiss",
        "Dialog",
        "hidden_dialog; reference journeys",
    ),
    row(
        "drawer",
        &["drawer"],
        &["Dialog"],
        &["modal"],
        &[],
        "controlled (DrawerState in app)",
        "DrawerState + body; scrim + close action, modal",
        "Drawer",
        "catalog_coverage",
    ),
    row(
        "popover",
        &["popover", "popover_in_viewport"],
        &["Popover"],
        &["expanded"],
        &[],
        "controlled (PopoverState in app)",
        "anchor + PopoverState + content; non-modal, Escape dismisses",
        "Popover",
        "keyboard_nav; catalog_coverage",
    ),
    row(
        "menu",
        &["menu", "menu_auto"],
        &["Menu", "MenuItem"],
        &["disabled (per item)"],
        &["Click", "Focus"],
        "controlled (items + open bool in app)",
        "items; rows activate like buttons, shortcuts shown as text",
        "Menu",
        "interaction_matrix",
    ),
    row(
        "context-menu",
        &[
            "context_menu",
            "context_menu_auto",
            "context_menu_in_viewport",
            "context_menu_auto_in_viewport",
        ],
        &["Menu", "MenuItem"],
        &["disabled (per item)"],
        &["Click", "Focus"],
        "controlled (ContextMenuState position in app)",
        "items + position state; opens on ContextMenu event / long-press composition in app",
        "Context Menu",
        "interaction_matrix",
    ),
    row(
        "toast",
        &["toast", "toast_auto", "toast_styled"],
        &["Button"],
        &["live:polite", "disabled"],
        &["Click", "Focus"],
        "controlled (message + presence in app)",
        "message; dismiss button is a Button with a polite live region",
        "Toast",
        "reference journeys",
    ),
    row(
        "tooltip",
        &["tooltip", "tooltip_in_viewport"],
        &["Text"],
        &[],
        &[],
        "controlled (app mounts on hover)",
        "hint + anchor; pure text, never steals focus",
        "Tooltip",
        "catalog_coverage",
    ),
    row(
        "tabs",
        &["tabs", "tabs_auto"],
        &["Tab"],
        &["checked (selected)", "disabled"],
        &["Click", "Focus"],
        "controlled (selected index in app)",
        "labels + selected + enabled; arrow-key roving in app/runtime",
        "Card & Tabs",
        "keyboard_nav",
    ),
    row(
        "card",
        &["card"],
        &["Heading"],
        &[],
        &[],
        "stateless shell; app owns body",
        "title + body El; title is a Heading",
        "Card & Tabs",
        "catalog_coverage",
    ),
    row(
        "scroll-view",
        &[
            "scroll_view",
            "scroll_view_stateful",
            "scrollbar",
            "scrollbar_interactive",
            "scrollbar_interactive_auto",
        ],
        &["Container", "Slider"],
        &["numeric (interactive scrollbar)"],
        &["Decrement", "Increment"],
        "controlled (ScrollState in app)",
        "height + content/state; interactive thumb is a Slider, plain scrollbar is inert",
        "ScrollView",
        "catalog_coverage",
    ),
    row(
        "split-pane",
        &["split_pane", "split_pane_auto"],
        &["Slider"],
        &["numeric", "disabled"],
        &["Increment", "Decrement", "Focus"],
        "controlled (SplitState ratio in app)",
        "orientation + SplitState + two panes; handle drags, arrows step",
        "SplitPane",
        "catalog_coverage",
    ),
    row(
        "collapsible",
        &["collapsible", "collapsible_auto"],
        &["Button"],
        &["expanded", "disabled"],
        &["Click", "Focus", "Expand", "Collapse"],
        "controlled (CollapsibleState in app)",
        "title + body + state + enabled; collapsed body unmounts",
        "Collapsible",
        "catalog_coverage",
    ),
    row(
        "accordion",
        &["accordion", "accordion_auto"],
        &["Button"],
        &["expanded", "disabled"],
        &["Click", "Focus", "Expand", "Collapse"],
        "controlled (AccordionState in app)",
        "sections + AccordionState + enabled; opening one closes the others",
        "Accordion",
        "catalog_coverage",
    ),
];

/// Why a manifest document is invalid. Every variant maps to the
/// stable `ZELO-009` code (`docs/ERRORS.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestError {
    /// Document does not start/end like a JSON object.
    Malformed,
    /// `"schema_version": 1` is missing or unsupported.
    UnsupportedSchemaVersion,
    /// The `components` array is missing.
    MissingComponents,
    /// The `pages` array is missing.
    MissingPages,
}

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Malformed => "manifest is not a JSON object document",
            Self::UnsupportedSchemaVersion => {
                "manifest schema_version is missing or unsupported (expected 1)"
            }
            Self::MissingComponents => "manifest has no components array",
            Self::MissingPages => "manifest has no pages array",
        })
    }
}

impl std::error::Error for ManifestError {}

/// Structural validation of a manifest document against schema v1.
/// This is deliberately shallow (key presence + object shape); the
/// drift test pins the generated content itself.
pub fn validate_manifest_json(text: &str) -> Result<(), ManifestError> {
    let trimmed = text.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return Err(ManifestError::Malformed);
    }
    if !trimmed.contains(&format!("\"schema_version\": {MANIFEST_SCHEMA_VERSION}")) {
        return Err(ManifestError::UnsupportedSchemaVersion);
    }
    if !trimmed.contains("\"components\"") {
        return Err(ManifestError::MissingComponents);
    }
    if !trimmed.contains("\"pages\"") {
        return Err(ManifestError::MissingPages);
    }
    Ok(())
}

fn json_escape(out: &mut String, value: &str) {
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
}

fn quoted(out: &mut String, value: &str) {
    out.push('"');
    json_escape(out, value);
    out.push('"');
}

fn string_array(out: &mut String, values: &[&str]) {
    out.push('[');
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        quoted(out, value);
    }
    out.push(']');
}

/// The full component/contract manifest as pretty JSON (schema v1),
/// generated from [`super::PageId::ALL`] and [`COMPONENTS`]. Stable
/// key order and formatting: `docs/component-manifest.json` is this
/// exact output, pinned by the manifest drift test.
#[must_use]
pub fn component_manifest_json() -> String {
    let mut out = String::with_capacity(16 * 1024);
    out.push_str("{\n");
    out.push_str(&format!(
        "  \"schema_version\": {MANIFEST_SCHEMA_VERSION},\n"
    ));
    out.push_str("  \"generated_from\": \"zelo::catalog::manifest (PageId::ALL + COMPONENTS)\",\n");
    out.push_str("  \"components\": [\n");
    for (index, row) in COMPONENTS.iter().enumerate() {
        out.push_str("    {\"name\": ");
        quoted(&mut out, row.name);
        out.push_str(", \"constructors\": ");
        string_array(&mut out, row.constructors);
        out.push_str(", \"semantic_roles\": ");
        string_array(&mut out, row.roles);
        out.push_str(", \"a11y_states\": ");
        string_array(&mut out, row.states);
        out.push_str(", \"a11y_actions\": ");
        string_array(&mut out, row.actions);
        out.push_str(", \"state_ownership\": ");
        quoted(&mut out, row.ownership);
        out.push_str(", \"props_events\": ");
        quoted(&mut out, row.props_events);
        out.push_str(", \"catalog_page\": ");
        quoted(&mut out, row.page);
        out.push_str(", \"platforms\": ");
        string_array(&mut out, &PLATFORMS);
        out.push_str(", \"owning_tests\": ");
        quoted(&mut out, row.tests);
        out.push('}');
        if index + 1 < COMPONENTS.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ],\n");
    out.push_str("  \"pages\": [\n");
    let pages = PageId::ALL;
    for (index, page) in pages.iter().enumerate() {
        let id = format!("{page:?}");
        out.push_str("    {\"id\": ");
        quoted(&mut out, &id);
        out.push_str(", \"title\": ");
        quoted(&mut out, page.title());
        out.push_str(", \"category\": ");
        quoted(&mut out, page.category().title());
        out.push_str(", \"description\": ");
        quoted(&mut out, page.description());
        out.push_str(", \"access_badges\": ");
        string_array(&mut out, page.access());
        out.push('}');
        if index + 1 < pages.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ]\n");
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_manifest_validates_and_covers_every_page() {
        let json = component_manifest_json();
        assert_eq!(validate_manifest_json(&json), Ok(()));
        assert_eq!(COMPONENTS.len(), 36);
        for page in PageId::ALL {
            assert!(
                json.contains(&format!("\"title\": \"{}\"", page.title())),
                "manifest must carry page {}",
                page.title()
            );
            assert!(
                json.contains(page.description()),
                "manifest must carry the description of {}",
                page.title()
            );
        }
    }

    #[test]
    fn invalid_manifests_are_rejected_by_shape() {
        assert_eq!(
            validate_manifest_json("not json"),
            Err(ManifestError::Malformed)
        );
        assert_eq!(
            validate_manifest_json("{\"schema_version\": 99, \"components\": [], \"pages\": []}"),
            Err(ManifestError::UnsupportedSchemaVersion)
        );
        assert_eq!(
            validate_manifest_json("{\"schema_version\": 1, \"pages\": []}"),
            Err(ManifestError::MissingComponents)
        );
        assert_eq!(
            validate_manifest_json("{\"schema_version\": 1, \"components\": []}"),
            Err(ManifestError::MissingPages)
        );
    }

    #[test]
    fn family_names_and_constructors_are_unique() {
        let mut names: Vec<&str> = COMPONENTS.iter().map(|row| row.name).collect();
        names.sort_unstable();
        let total = names.len();
        names.dedup();
        assert_eq!(names.len(), total, "family names are unique");
        let mut ctors: Vec<&str> = COMPONENTS
            .iter()
            .flat_map(|row| row.constructors.iter().copied())
            .collect();
        let total = ctors.len();
        ctors.sort_unstable();
        ctors.dedup();
        assert_eq!(ctors.len(), total, "constructors appear in one family");
        assert_eq!(total, 79, "78 widget fns + VirtualList type");
    }

    #[test]
    fn every_family_points_at_a_real_catalog_page() {
        for row in COMPONENTS {
            assert!(
                PageId::ALL.iter().any(|page| page.title() == row.page),
                "{} points at catalog page {:?}",
                row.name,
                row.page
            );
        }
    }
}

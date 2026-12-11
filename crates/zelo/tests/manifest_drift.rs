//! Manifest drift tests (Phase 10, A1): the checked-in
//! `docs/component-manifest.json` is evidence only because these
//! tests tie it to the code — byte equality with the generator,
//! coverage of every catalog page and prelude constructor, and the
//! semantic roles/states each family's canonical form actually
//! emits when mounted into a real arena.

use std::collections::BTreeSet;

use zelo::catalog::PageId;
use zelo::catalog::manifest::{
    COMPONENTS, ManifestError, component_manifest_json, validate_manifest_json,
};
use zelo::prelude::*;

/// Every widget constructor the facade prelude re-exports from
/// `zelo-kit` (the `VirtualList` type is covered separately). If the
/// prelude grows, `prelude_freeze` fails first and this list is
/// updated in the same reviewed change.
const PRELUDE_CONSTRUCTORS: [&str; 78] = [
    "accordion",
    "accordion_auto",
    "badge",
    "button",
    "button_auto",
    "button_styled",
    "card",
    "checkbox",
    "checkbox_auto",
    "col",
    "collapsible",
    "collapsible_auto",
    "color_picker",
    "color_picker_auto",
    "combobox",
    "combobox_auto",
    "combobox_styled",
    "context_menu",
    "context_menu_auto",
    "context_menu_auto_in_viewport",
    "context_menu_in_viewport",
    "dialog",
    "divider",
    "divider_vertical",
    "drawer",
    "email_basic",
    "field",
    "field_with",
    "first_error",
    "grid",
    "image",
    "max_len",
    "menu",
    "menu_auto",
    "min_len",
    "number_input",
    "number_input_auto",
    "number_input_styled",
    "popover",
    "popover_in_viewport",
    "progress",
    "radio",
    "radio_auto",
    "range_slider",
    "range_slider_auto",
    "required",
    "row",
    "scroll_view",
    "scroll_view_stateful",
    "scrollbar",
    "scrollbar_interactive",
    "scrollbar_interactive_auto",
    "select",
    "select_auto",
    "select_menu",
    "select_menu_auto",
    "slider",
    "slider_auto",
    "split_pane",
    "split_pane_auto",
    "switch",
    "switch_auto",
    "table",
    "table_auto",
    "tabs",
    "tabs_auto",
    "text",
    "text_input",
    "textarea",
    "toast",
    "toast_auto",
    "toast_styled",
    "toggle",
    "toggle_auto",
    "tooltip",
    "tooltip_in_viewport",
    "tree",
    "tree_auto",
];

#[test]
fn checked_in_manifest_matches_generator_output() {
    let checked_in = include_str!("../../../docs/component-manifest.json");
    assert_eq!(
        component_manifest_json(),
        checked_in,
        "docs/component-manifest.json drifted from the generator; \
         regenerate with `cargo run -p zelo-cli -- manifest`"
    );
    assert_eq!(validate_manifest_json(checked_in), Ok(()));
}

#[test]
fn manifest_covers_every_page_and_every_prelude_constructor() {
    let json = component_manifest_json();
    for page in PageId::ALL {
        assert!(
            json.contains(&format!("\"title\": \"{}\"", page.title())),
            "manifest is missing catalog page {}",
            page.title()
        );
        assert!(
            json.contains(&format!("\"id\": \"{page:?}\"")),
            "manifest is missing page id {page:?}"
        );
    }
    for ctor in PRELUDE_CONSTRUCTORS {
        assert!(
            json.contains(&format!("\"{ctor}\"")),
            "manifest is missing prelude constructor {ctor}"
        );
    }
    assert!(
        json.contains("\"VirtualList\""),
        "manifest is missing the VirtualList row"
    );
    // Every family points at a real catalog page.
    for row in COMPONENTS {
        assert!(
            PageId::ALL.iter().any(|page| page.title() == row.page),
            "{} points at unknown page {:?}",
            row.name,
            row.page
        );
    }
    // No placeholder roles: every non-validation family names a role.
    for row in COMPONENTS {
        if row.name != "validation" {
            assert!(
                !row.roles.is_empty(),
                "{} must declare its semantic roles",
                row.name
            );
        }
    }
}

fn mounted_roles(el: El) -> Result<BTreeSet<String>, Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    el.mount(&mut arena)?;
    Ok(arena
        .iter()
        .map(|(_, node)| format!("{:?}", node.role))
        .collect())
}

/// Builds one representative (canonical `*_auto` where one exists)
/// element per probed family. Families absent here are covered by
/// byte-pin + coverage only: `image` (needs an uploaded texture;
/// its Container role is the `El::new` default) and `virtual-list`
/// (needs a full row source; catalog journeys cover it).
fn probe_family(name: &str) -> Option<El> {
    let theme = Theme::dark();
    let el = match name {
        "container" => col().child(text("x")),
        "text" => text("hello"),
        "badge" => badge(&theme, "New", true),
        "progress" => progress(&theme, 0.5, 160.0),
        "divider" => divider(&theme),
        "button" => button_auto(&theme, "Save", ButtonVariant::Primary, true),
        "toggle" => toggle_auto(&theme, "On", true, true),
        "switch" => switch_auto(&theme, "Wi-Fi", true, 0.5, true),
        "checkbox" => checkbox_auto(&theme, "Agree", true, true),
        "radio" => radio_auto(&theme, "Yes", true, true),
        "slider" => slider_auto(&theme, "Volume", 0.5, 160.0, true),
        "range-slider" => range_slider_auto(
            &theme,
            "Range",
            &RangeSliderState::new(0.5, 0.0, 1.0, 0.1),
            160.0,
            true,
        ),
        "text-field" => text_input(&TextEdit::single_line(), &theme),
        "number-input" => number_input_auto(
            &theme,
            "Qty",
            &NumberInputState::new(1.0, 0.0, 10.0, 1.0),
            &TextEdit::single_line(),
            true,
        ),
        "select" => select_auto(&theme, "Choose", Some("A"), true),
        "select-menu" => select_menu_auto(&theme, &["A", "B"], Some("A"), 160.0),
        "combobox" => {
            let mut state = ComboboxState::new();
            state.toggle();
            combobox_auto(&theme, "Pick", &["A", "B"], 160.0, &state, true)
        }
        "color-picker" => color_picker_auto(
            &theme,
            "Color",
            &ColorPickerState::new(Color::rgb(255, 0, 0)),
            160.0,
            true,
        ),
        "table" => table_auto(
            &theme,
            &[TableColumn::new("Name", 120.0)],
            &[vec!["a.txt".to_owned()]],
            &mut TableState::new(),
            200.0,
        ),
        "tree" => tree_auto(&theme, &[TreeNode::new("Root")], &TreeState::new(), true),
        "dialog" => dialog(
            &theme,
            "Title",
            text("Body"),
            button_auto(&theme, "OK", ButtonVariant::Primary, true),
        ),
        "drawer" => {
            let mut state = DrawerState::new("Drawer");
            state.open();
            drawer(&theme, &state, text("Body"))
        }
        "popover" => {
            let mut state = PopoverState::new();
            state.toggle();
            popover(
                &theme,
                Rect::new(0.0, 0.0, 100.0, 24.0),
                &state,
                text("Panel"),
            )
        }
        "menu" => menu_auto(
            &theme,
            &[MenuItem::new("Open"), MenuItem::new("Delete").destructive()],
        ),
        "context-menu" => {
            let mut state = ContextMenuState::new();
            state.open_at(Point::new(10.0, 10.0));
            context_menu_auto(&theme, &[MenuItem::new("Open")], &state)
        }
        "toast" => toast_auto(&theme, "Saved", true),
        "tooltip" => tooltip(&theme, "Hint", Rect::new(0.0, 0.0, 100.0, 24.0)),
        "tabs" => tabs_auto(&theme, &["One", "Two"], 0, true),
        "card" => card(&theme, "Title", text("Body")),
        "scroll-view" => {
            scrollbar_interactive_auto(&theme, 100.0, &ScrollState::new(1000.0), "Scroll")
        }
        "split-pane" => split_pane_auto(
            &theme,
            SplitOrientation::Horizontal,
            "Split",
            &SplitState::new(0.5),
            text("A"),
            text("B"),
        ),
        "collapsible" => collapsible_auto(
            &theme,
            "Head",
            text("Body"),
            CollapsibleState::new(true),
            true,
        ),
        "accordion" => accordion_auto(
            &theme,
            vec![("S1".to_owned(), text("Body"))],
            &AccordionState::new(1),
            true,
        ),
        _ => return None,
    };
    Some(el)
}

#[test]
fn manifest_roles_match_the_emitted_trees() -> Result<(), Box<dyn std::error::Error>> {
    for row in COMPONENTS {
        let Some(el) = probe_family(row.name) else {
            continue;
        };
        let roles = mounted_roles(el)?;
        for expected in row.roles {
            assert!(
                roles.iter().any(|role| role == expected),
                "{} declares role {expected} but emits {roles:?}",
                row.name
            );
        }
    }
    Ok(())
}

#[test]
fn manifest_states_match_the_emitted_nodes() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();

    // checked: checkbox_auto(checked=true); tabs_auto selected tab.
    let mut arena = Arena::new();
    checkbox_auto(&theme, "Agree", true, true).mount(&mut arena)?;
    assert!(
        arena
            .iter()
            .any(|(_, n)| n.role == SemanticRole::Checkbox && n.checked == Some(true)),
        "checked checkbox must carry checked state"
    );

    let mut arena = Arena::new();
    tabs_auto(&theme, &["One", "Two"], 1, true).mount(&mut arena)?;
    assert!(
        arena
            .iter()
            .any(|(_, n)| n.role == SemanticRole::Tab && n.checked == Some(true)),
        "selected tab must carry checked state"
    );

    // numeric: slider carries a bounded numeric value.
    let mut arena = Arena::new();
    slider_auto(&theme, "Volume", 0.5, 160.0, true).mount(&mut arena)?;
    assert!(
        arena.iter().any(|(_, n)| {
            n.role == SemanticRole::Slider
                && n.numeric
                    .is_some_and(|v| v.min.is_some() && v.max.is_some())
        }),
        "slider must carry min/max numeric state"
    );

    // expanded: open collapsible header; closed combobox trigger.
    let mut arena = Arena::new();
    collapsible_auto(
        &theme,
        "Head",
        text("Body"),
        CollapsibleState::new(true),
        true,
    )
    .mount(&mut arena)?;
    assert!(
        arena
            .iter()
            .any(|(_, n)| n.role == SemanticRole::Button && n.expanded == Some(true)),
        "open collapsible header must carry expanded=true"
    );

    let mut arena = Arena::new();
    select_auto(&theme, "Choose", Some("A"), true).mount(&mut arena)?;
    assert!(
        arena
            .iter()
            .any(|(_, n)| n.role == SemanticRole::ComboBox && n.expanded == Some(false)),
        "closed select must carry expanded=false"
    );

    // disabled: button_auto(enabled=false).
    let mut arena = Arena::new();
    button_auto(&theme, "Save", ButtonVariant::Primary, false).mount(&mut arena)?;
    assert!(
        arena
            .iter()
            .any(|(_, n)| n.role == SemanticRole::Button && n.disabled),
        "disabled button_auto must mount disabled"
    );
    Ok(())
}

#[test]
fn corrupted_manifest_documents_are_rejected() {
    let good = component_manifest_json();
    let truncated = &good[..good.len() / 2];
    assert_eq!(
        validate_manifest_json(truncated),
        Err(ManifestError::Malformed)
    );
    let wrong_version = good.replace("\"schema_version\": 1", "\"schema_version\": 2");
    assert_eq!(
        validate_manifest_json(&wrong_version),
        Err(ManifestError::UnsupportedSchemaVersion)
    );
    let no_pages = good.replace("\"pages\"", "\"pagez\"");
    assert_eq!(
        validate_manifest_json(&no_pages),
        Err(ManifestError::MissingPages)
    );
}

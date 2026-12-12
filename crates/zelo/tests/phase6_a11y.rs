//! Phase 6 accessibility (G1/J1, J2) at the catalog level: the sidebar
//! is one named `List` of `ListItem` page rows with `Heading` section
//! titles and a selected current page (never a checked/toggled
//! button), the semantic JSON carries the same shape, and the list
//! keyboard pattern roves in visual order with Enter opening the page.
//!
//! The bridge wake itself is unit-tested in `zelo-platform` and proven
//! live against macOS AX (see the phase-6 evidence report).

use zelo::catalog::{Catalog, Category, PageId};
use zelo::platform::PlatformApp;
use zelo::prelude::*;
use zelo_core::{Key, SemanticRole, Size};
use zelo_harness::{Agent, dump_semantic_json};

fn at(page: PageId) -> Agent<Runtime<Catalog>> {
    Agent::new(
        Runtime::new(Catalog::with_page(page, true), Size::new(1280.0, 900.0)),
        1.0,
    )
}

fn focused_label(agent: &Agent<Runtime<Catalog>>) -> Option<String> {
    let focused = agent.arena().focused()?;
    agent
        .arena()
        .get(focused)
        .and_then(|node| node.label.clone())
}

/// The JSON object segment for `label` (field order puts role/state
/// after label), mirroring `a11y_state_json`.
fn node_segment<'a>(json: &'a str, label: &str) -> &'a str {
    let needle = format!("\"label\": \"{label}\"");
    let start = json.find(&needle).unwrap_or(usize::MAX);
    assert!(start != usize::MAX, "no JSON node labelled {label:?}");
    let rest = &json[start + needle.len()..];
    let end = rest.find("\"label\":").unwrap_or(rest.len());
    &json[start..start + needle.len() + end]
}

#[test]
fn sidebar_is_a_named_list_with_selected_page_and_headings()
-> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::Overview);
    agent.wait_until_quiescent(8)?;
    let arena = agent.arena();

    // Exactly one named List, the "Pages" index.
    let lists: Vec<_> = arena
        .iter()
        .filter(|(_, n)| n.visible && n.role == SemanticRole::List)
        .collect();
    assert_eq!(lists.len(), 1, "one sidebar list: {lists:?}");
    let (_list_id, list_node) = lists[0];
    assert_eq!(list_node.label.as_deref(), Some("Pages"));

    // Flat visual order: Heading, its ListItems, Heading, ... over all
    // 32 pages in sidebar order.
    let mut expected: Vec<(SemanticRole, String)> = Vec::new();
    for category in Category::ALL {
        expected.push((SemanticRole::Heading, category.title().to_uppercase()));
        for page in PageId::ALL.iter().filter(|p| p.category() == category) {
            expected.push((SemanticRole::ListItem, page.title().to_owned()));
        }
    }
    assert_eq!(expected.len(), 38, "6 headings + 32 pages");
    let children = &list_node.children;
    assert_eq!(children.len(), expected.len(), "list children in order");
    for (child_id, (want_role, want_label)) in children.iter().zip(&expected) {
        let child = arena.get(*child_id).ok_or("list child missing")?;
        assert_eq!(child.role, *want_role, "{want_label}");
        assert_eq!(child.label.as_deref(), Some(want_label.as_str()));
        if *want_role == SemanticRole::Heading {
            assert_eq!(child.level, Some(0), "{want_label} heading level");
        } else {
            let want_checked = want_label == "Overview";
            assert_eq!(
                child.checked,
                Some(want_checked),
                "{want_label} selected state rides checked"
            );
            assert!(child.focusable, "{want_label} stays focusable");
        }
    }

    // No page row anywhere keeps the old checked-Button (toggle) shape.
    for page in PageId::ALL {
        for (_, node) in arena.iter().filter(|(_, n)| {
            n.visible && n.checked.is_some() && n.label.as_deref() == Some(page.title())
        }) {
            assert_eq!(
                node.role,
                SemanticRole::ListItem,
                "{} must be a list item, not a toggle button",
                page.title()
            );
        }
    }

    // The AccessKit tree: List/Heading/ListItem roles, Overview
    // selected (never toggled), 32 items, Click available.
    let update = agent
        .target()
        .access_tree(1.0)
        .ok_or("access tree missing")?;
    let find = |role: SemanticRole, label: &str| {
        update
            .nodes
            .iter()
            .filter(|(_, n)| {
                n.role() == zelo::paint::access::access_role(role) && n.label() == Some(label)
            })
            .count()
    };
    assert_eq!(find(SemanticRole::List, "Pages"), 1);
    assert_eq!(find(SemanticRole::ListItem, "Overview"), 1);
    for category in Category::ALL {
        assert_eq!(
            find(SemanticRole::Heading, &category.title().to_uppercase()),
            1,
            "{} heading in the tree",
            category.title()
        );
    }
    let items: Vec<_> = update
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == accesskit::Role::ListItem)
        .collect();
    assert_eq!(items.len(), 32, "32 list items on the Overview page");
    let overview = items
        .iter()
        .find(|(_, n)| n.label() == Some("Overview"))
        .ok_or("Overview item missing")?;
    assert_eq!(overview.1.is_selected(), Some(true), "Overview selected");
    assert_eq!(overview.1.toggled(), None, "never toggled");
    assert!(overview.1.supports_action(accesskit::Action::Click));
    assert!(overview.1.supports_action(accesskit::Action::Focus));
    let text_item = items
        .iter()
        .find(|(_, n)| n.label() == Some("Text"))
        .ok_or("Text item missing")?;
    assert_eq!(text_item.1.is_selected(), Some(false));

    // Semantic JSON mirrors the same shape.
    let json = dump_semantic_json(agent.arena())?;
    assert_eq!(json.matches("\"role\": \"ListItem\"").count(), 32);
    assert_eq!(json.matches("\"role\": \"List\"").count(), 1);
    // Role precedes label in the JSON object, so role+label pairs are
    // matched as one substring; state fields follow the label.
    assert!(
        json.contains("\"role\": \"ListItem\",\n    \"label\": \"Overview\""),
        "Overview is a ListItem in JSON"
    );
    let overview_seg = node_segment(&json, "Overview");
    assert!(overview_seg.contains("\"checked\": true"), "{overview_seg}");
    assert!(
        json.contains("\"role\": \"Heading\",\n    \"label\": \"DISPLAY\""),
        "DISPLAY is a Heading in JSON"
    );
    let display_seg = node_segment(&json, "DISPLAY");
    assert!(display_seg.contains("\"level\": 0"), "{display_seg}");
    Ok(())
}

/// Runs one AccessKit Click on the first visible control carrying
/// `label`, through the real runtime action path.
fn ax_click(
    agent: &mut Agent<Runtime<Catalog>>,
    label: &str,
) -> Result<bool, Box<dyn std::error::Error>> {
    use accesskit::{Action, ActionRequest, NodeId as AccessNodeId, TreeId};
    let target = agent
        .arena()
        .iter()
        .find(|(_, n)| n.visible && n.label.as_deref() == Some(label) && n.role.is_control());
    let Some((id, _)) = target else {
        return Ok(false);
    };
    Ok(agent.target_mut().on_access_action(ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: AccessNodeId(id.raw()),
        data: None,
    }))
}

fn ax_has(agent: &Agent<Runtime<Catalog>>, role: accesskit::Role, label: &str) -> bool {
    agent.target().access_tree(1.0).is_some_and(|update| {
        update
            .nodes
            .iter()
            .any(|(_, n)| n.role() == role && n.label() == Some(label))
    })
}

/// AX Click actions (the assistive-technology path) drive the dialog
/// and drawer overlays exactly like pointer activation: the dialog
/// publishes as a modal `AXWindow[AXDialog]` with Cancel/Confirm, the
/// drawer publishes its labelled Close button inside the dialog scope.
#[test]
fn ax_click_opens_dialog_and_drawer_with_named_controls() -> Result<(), Box<dyn std::error::Error>>
{
    let mut agent = at(PageId::Dialog);
    agent.wait_until_quiescent(8)?;
    assert!(
        ax_click(&mut agent, "Open dialog")?,
        "AX Click on Open dialog"
    );
    agent.wait_until_quiescent(8)?;
    assert!(
        ax_has(&agent, accesskit::Role::Dialog, "Delete 12 files?"),
        "dialog publishes as Dialog role with its title"
    );
    assert!(ax_has(&agent, accesskit::Role::Button, "Cancel"));
    assert!(ax_has(&agent, accesskit::Role::Button, "Confirm"));
    assert!(ax_click(&mut agent, "Cancel")?, "AX Click on Cancel");
    agent.wait_until_quiescent(8)?;
    assert!(
        !ax_has(&agent, accesskit::Role::Dialog, "Delete 12 files?"),
        "dialog gone after Cancel"
    );

    let mut agent = at(PageId::Drawer);
    agent.wait_until_quiescent(8)?;
    assert!(
        ax_click(&mut agent, "Open drawer")?,
        "AX Click on Open drawer"
    );
    agent.wait_until_quiescent(8)?;
    assert!(
        ax_has(&agent, accesskit::Role::Button, "Close drawer"),
        "drawer close icon publishes as a named Button"
    );
    // The close icon sits inside the drawer Dialog scope (not loose in
    // the page): walk the AccessKit tree from the root to its parent.
    {
        use std::collections::HashMap;
        let update = agent.target().access_tree(1.0).ok_or("access tree")?;
        let by_id: HashMap<accesskit::NodeId, &accesskit::Node> =
            update.nodes.iter().map(|(id, n)| (*id, n)).collect();
        let find_with_ancestors = |label: &str| {
            let mut stack: Vec<(accesskit::NodeId, Vec<accesskit::Role>)> = update
                .nodes
                .iter()
                .filter(|(id, _)| update.tree.as_ref().is_some_and(|tree| tree.root == *id))
                .map(|(id, _)| (*id, Vec::new()))
                .collect();
            while let Some((id, path)) = stack.pop() {
                let Some(node) = by_id.get(&id) else { continue };
                if node.label() == Some(label) {
                    return Some(path);
                }
                let mut next = path.clone();
                next.push(node.role());
                for child in node.children() {
                    stack.push((*child, next.clone()));
                }
            }
            None
        };
        let path = find_with_ancestors("Close drawer").ok_or("Close drawer path")?;
        assert!(
            path.contains(&accesskit::Role::Dialog),
            "Close drawer inside a Dialog scope, path={path:?}"
        );
    }
    assert!(
        ax_click(&mut agent, "Close drawer")?,
        "AX Click on Close drawer"
    );
    agent.wait_until_quiescent(8)?;
    assert!(
        !ax_has(&agent, accesskit::Role::Button, "Close drawer"),
        "drawer gone after its close icon"
    );
    Ok(())
}

#[test]
fn sidebar_roving_focus_moves_in_visual_order_and_enter_opens_the_page()
-> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::Overview);
    agent.wait_until_quiescent(8)?;

    // Tab reaches the list at its selected row (one roving stop).
    let mut found = false;
    for _ in 0..80 {
        agent.press_key(Key::Tab)?;
        agent.wait_until_quiescent(2)?;
        if focused_label(&agent).as_deref() == Some("Overview") {
            found = true;
            break;
        }
    }
    assert!(found, "Tab must reach the selected sidebar row");

    agent.press_key(Key::ArrowDown)?;
    assert_eq!(focused_label(&agent).as_deref(), Some("Text"));
    agent.press_key(Key::ArrowDown)?;
    assert_eq!(focused_label(&agent).as_deref(), Some("Badge"));
    agent.press_key(Key::ArrowUp)?;
    assert_eq!(focused_label(&agent).as_deref(), Some("Text"));
    agent.press_key(Key::Home)?;
    assert_eq!(focused_label(&agent).as_deref(), Some("Overview"));

    // Typeahead walks the same flat list in visual order.
    agent.press_key(Key::Character('b'))?;
    assert_eq!(focused_label(&agent).as_deref(), Some("Badge"));

    agent.press_key(Key::End)?;
    assert_eq!(focused_label(&agent).as_deref(), Some("Accordion"));
    agent.press_key(Key::ArrowUp)?;
    assert_eq!(focused_label(&agent).as_deref(), Some("Collapsible"));

    // Enter opens the focused page and selection follows.
    agent.press_key(Key::Enter)?;
    agent.wait_until_quiescent(8)?;
    assert_eq!(agent.target().app().page(), PageId::Collapsible);
    let selected: Vec<_> = agent
        .arena()
        .iter()
        .filter(|(_, n)| n.visible && n.role == SemanticRole::ListItem && n.checked == Some(true))
        .map(|(_, n)| n.label.clone().unwrap_or_default())
        .collect();
    assert_eq!(selected, ["Collapsible"], "selection follows activation");

    // Pointer activation of a near row still opens its page. Home first
    // (the sidebar scrolled the last row into view on activation);
    // clicked by the ListItem row's effective bounds, since stage text
    // may share the label.
    agent.press_key(Key::Home)?;
    agent.wait_until_quiescent(8)?;
    assert_eq!(focused_label(&agent).as_deref(), Some("Overview"));
    let row = agent
        .arena()
        .iter()
        .find(|(_, n)| {
            n.visible && n.role == SemanticRole::ListItem && n.label.as_deref() == Some("Button")
        })
        .and_then(|(id, _)| zelo_core::effective_bounds(agent.arena(), id))
        .ok_or("Button row missing")?;
    agent.click_at(zelo_core::Point::new(
        row.x + row.width * 0.5,
        row.y + row.height * 0.5,
    ))?;
    agent.wait_until_quiescent(8)?;
    assert_eq!(agent.target().app().page(), PageId::Button);
    Ok(())
}

/// Remaining AX spot checks, deterministically at the AccessKit tree
/// level (the live System Events pass covers the same ground where the
/// host allows): the select panel's options and selected state, the
/// Colour Picker's three named sliders, and the Developer-info
/// disclosure gating its panels.
#[test]
fn ax_spot_checks_select_colour_picker_and_developer_info() -> Result<(), Box<dyn std::error::Error>>
{
    // Select: open the panel by AX Click, choose Beta, trigger follows.
    let mut agent = at(PageId::Select);
    agent.wait_until_quiescent(8)?;
    assert!(
        ax_click(&mut agent, "Choose an option")?,
        "AX Click on the select trigger"
    );
    agent.wait_until_quiescent(8)?;
    for option in ["Alpha", "Beta", "Gamma"] {
        assert!(
            ax_has(&agent, accesskit::Role::MenuItem, option),
            "{option} publishes as a MenuItem"
        );
    }
    assert!(ax_click(&mut agent, "Beta")?, "AX Click on the Beta option");
    agent.wait_until_quiescent(8)?;
    assert!(
        ax_has(&agent, accesskit::Role::ComboBox, "Beta"),
        "trigger now announces Beta as the ComboBox name"
    );

    // Colour Picker: Hue/Saturation/Value sliders with numeric values.
    let mut agent = at(PageId::ColorPicker);
    agent.wait_until_quiescent(8)?;
    let update = agent.target().access_tree(1.0).ok_or("access tree")?;
    for name in ["Hue", "Saturation", "Value"] {
        let slider = update
            .nodes
            .iter()
            .find(|(_, n)| n.role() == accesskit::Role::Slider && n.label() == Some(name))
            .ok_or_else(|| format!("{name} slider missing"))?;
        assert!(
            slider.1.numeric_value().is_some(),
            "{name} publishes a numeric value"
        );
        assert!(
            slider.1.supports_action(accesskit::Action::Increment),
            "{name} advertises Increment"
        );
    }

    // Developer info: panels exist only while the disclosure is open.
    let mut agent = at(PageId::Button);
    agent.wait_until_quiescent(8)?;
    let has_panel = |agent: &Agent<Runtime<Catalog>>| {
        agent.target().access_tree(1.0).is_some_and(|update| {
            update
                .nodes
                .iter()
                .any(|(_, n)| n.label() == Some("ACCESSIBILITY"))
        })
    };
    assert!(!has_panel(&agent), "a11y panel hidden while collapsed");
    assert!(
        ax_click(&mut agent, "Section Developer info")?,
        "AX Click on the Developer info disclosure"
    );
    agent.wait_until_quiescent(8)?;
    assert!(has_panel(&agent), "a11y panel mounted when opened");
    Ok(())
}

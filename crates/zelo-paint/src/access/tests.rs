use super::*;
use zelo_core::{
    Edges, FlexDirection, FramePhase, LayoutStyle, Node, SemanticRole, Size, compute_layout,
};

#[test]
fn accesskit_tree_mirrors_arena_ids_roles_and_bounds() -> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges::all(10.0),
            gap: 8.0,
            ..LayoutStyle::default()
        },
        role: SemanticRole::Container,
        label: Some("Root".to_owned()),
        ..Node::default()
    })?;
    let button = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        focused: true,
        label: Some("Save".to_owned()),
        text: Some("Save".to_owned()),
        layout: LayoutStyle {
            height: Some(32.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let hidden = arena.insert(Node {
        visible: false,
        label: Some("Hidden".to_owned()),
        ..Node::default()
    })?;
    arena.append_child(root, button)?;
    arena.append_child(root, hidden)?;

    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(200.0, 100.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    let update = build_tree_update(&arena, root, 2.0, Some(button));
    assert_eq!(update.nodes.len(), 2, "hidden nodes stay out of the tree");
    assert_eq!(update.focus, access_node_id(button));

    let tree = update.tree.as_ref();
    assert_eq!(tree.map(|tree| tree.root), Some(access_node_id(root)));
    assert_eq!(
        tree.and_then(|tree| tree.toolkit_name.clone()),
        Some("Zelo".to_owned())
    );

    let root_access = update
        .nodes
        .iter()
        .find(|(id, _)| *id == access_node_id(root))
        .map(|(_, node)| node);
    assert_eq!(
        root_access.map(|node| node.role()),
        Some(Role::GenericContainer)
    );
    assert_eq!(
        root_access.map(|node| node.children()),
        Some(&[access_node_id(button)][..])
    );

    let button_access = update
        .nodes
        .iter()
        .find(|(id, _)| *id == access_node_id(button))
        .map(|(_, node)| node)
        .ok_or("button missing from tree")?;
    assert_eq!(button_access.role(), Role::Button);
    assert_eq!(button_access.label(), Some("Save"));
    assert_eq!(
        button_access.bounds(),
        Some(access_bounds(
            arena.get(button).map(|n| n.bounds).unwrap_or(Rect::ZERO),
            2.0
        ))
    );
    assert!(button_access.supports_action(Action::Click));
    assert!(button_access.supports_action(Action::Focus));
    Ok(())
}

#[test]
fn accesskit_tree_carries_checked_numeric_expanded_and_disabled()
-> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            direction: FlexDirection::Column,
            gap: 4.0,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let checkbox = arena.insert(Node {
        role: SemanticRole::Checkbox,
        focusable: true,
        label: Some("Checkbox".to_owned()),
        checked: Some(true),
        layout: LayoutStyle {
            height: Some(24.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let slider = arena.insert(Node {
        role: SemanticRole::Slider,
        focusable: true,
        label: Some("Slider".to_owned()),
        numeric: Some(zelo_core::NumericValue::between(0.25, 0.0, 1.0)),
        layout: LayoutStyle {
            height: Some(24.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let toggle = arena.insert(Node {
        role: SemanticRole::Switch,
        focusable: true,
        label: Some("Switch".to_owned()),
        checked: Some(false),
        expanded: Some(true),
        layout: LayoutStyle {
            height: Some(24.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let disabled = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        disabled: true,
        label: Some("Disabled".to_owned()),
        layout: LayoutStyle {
            height: Some(24.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    for child in [checkbox, slider, toggle, disabled] {
        arena.append_child(root, child)?;
    }

    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(200.0, 200.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    let update = build_tree_update(&arena, root, 2.0, None);
    let find = |id: NodeId| {
        update
            .nodes
            .iter()
            .find(|(node, _)| *node == access_node_id(id))
            .map(|(_, node)| node)
    };

    let check = find(checkbox).ok_or("checkbox missing from tree")?;
    assert_eq!(check.role(), Role::CheckBox);
    assert_eq!(check.toggled(), Some(Toggled::True));
    assert!(check.supports_action(Action::Click));

    let range = find(slider).ok_or("slider missing from tree")?;
    assert_eq!(range.role(), Role::Slider);
    assert_eq!(range.numeric_value(), Some(0.25));
    assert_eq!(range.min_numeric_value(), Some(0.0));
    assert_eq!(range.max_numeric_value(), Some(1.0));

    let switch = find(toggle).ok_or("switch missing from tree")?;
    assert_eq!(switch.role(), Role::Switch);
    assert_eq!(switch.toggled(), Some(Toggled::False));
    assert_eq!(switch.is_expanded(), Some(true));

    let summary = summarize(&update);
    assert_eq!(summary.nodes, 5);
    assert_eq!(
        summary.toggled, 2,
        "checkbox and switch announce a toggled state"
    );
    assert_eq!(summary.numeric, 1, "the slider announces its value");
    assert_eq!(
        summary.expanded, 1,
        "the switch announces its expanded state"
    );
    assert_eq!(summary.disabled, 1, "the disabled button announces it");

    let inert = find(disabled).ok_or("disabled button missing from tree")?;
    assert!(inert.is_disabled(), "disabled state reaches assistive tech");
    assert!(
        !inert.supports_action(Action::Click),
        "a disabled control offers no click action"
    );
    assert!(
        !inert.supports_action(Action::Focus),
        "a disabled control takes no focus"
    );
    Ok(())
}

#[test]
fn selection_roles_announce_selected_not_toggled_and_names_synthesise()
-> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        role: SemanticRole::Container,
        layout: LayoutStyle {
            direction: FlexDirection::Column,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    // A checked tab: selected, never toggled.
    let tab = arena.insert(Node {
        role: SemanticRole::Tab,
        checked: Some(true),
        label: Some("Details".to_owned()),
        ..Node::default()
    })?;
    // A checked checkbox: toggled, never selected.
    let checkbox = arena.insert(Node {
        role: SemanticRole::Checkbox,
        checked: Some(false),
        label: Some("Accept".to_owned()),
        ..Node::default()
    })?;
    // An unlabeled button wrapping a text child: the name synthesises,
    // and the text is not duplicated as a value.
    let button = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        ..Node::default()
    })?;
    let caption = arena.insert(Node {
        role: SemanticRole::Text,
        text: Some("Delete file".to_owned()),
        ..Node::default()
    })?;
    arena.append_child(button, caption)?;
    // A text input keeps its content as the value.
    let input = arena.insert(Node {
        role: SemanticRole::TextInput,
        label: Some("Email".to_owned()),
        text: Some("a@b.c".to_owned()),
        ..Node::default()
    })?;
    for child in [tab, checkbox, button, input] {
        arena.append_child(root, child)?;
    }

    let update = build_tree_update(&arena, root, 1.0, None);
    let find = |id: NodeId| {
        update
            .nodes
            .iter()
            .find(|(node_id, _)| *node_id == access_node_id(id))
            .map(|(_, node)| node)
    };
    let tab = find(tab).ok_or("tab missing")?;
    assert_eq!(tab.is_selected(), Some(true));
    assert_eq!(tab.toggled(), None, "tabs never announce toggled");

    let checkbox = find(checkbox).ok_or("checkbox missing")?;
    assert_eq!(checkbox.toggled(), Some(Toggled::False));
    assert_eq!(checkbox.is_selected(), None);

    let button = find(button).ok_or("button missing")?;
    assert_eq!(
        button.label(),
        Some("Delete file"),
        "unlabeled controls take their name from descendant text"
    );
    assert_eq!(
        button.value(),
        None,
        "button text is not duplicated as value"
    );

    let input = find(input).ok_or("input missing")?;
    assert_eq!(input.value(), Some("a@b.c"), "inputs keep their value");
    Ok(())
}

#[test]
fn accesskit_tree_carries_invalid_required_description_and_live()
-> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        role: SemanticRole::Container,
        ..Node::default()
    })?;
    let field = arena.insert(Node {
        role: SemanticRole::TextInput,
        label: Some("Email".to_owned()),
        invalid: true,
        required: true,
        description: Some("Enter a valid email address.".to_owned()),
        ..Node::default()
    })?;
    let status = arena.insert(Node {
        role: SemanticRole::Text,
        text: Some("Saved".to_owned()),
        live: Some(Live::Assertive),
        ..Node::default()
    })?;
    arena.append_child(root, field)?;
    arena.append_child(root, status)?;

    let update = build_tree_update(&arena, root, 1.0, None);
    let find = |id: NodeId| {
        update
            .nodes
            .iter()
            .find(|(node_id, _)| *node_id == access_node_id(id))
            .map(|(_, node)| node)
    };
    let field_node = find(field).ok_or("field missing from tree")?;
    assert_eq!(field_node.invalid(), Some(accesskit::Invalid::True));
    assert!(field_node.is_required(), "required reaches assistive tech");
    assert_eq!(
        field_node.description(),
        Some("Enter a valid email address."),
        "error text linked as description"
    );
    let status_node = find(status).ok_or("status missing from tree")?;
    assert_eq!(status_node.live(), Some(accesskit::Live::Assertive));
    Ok(())
}

#[test]
fn dialog_is_modal_and_slider_advertises_increment_decrement()
-> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            direction: FlexDirection::Column,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let dialog = arena.insert(Node {
        role: SemanticRole::Dialog,
        label: Some("Settings".to_owned()),
        ..Node::default()
    })?;
    let slider = arena.insert(Node {
        role: SemanticRole::Slider,
        focusable: true,
        label: Some("Volume".to_owned()),
        numeric: Some(zelo_core::NumericValue::between(0.5, 0.0, 1.0)),
        ..Node::default()
    })?;
    let collapsed = arena.insert(Node {
        role: SemanticRole::TreeItem,
        focusable: true,
        label: Some("Folder".to_owned()),
        expanded: Some(false),
        ..Node::default()
    })?;
    let expanded = arena.insert(Node {
        role: SemanticRole::TreeItem,
        focusable: true,
        label: Some("Open folder".to_owned()),
        expanded: Some(true),
        ..Node::default()
    })?;
    for child in [dialog, slider, collapsed, expanded] {
        arena.append_child(root, child)?;
    }
    let update = build_tree_update(&arena, root, 1.0, None);
    let find = |id: NodeId| {
        update
            .nodes
            .iter()
            .find(|(node_id, _)| *node_id == access_node_id(id))
            .map(|(_, node)| node)
            .ok_or("node missing from tree")
    };
    assert!(find(dialog)?.is_modal(), "Dialog must be modal (T24a)");
    assert!(!find(slider)?.is_modal());
    let slider = find(slider)?;
    assert!(
        slider.supports_action(Action::Increment),
        "slider Increment"
    );
    assert!(
        slider.supports_action(Action::Decrement),
        "slider Decrement"
    );
    assert!(
        find(collapsed)?.supports_action(Action::Expand),
        "collapsed node advertises Expand"
    );
    assert!(
        !find(collapsed)?.supports_action(Action::Collapse),
        "collapsed node does not advertise Collapse"
    );
    assert!(find(expanded)?.supports_action(Action::Collapse));
    assert!(!find(expanded)?.supports_action(Action::Expand));
    Ok(())
}

#[test]
fn advertised_actions_follow_the_role() -> Result<(), Box<dyn std::error::Error>> {
    // The table is the specification (T24d): only supported actions are
    // advertised, and every advertised action has a runtime handler.
    let cases: [(SemanticRole, bool, Option<bool>, &[Action]); 6] = [
        // (role, focusable, expanded, expected extra actions beyond Focus/Click rules)
        (SemanticRole::Text, false, None, &[]),
        (SemanticRole::Button, true, None, &[Action::Click]),
        (SemanticRole::TextInput, true, None, &[]),
        (
            SemanticRole::Slider,
            true,
            None,
            &[Action::Click, Action::Increment, Action::Decrement],
        ),
        (SemanticRole::Heading, false, None, &[]),
        (SemanticRole::Dialog, false, None, &[]),
    ];
    let _ = cases;
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let mut ids = Vec::new();
    for (role, focusable, expanded, _) in &cases {
        let id = arena.insert(Node {
            role: *role,
            focusable: *focusable,
            expanded: *expanded,
            label: Some(format!("{role:?}")),
            ..Node::default()
        })?;
        arena.append_child(root, id)?;
        ids.push(id);
    }
    let update = build_tree_update(&arena, root, 1.0, None);
    for (id, (role, focusable, _, expected)) in ids.iter().zip(cases.iter()) {
        let node = update
            .nodes
            .iter()
            .find(|(node_id, _)| node_id == &access_node_id(*id))
            .map(|(_, node)| node)
            .ok_or("node missing")?;
        let supports = |action: Action| node.supports_action(action);
        assert_eq!(
            supports(Action::Focus),
            *focusable,
            "{role:?} Focus advertisement"
        );
        let click_expected = expected.contains(&Action::Click);
        assert_eq!(
            supports(Action::Click),
            click_expected,
            "{role:?} Click advertisement"
        );
        assert_eq!(
            supports(Action::Increment),
            expected.contains(&Action::Increment),
            "{role:?} Increment advertisement"
        );
        assert_eq!(
            supports(Action::Decrement),
            expected.contains(&Action::Decrement),
            "{role:?} Decrement advertisement"
        );
        assert!(
            !supports(Action::Expand) && !supports(Action::Collapse),
            "{role:?} must not advertise Expand/Collapse without expanded state"
        );
        if *role == SemanticRole::Dialog {
            assert!(node.is_modal(), "Dialog modal (T24a)");
        }
    }
    Ok(())
}

#[test]
fn labelled_control_exposes_one_name_not_a_duplicate_text_child()
-> Result<(), Box<dyn std::error::Error>> {
    // V6-22: checkbox_auto/radio_auto rows carry the label on the row
    // and paint the same words in a text child. The arena keeps both
    // (the text paints); the tree must expose the name once.
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let labelled_row = |arena: &mut Arena,
                        role: SemanticRole,
                        label: &str|
     -> Result<(NodeId, NodeId), Box<dyn std::error::Error>> {
        let row = arena.insert(Node {
            role,
            focusable: true,
            label: Some(label.to_owned()),
            ..Node::default()
        })?;
        let box_node = arena.insert(Node::default())?;
        arena.append_child(row, box_node)?;
        let text = arena.insert(Node {
            role: SemanticRole::Text,
            text: Some(label.to_owned()),
            label: Some(label.to_owned()),
            ..Node::default()
        })?;
        arena.append_child(row, text)?;
        Ok((row, text))
    };
    let (check_row, check_text) = labelled_row(&mut arena, SemanticRole::Checkbox, "Agree")?;
    let (radio_row, radio_text) = labelled_row(&mut arena, SemanticRole::Radio, "Choice A")?;
    for id in [check_row, radio_row] {
        arena.append_child(root, id)?;
    }

    let update = build_tree_update(&arena, root, 1.0, None);
    let find = |id: NodeId| {
        update
            .nodes
            .iter()
            .find(|(node_id, _)| *node_id == access_node_id(id))
            .map(|(_, node)| node)
    };
    for (row, text, name) in [
        (check_row, check_text, "Agree"),
        (radio_row, radio_text, "Choice A"),
    ] {
        assert!(arena.get(text).is_some(), "{name}: text stays in the arena");
        assert!(find(text).is_none(), "{name}: duplicate text not exposed");
        let row_node = find(row).ok_or("row missing from tree")?;
        assert_eq!(row_node.label(), Some(name), "{name}: one accessible name");
        assert!(
            !row_node.children().contains(&access_node_id(text)),
            "{name}: duplicate text absent from the parent's children"
        );
    }
    Ok(())
}

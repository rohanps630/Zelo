use super::*;
use zelo::app::AppEvent;
use zelo_core::{FlexDirection, FramePhase, LayoutStyle, Node, NumericValue, Size, compute_layout};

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
    assert_eq!(agree.aria_role, Some("checkbox"));
    assert_eq!(agree.checked, Some(true));
    assert_eq!(
        agree.selected, None,
        "checkboxes announce checked, not selected"
    );
    assert!(agree.supports_click && agree.supports_focus);
    assert_eq!(agree.parent, None, "the bare root container is pruned");

    assert_eq!(CONTAINER_ROLE, "group");
    assert_eq!(CONTAINER_LABEL, "Application controls");

    let volume = by_name("Volume").ok_or("slider missing")?;
    assert_eq!(volume.aria_role, Some("slider"));
    assert_eq!(volume.numeric, Some((0.25, Some(0.0), Some(1.0))));
    assert_eq!(
        value_text(0.6200000047683716),
        None,
        "no raw-float aria-valuetext is emitted"
    );

    let email = by_name("Email").ok_or("field missing")?;
    assert_eq!(email.aria_role, Some("textbox"));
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
    assert_eq!(
        saved.aria_role, None,
        "plain text carries no role attribute"
    );
    assert_eq!(saved.text.as_deref(), Some("Saved"), "text content remains");

    let src = by_name("src").ok_or("tree item missing")?;
    assert_eq!(src.aria_role, Some("treeitem"));
    assert_eq!(src.level, Some(1));
    assert_eq!(src.expanded, Some(false));

    let bounds = agree.bounds;
    assert!(!bounds.is_empty(), "laid-out checkbox has bounds");
    let events = crate::state::click_events(agree);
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
    assert_eq!(crate::state::focus_budget(&arena), 6, "4 focusable + slack");
    Ok(())
}

#[test]
fn web_mirror_inherits_disabled_ancestor() -> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let container = arena.insert(Node {
        role: SemanticRole::Group,
        label: Some("Locked".to_owned()),
        disabled: true,
        ..Node::default()
    })?;
    let child = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Save".to_owned()),
        ..Node::default()
    })?;
    arena.append_child(container, child)?;
    arena.append_child(root, container)?;
    let nodes = mirror_nodes(&arena, root);
    let save = nodes
        .iter()
        .find(|node| node.name.as_deref() == Some("Save"))
        .ok_or("save button missing")?;
    assert!(save.disabled, "enabled-looking child inherits disabled");
    assert!(!save.supports_click, "disabled child advertises no Click");
    assert!(!save.supports_focus, "disabled child advertises no Focus");
    Ok(())
}

#[test]
fn failed_canvas_upload_preserves_previous_accessibility_mirror() {
    assert!(
        !crate::state::mirror_sync_after_present(true, false),
        "a failed canvas upload must not advance the accessibility mirror"
    );
    assert!(!crate::state::mirror_sync_after_present(false, true));
    assert!(crate::state::mirror_sync_after_present(true, true));
}

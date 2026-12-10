//! `SetTextSelection` publication (T24e): byte ranges on text nodes
//! publish as AccessKit character indices addressing the node itself;
//! the action is advertised only on enabled text inputs.

use super::*;
use zelo_core::{FramePhase, Node, SemanticRole, Size, compute_layout};

struct Fixture {
    arena: Arena,
    root: NodeId,
    input: NodeId,
    disabled_input: NodeId,
    bare_input: NodeId,
    button: NodeId,
}

fn fixture(selection: (usize, usize)) -> Result<Fixture, Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        role: SemanticRole::Container,
        ..Node::default()
    })?;
    // "héllo": bytes h=0, é=1..3, l=3, l=4, o=5; characters 0..=5.
    let input = arena.insert(Node {
        role: SemanticRole::TextInput,
        focusable: true,
        label: Some("Name".to_owned()),
        text: Some("héllo".to_owned()),
        selection: Some(selection),
        ..Node::default()
    })?;
    let disabled_input = arena.insert(Node {
        role: SemanticRole::TextInput,
        disabled: true,
        label: Some("Off".to_owned()),
        text: Some("héllo".to_owned()),
        selection: Some((0, 2)),
        ..Node::default()
    })?;
    let bare_input = arena.insert(Node {
        role: SemanticRole::TextInput,
        focusable: true,
        label: Some("Bare".to_owned()),
        text: Some("héllo".to_owned()),
        ..Node::default()
    })?;
    let button = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Plain".to_owned()),
        text: Some("héllo".to_owned()),
        selection: Some((1, 5)),
        ..Node::default()
    })?;
    for child in [input, disabled_input, bare_input, button] {
        arena.append_child(root, child)?;
    }
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(300.0, 200.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    Ok(Fixture {
        arena,
        root,
        input,
        disabled_input,
        bare_input,
        button,
    })
}

fn access_node(
    update: &TreeUpdate,
    id: NodeId,
) -> Result<&AccessNode, Box<dyn std::error::Error>> {
    update
        .nodes
        .iter()
        .find(|(node_id, _)| *node_id == access_node_id(id))
        .map(|(_, node)| node)
        .ok_or_else(|| "node missing from access tree".into())
}

#[test]
fn text_input_publishes_byte_selection_as_character_indices()
-> Result<(), Box<dyn std::error::Error>> {
    let fx = fixture((1, 5))?;
    let update = build_tree_update(&fx.arena, fx.root, 1.0, Some(fx.input));
    let node = access_node(&update, fx.input)?;
    let selection = node.text_selection().ok_or("selection published")?;
    assert_eq!(selection.anchor.node, access_node_id(fx.input));
    assert_eq!(selection.anchor.character_index, 1, "byte 1 is character 1");
    assert_eq!(selection.focus.node, access_node_id(fx.input));
    assert_eq!(
        selection.focus.character_index, 4,
        "byte 5 (before o) is character 4"
    );
    assert!(node.supports_action(Action::SetTextSelection));
    Ok(())
}

#[test]
fn mid_character_bytes_floor_to_the_preceding_boundary() -> Result<(), Box<dyn std::error::Error>> {
    // Byte 2 is inside é; byte 4 is the second 'l'.
    let fx = fixture((2, 4))?;
    let update = build_tree_update(&fx.arena, fx.root, 1.0, Some(fx.input));
    let node = access_node(&update, fx.input)?;
    let selection = node.text_selection().ok_or("selection published")?;
    assert_eq!(
        selection.anchor.character_index, 1,
        "byte 2 floors to byte 1"
    );
    assert_eq!(selection.focus.character_index, 3, "byte 4 is character 3");
    Ok(())
}

#[test]
fn action_is_advertised_only_on_enabled_text_inputs() -> Result<(), Box<dyn std::error::Error>> {
    let fx = fixture((1, 5))?;
    let update = build_tree_update(&fx.arena, fx.root, 1.0, None);

    let disabled = access_node(&update, fx.disabled_input)?;
    assert!(!disabled.supports_action(Action::SetTextSelection));

    let bare = access_node(&update, fx.bare_input)?;
    assert!(
        bare.supports_action(Action::SetTextSelection),
        "advertised even before any selection exists"
    );
    assert!(
        bare.text_selection().is_none(),
        "nothing published without a selection"
    );

    let button = access_node(&update, fx.button)?;
    assert!(!button.supports_action(Action::SetTextSelection));
    assert!(
        button.text_selection().is_none(),
        "non-text roles never publish a text selection"
    );
    Ok(())
}

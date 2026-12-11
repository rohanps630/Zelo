//! Semantic JSON state (Phase 4, V6-11): `dump_semantic_json` carries
//! the control state assistive technology announces — checked, numeric
//! value/min/max, expanded, disabled, invalid, required, description,
//! live politeness, level, string value, and advertised actions — so
//! agents can assert the accessibility contract from the JSON alone.

use zelo::prelude::*;
use zelo_harness::dump_semantic_json;

/// The JSON object segment for `label`: from its `"label"` field to the
/// next node's `"label"` field (or the end of the dump). Field order in
/// `SemanticNode` puts the state fields after `label`, so containment
/// in this segment attributes the state to the named node.
fn node_segment<'a>(json: &'a str, label: &str) -> &'a str {
    let needle = format!("\"label\": \"{label}\"");
    let start = json.find(&needle).unwrap_or(usize::MAX);
    assert!(
        start != usize::MAX,
        "no JSON node labelled {label:?}:\n{json}"
    );
    let rest = &json[start + needle.len()..];
    let end = rest.find("\"label\":").unwrap_or(rest.len());
    &json[start..start + needle.len() + end]
}

fn has(segment: &str, needle: &str, label: &str) {
    assert!(
        segment.contains(needle),
        "{label:?} JSON should contain {needle:?}:\n{segment}"
    );
}

#[test]
fn semantic_json_carries_every_announced_state() -> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            direction: FlexDirection::Column,
            gap: 4.0,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let child = |arena: &mut Arena, node: Node| -> Result<NodeId, PhaseError> {
        let id = arena.insert(node)?;
        arena.append_child(root, id)?;
        Ok(id)
    };
    let row = |fields: Node| Node {
        layout: LayoutStyle {
            height: Some(24.0),
            ..LayoutStyle::default()
        },
        ..fields
    };
    child(
        &mut arena,
        row(Node {
            role: SemanticRole::Checkbox,
            focusable: true,
            focused: true,
            label: Some("Agree".to_owned()),
            checked: Some(true),
            ..Node::default()
        }),
    )?;
    child(
        &mut arena,
        row(Node {
            role: SemanticRole::Slider,
            focusable: true,
            label: Some("Volume".to_owned()),
            numeric: Some(NumericValue::between(0.25, 0.0, 1.0)),
            ..Node::default()
        }),
    )?;
    child(
        &mut arena,
        row(Node {
            role: SemanticRole::Switch,
            focusable: true,
            label: Some("Power".to_owned()),
            checked: Some(false),
            expanded: Some(true),
            ..Node::default()
        }),
    )?;
    child(
        &mut arena,
        row(Node {
            role: SemanticRole::TreeItem,
            focusable: true,
            label: Some("Folder".to_owned()),
            expanded: Some(false),
            level: Some(2),
            ..Node::default()
        }),
    )?;
    child(
        &mut arena,
        row(Node {
            role: SemanticRole::Button,
            focusable: true,
            disabled: true,
            label: Some("Delete".to_owned()),
            ..Node::default()
        }),
    )?;
    child(
        &mut arena,
        row(Node {
            role: SemanticRole::TextInput,
            focusable: true,
            label: Some("Email".to_owned()),
            text: Some("a@b.c".to_owned()),
            invalid: true,
            required: true,
            description: Some("Enter a valid email address.".to_owned()),
            ..Node::default()
        }),
    )?;
    child(
        &mut arena,
        row(Node {
            role: SemanticRole::Text,
            label: Some("Saved".to_owned()),
            text: Some("Saved".to_owned()),
            live: Some(Live::Polite),
            ..Node::default()
        }),
    )?;

    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(400.0, 400.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    let json = dump_semantic_json(&arena)?;

    let agree = node_segment(&json, "Agree");
    has(agree, "\"checked\": true", "Agree");
    has(agree, "\"focused\": true", "Agree");
    has(agree, "\"Click\"", "Agree");
    has(agree, "\"Focus\"", "Agree");

    let volume = node_segment(&json, "Volume");
    has(volume, "\"numeric_value\": 0.25", "Volume");
    has(volume, "\"numeric_min\": 0.0", "Volume");
    has(volume, "\"numeric_max\": 1.0", "Volume");
    has(volume, "\"Increment\"", "Volume");
    has(volume, "\"Decrement\"", "Volume");

    let power = node_segment(&json, "Power");
    has(power, "\"checked\": false", "Power");
    has(power, "\"expanded\": true", "Power");
    has(power, "\"Collapse\"", "Power");

    let folder = node_segment(&json, "Folder");
    has(folder, "\"expanded\": false", "Folder");
    has(folder, "\"level\": 2", "Folder");
    has(folder, "\"Expand\"", "Folder");

    let delete = node_segment(&json, "Delete");
    has(delete, "\"disabled\": true", "Delete");
    has(delete, "\"actions\": []", "Delete");

    let email = node_segment(&json, "Email");
    has(email, "\"invalid\": true", "Email");
    has(email, "\"required\": true", "Email");
    has(
        email,
        "\"description\": \"Enter a valid email address.\"",
        "Email",
    );
    has(email, "\"value\": \"a@b.c\"", "Email");
    has(email, "\"SetTextSelection\"", "Email");
    assert!(
        !email.contains("\"Click\""),
        "a text input advertises no Click:\n{email}"
    );

    let saved = node_segment(&json, "Saved");
    has(saved, "\"live\": \"Polite\"", "Saved");
    Ok(())
}

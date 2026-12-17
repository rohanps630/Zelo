//! Component accessibility contracts (Phase 4, V6-22): a labelled
//! checkbox/radio row exposes exactly one accessible name (the row's
//! label) even though a text child paints the same words; an
//! unlabeled control's synthesised name is not re-exposed through its
//! caption; a non-duplicate text sibling stays in the tree; and
//! table/tree structures publish their row/cell/level relationships.

use accesskit::{Action, Role, Toggled};
use zelo::paint::access::{access_node_id, build_tree_update};
use zelo::prelude::*;

#[path = "../examples/notes.rs"]
mod notes;

type BoxResult<T> = Result<T, Box<dyn std::error::Error>>;

fn find(update: &accesskit::TreeUpdate, id: NodeId) -> Option<&accesskit::Node> {
    update
        .nodes
        .iter()
        .find(|(node_id, _)| *node_id == access_node_id(id))
        .map(|(_, node)| node)
}

fn named_count(update: &accesskit::TreeUpdate, label: &str) -> usize {
    update
        .nodes
        .iter()
        .filter(|(_, node)| node.label() == Some(label))
        .count()
}

#[test]
fn labelled_auto_checkbox_and_radio_expose_one_name() -> BoxResult<()> {
    let theme = Theme::dark();

    let mut arena = Arena::new();
    let root = checkbox_auto(&theme, "Agree", true, true).mount(&mut arena)?;
    let update = build_tree_update(&arena, root, 1.0, None);
    let row = find(&update, root).ok_or("checkbox row missing")?;
    assert_eq!(row.role(), Role::CheckBox);
    assert_eq!(row.label(), Some("Agree"));
    assert_eq!(row.toggled(), Some(Toggled::True));
    assert_eq!(named_count(&update, "Agree"), 1, "the name appears once");
    // Semantic-only fix: the painted text child stays in the arena.
    let paints_label = arena.get(root).is_some_and(|node| {
        node.children.iter().any(|child| {
            arena.get(*child).is_some_and(|child| {
                child.role == SemanticRole::Text && child.text.as_deref() == Some("Agree")
            })
        })
    });
    assert!(
        paints_label,
        "the label text child still paints from the arena"
    );

    let mut arena = Arena::new();
    let root = radio_auto(&theme, "Choice A", true, true).mount(&mut arena)?;
    let update = build_tree_update(&arena, root, 1.0, None);
    let row = find(&update, root).ok_or("radio row missing")?;
    assert_eq!(row.role(), Role::RadioButton);
    assert_eq!(row.label(), Some("Choice A"));
    assert_eq!(row.toggled(), Some(Toggled::True));
    assert_eq!(named_count(&update, "Choice A"), 1, "the name appears once");
    Ok(())
}

#[test]
fn synthesised_name_caption_is_not_reexposed_but_other_text_stays() -> BoxResult<()> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    // Unlabeled button: name synthesises from the caption, so the
    // caption itself is the duplicate and is not exposed.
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
    // A labelled checkbox with an unrelated note: the note stays.
    let check = arena.insert(Node {
        role: SemanticRole::Checkbox,
        focusable: true,
        label: Some("Agree".to_owned()),
        checked: Some(false),
        ..Node::default()
    })?;
    let dupe = arena.insert(Node {
        role: SemanticRole::Text,
        text: Some("Agree".to_owned()),
        ..Node::default()
    })?;
    let note = arena.insert(Node {
        role: SemanticRole::Text,
        text: Some("Required".to_owned()),
        ..Node::default()
    })?;
    arena.append_child(check, dupe)?;
    arena.append_child(check, note)?;
    arena.append_child(root, button)?;
    arena.append_child(root, check)?;

    let update = build_tree_update(&arena, root, 1.0, None);
    assert_eq!(
        find(&update, button).and_then(|node| node.label()),
        Some("Delete file"),
        "synthesised name on the control"
    );
    assert!(find(&update, caption).is_none(), "caption not re-exposed");
    assert!(
        find(&update, dupe).is_none(),
        "duplicate label text not exposed"
    );
    assert!(
        find(&update, note).is_some(),
        "unrelated text stays exposed"
    );
    assert_eq!(named_count(&update, "Agree"), 1);
    assert_eq!(named_count(&update, "Delete file"), 1);
    Ok(())
}

#[test]
fn table_rows_cells_and_headers_keep_their_relationships() -> BoxResult<()> {
    let mut arena = Arena::new();
    let table = arena.insert(Node {
        role: SemanticRole::Table,
        label: Some("Data".to_owned()),
        ..Node::default()
    })?;
    let labelled = |arena: &mut Arena, role: SemanticRole, label: &str| -> BoxResult<NodeId> {
        Ok(arena.insert(Node {
            role,
            label: Some(label.to_owned()),
            ..Node::default()
        })?)
    };
    let header_row = labelled(&mut arena, SemanticRole::TableRow, "Header")?;
    let col_file = labelled(&mut arena, SemanticRole::ColumnHeader, "File")?;
    let col_size = labelled(&mut arena, SemanticRole::ColumnHeader, "Size")?;
    arena.append_child(header_row, col_file)?;
    arena.append_child(header_row, col_size)?;
    let row = arena.insert(Node {
        role: SemanticRole::TableRow,
        label: Some("Table row 0".to_owned()),
        checked: Some(true),
        ..Node::default()
    })?;
    let cell_name = labelled(&mut arena, SemanticRole::Cell, "a.txt")?;
    let cell_size = labelled(&mut arena, SemanticRole::Cell, "12 KB")?;
    arena.append_child(row, cell_name)?;
    arena.append_child(row, cell_size)?;
    arena.append_child(table, header_row)?;
    arena.append_child(table, row)?;

    let update = build_tree_update(&arena, table, 1.0, None);
    let table_node = find(&update, table).ok_or("table missing")?;
    assert_eq!(
        table_node.children(),
        &[access_node_id(header_row), access_node_id(row)][..],
        "table owns header and data rows"
    );
    let header = find(&update, header_row).ok_or("header row missing")?;
    assert_eq!(header.role(), Role::Row);
    assert_eq!(
        header.children(),
        &[access_node_id(col_file), access_node_id(col_size)][..]
    );
    assert_eq!(
        find(&update, col_file).map(|node| node.role()),
        Some(Role::ColumnHeader)
    );
    let data = find(&update, row).ok_or("data row missing")?;
    assert_eq!(data.is_selected(), Some(true), "checked row is selected");
    assert_eq!(data.toggled(), None, "rows never announce toggled");
    assert_eq!(
        data.children(),
        &[access_node_id(cell_name), access_node_id(cell_size)][..]
    );
    assert_eq!(
        find(&update, cell_name).map(|node| node.role()),
        Some(Role::Cell)
    );
    Ok(())
}

#[test]
fn tree_items_publish_nesting_level_and_expand_actions() -> BoxResult<()> {
    let mut arena = Arena::new();
    let item = |arena: &mut Arena,
                label: &str,
                level: u32,
                expanded: bool,
                checked: Option<bool>|
     -> BoxResult<NodeId> {
        Ok(arena.insert(Node {
            role: SemanticRole::TreeItem,
            focusable: true,
            label: Some(label.to_owned()),
            level: Some(level),
            expanded: Some(expanded),
            checked,
            ..Node::default()
        })?)
    };
    let src = item(&mut arena, "src", 0, true, Some(true))?;
    let widgets = item(&mut arena, "widgets", 1, false, None)?;
    let button_rs = item(&mut arena, "button.rs", 2, false, None)?;
    arena.append_child(widgets, button_rs)?;
    arena.append_child(src, widgets)?;

    let update = build_tree_update(&arena, src, 1.0, None);
    let src_node = find(&update, src).ok_or("src missing")?;
    assert_eq!(src_node.role(), Role::TreeItem);
    assert_eq!(src_node.level(), Some(0));
    assert_eq!(src_node.is_expanded(), Some(true));
    assert_eq!(src_node.is_selected(), Some(true));
    assert!(src_node.supports_action(Action::Collapse));
    assert_eq!(src_node.children(), &[access_node_id(widgets)][..]);

    let widgets_node = find(&update, widgets).ok_or("widgets missing")?;
    assert_eq!(widgets_node.level(), Some(1));
    assert_eq!(widgets_node.is_expanded(), Some(false));
    assert!(widgets_node.supports_action(Action::Expand));
    assert_eq!(widgets_node.children(), &[access_node_id(button_rs)][..]);

    let leaf = find(&update, button_rs).ok_or("button.rs missing")?;
    assert_eq!(leaf.level(), Some(2));
    assert_eq!(leaf.label(), Some("button.rs"));
    Ok(())
}

/// The keyboard-only completion script documented in
/// `docs/ACCESSIBILITY.md`: no pointer anywhere — Tab to the draft,
/// type, Tab to "Add note", Enter, Tab to "About", Enter, Escape.
/// Proves the reference app completes end to end on keyboard focus
/// and activation alone (the machine-checkable half of the AT
/// checklist; the screen-reader announcements stay manual).
#[test]
fn notes_example_completes_with_keyboard_only() -> BoxResult<()> {
    use zelo_harness::Agent;

    fn focused_label(agent: &Agent<Runtime<notes::NotesApp>>) -> Option<String> {
        let arena = agent.arena();
        arena
            .focused()
            .and_then(|id| arena.get(id))
            .and_then(|node| node.label.clone())
    }
    fn tab_until(
        agent: &mut Agent<Runtime<notes::NotesApp>>,
        label: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        for _ in 0..24 {
            if focused_label(agent).as_deref() == Some(label) {
                return Ok(());
            }
            agent.press_key(Key::Tab)?;
        }
        assert!(
            focused_label(agent).as_deref() == Some(label),
            "Tab never reached {label:?} (focused: {:?})",
            focused_label(agent)
        );
        Ok(())
    }

    let _entry = notes::main as fn() -> std::process::ExitCode;
    let mut agent = Agent::new(
        Runtime::new(notes::NotesApp::new(), Size::new(560.0, 420.0)),
        1.0,
    );
    // 90ms paint transitions need ~11 frames at the harness's 120Hz step.
    agent.wait_until_quiescent(16)?;

    tab_until(&mut agent, "Note")?;
    agent.type_text("keyboard note")?;
    assert_eq!(agent.target().app().draft.text(), "keyboard note");

    tab_until(&mut agent, "Add note")?;
    agent.press_key(Key::Enter)?;
    assert_eq!(agent.target().app().notes.len(), 1, "Enter saves the note");
    assert_eq!(agent.target().app().notes[0].1, "keyboard note");
    assert_eq!(
        agent.target().app().draft.text(),
        "",
        "draft clears after save"
    );

    tab_until(&mut agent, "About")?;
    agent.press_key(Key::Enter)?;
    assert!(agent.target().app().dialog_open, "Enter opens the dialog");
    agent.press_key(Key::Escape)?;
    assert!(
        !agent.target().app().dialog_open,
        "Escape dismisses the dialog"
    );
    Ok(())
}

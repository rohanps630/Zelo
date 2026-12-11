//! Component-contract gap probes (Phase 7a): the semantics the contract
//! table in `docs/COMPONENT_CONTRACTS.md` promises must be the semantics
//! the widgets actually emit. Each test names the gap it pins.

use zelo_core::{Node, SemanticRole, TextAlign};
use zelo_kit::{
    InteractionState, PlannedNode, SortOrder, TableColumn, TableState, Theme, select, select_auto,
    table, table_auto,
};

fn walk(plan: &PlannedNode, out: &mut Vec<Node>) {
    out.push(plan.node.clone());
    for child in &plan.children {
        walk(child, out);
    }
}

fn nodes(el: zelo_kit::El) -> Vec<Node> {
    let mut out = Vec::new();
    walk(&el.into_plan(), &mut out);
    out
}

/// First node matching `pred`; the test fails (not panics) when absent.
macro_rules! find_node {
    ($nodes:expr, $pred:expr, $what:literal) => {{
        let found = $nodes.iter().find($pred);
        assert!(found.is_some(), "missing {}", $what);
        match found {
            Some(node) => node.clone(),
            None => Node::default(),
        }
    }};
}

fn columns() -> [TableColumn<'static>; 3] {
    [
        TableColumn::new("Name", 120.0).sortable(),
        TableColumn::new("Size", 80.0)
            .align(TextAlign::End)
            .sortable(),
        TableColumn::new("Kind", 90.0),
    ]
}

fn rows() -> Vec<Vec<String>> {
    vec![
        vec!["b.txt".to_owned(), "20".to_owned(), "text".to_owned()],
        vec!["a.txt".to_owned(), "10".to_owned(), "text".to_owned()],
    ]
}

#[test]
fn table_auto_emits_table_cell_and_columnheader_roles() {
    let theme = Theme::dark();
    let mut state = TableState::new();
    state.sort = Some((0, SortOrder::Ascending));
    let all = nodes(table_auto(&theme, &columns(), &rows(), &mut state, 120.0));

    assert_eq!(
        all.first().map(|node| node.role),
        Some(SemanticRole::Table),
        "the table root must carry the Table role"
    );
    let size_header = find_node!(
        all,
        |node: &&Node| node.label.as_deref() == Some("Size"),
        "Size header node"
    );
    assert_eq!(
        size_header.role,
        SemanticRole::Button,
        "a sortable header stays an activatable button"
    );
    let name_header = find_node!(
        all,
        |node: &&Node| node.label.as_deref() == Some("Name"),
        "Name header node"
    );
    assert_eq!(
        name_header.description.as_deref(),
        Some("Sorted ascending"),
        "the active sort must be announced, not only painted as an arrow"
    );
    let kind_header = find_node!(
        all,
        |node: &&Node| node.role == SemanticRole::ColumnHeader,
        "non-sortable header must be a ColumnHeader"
    );
    assert_eq!(kind_header.text.as_deref(), Some("Kind"));
    let cell = find_node!(
        all,
        |node: &&Node| node.text.as_deref() == Some("a.txt"),
        "body cell node"
    );
    assert_eq!(
        cell.role,
        SemanticRole::Cell,
        "body cells must carry the Cell role"
    );
}

#[test]
fn styled_table_emits_table_cell_and_columnheader_roles() {
    let theme = Theme::dark();
    let mut state = TableState::new();
    state.sort = Some((1, SortOrder::Descending));
    let all = nodes(table(
        &theme,
        &columns(),
        &rows(),
        &mut state,
        120.0,
        |_| InteractionState::IDLE,
    ));

    assert_eq!(
        all.first().map(|node| node.role),
        Some(SemanticRole::Table),
        "the styled table root must carry the Table role"
    );
    assert!(
        all.iter()
            .any(|node| node.role == SemanticRole::ColumnHeader),
        "styled table must emit a ColumnHeader for non-sortable columns"
    );
    assert!(
        all.iter()
            .any(|node| node.role == SemanticRole::Cell && node.text.as_deref() == Some("b.txt")),
        "styled table body cells must carry the Cell role"
    );
    let size_header = find_node!(
        all,
        |node: &&Node| node.label.as_deref() == Some("Size"),
        "Size header node"
    );
    assert_eq!(
        size_header.description.as_deref(),
        Some("Sorted descending"),
        "descending sort must be announced on the header"
    );
}

#[test]
fn select_triggers_announce_collapsed_until_opened() {
    let theme = Theme::dark();

    let auto = nodes(select_auto(&theme, "Choose", None, true));
    let trigger = find_node!(
        auto,
        |node: &&Node| node.role == SemanticRole::ComboBox,
        "select_auto trigger"
    );
    assert_eq!(
        trigger.expanded,
        Some(false),
        "a standalone select_auto trigger is collapsed, not unknown"
    );

    let styled = nodes(select(&theme, "Choose", None, InteractionState::IDLE));
    let trigger = find_node!(
        styled,
        |node: &&Node| node.role == SemanticRole::ComboBox,
        "select trigger"
    );
    assert_eq!(
        trigger.expanded,
        Some(false),
        "a standalone select trigger is collapsed, not unknown"
    );
}

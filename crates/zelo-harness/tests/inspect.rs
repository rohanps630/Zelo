//! Task 7D: harness-side inspect dumps for a tiny app — each topic returns
//! its expected shape, and the focus topic names the focused node (with its
//! construction site in debug builds).

use serde_json::Value;
use zelo::prelude::*;
use zelo_harness::{Agent, InspectTopic, inspect};

struct TinyApp {
    name: TextEdit,
}

impl TinyApp {
    fn new() -> Self {
        Self {
            name: TextEdit::single_line().with_label("Name"),
        }
    }
}

impl App for TinyApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col().key("root").p(12.0).gap(8.0).children([
            text("Title").fg(theme.text),
            button_auto(&theme, "Save", ButtonVariant::Primary, true),
            self.name.view_auto(&theme, true).w(240.0),
        ])
    }
}

fn tiny_agent() -> Result<Agent<Runtime<TinyApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(Runtime::new(TinyApp::new(), Size::new(360.0, 240.0)), 1.0);
    agent.wait_until_quiescent(8)?;
    Ok(agent)
}

#[test]
fn tree_topic_describes_the_tiny_app() -> Result<(), Box<dyn std::error::Error>> {
    let agent = tiny_agent()?;
    let tree = inspect(&agent, InspectTopic::Tree);
    assert_eq!(tree.get("topic").and_then(Value::as_str), Some("tree"));
    let nodes = tree.get("nodes").and_then(Value::as_u64).unwrap_or(0);
    assert!(nodes >= 4, "root, title, button, field at least: {nodes}");
    assert!(
        tree.get("roles")
            .is_some_and(|roles| roles.get("Button").is_some()),
        "roles histogram carries Button: {tree}"
    );
    Ok(())
}

#[test]
fn layout_and_diagnostics_topics_are_clean_for_the_tiny_app()
-> Result<(), Box<dyn std::error::Error>> {
    let agent = tiny_agent()?;
    let layout = inspect(&agent, InspectTopic::Layout);
    assert_eq!(layout.get("topic").and_then(Value::as_str), Some("layout"));
    assert_eq!(layout.get("violations").and_then(Value::as_u64), Some(0));
    assert!(
        layout.get("diagnostics").is_some(),
        "ranked report attached"
    );

    let diagnostics = inspect(&agent, InspectTopic::Diagnostics);
    assert_eq!(
        diagnostics.get("topic").and_then(Value::as_str),
        Some("diagnostics")
    );
    let total = diagnostics
        .get("report")
        .and_then(|report| report.get("total"))
        .and_then(Value::as_u64);
    assert_eq!(total, Some(0), "no invariant findings: {diagnostics}");
    assert!(diagnostics.get("runtime").is_some_and(Value::is_array));
    Ok(())
}

#[test]
fn focus_topic_names_the_focused_node() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = tiny_agent()?;
    agent.press_key(Key::Tab)?;

    let focus = inspect(&agent, InspectTopic::Focus);
    assert_eq!(focus.get("topic").and_then(Value::as_str), Some("focus"));
    let focused = focus.get("focused").cloned().unwrap_or_default();
    assert_eq!(
        focused.get("label").and_then(Value::as_str),
        Some("Save"),
        "Tab reaches the Save button first: {focus}"
    );
    assert!(focused.get("at").is_some(), "the node entry carries `at`");
    #[cfg(debug_assertions)]
    if let Some(at) = focused.get("at").and_then(Value::as_str) {
        assert!(
            at.replace('\\', "/").contains("tests/inspect.rs"),
            "site is this test file: {at}"
        );
    }
    Ok(())
}

#[test]
fn a11y_topic_counts_the_semantic_tree() -> Result<(), Box<dyn std::error::Error>> {
    let agent = tiny_agent()?;
    let a11y = inspect(&agent, InspectTopic::A11y);
    assert_eq!(a11y.get("topic").and_then(Value::as_str), Some("a11y"));
    let semantic = a11y
        .get("semantic_nodes")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    assert!(semantic > 0, "semantic nodes present: {a11y}");
    assert!(
        a11y.get("roles")
            .is_some_and(|roles| roles.get("Button").is_some()),
        "Button role announced: {a11y}"
    );
    Ok(())
}

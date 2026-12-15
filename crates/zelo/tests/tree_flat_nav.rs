//! Flat kit tree Left/Right navigation: `tree`/`tree_auto` emit flat
//! sibling rows carrying `level`, so Right on an expanded row must
//! focus its first child row and Left on a child row must focus its
//! parent row (the nested-shape fallback in `keyboard_nav` is kept).

use zelo::prelude::*;
use zelo_kit::tree;

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
}

fn key<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>, key: Key) {
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(key, Modifiers::NONE),
    });
    frame(rt);
}

fn tab<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    key(rt, Key::Tab);
}

fn sample_roots() -> Vec<TreeNode> {
    vec![
        TreeNode::with_children(
            "src",
            vec![TreeNode::new("main.rs"), TreeNode::new("other.rs")],
        ),
        TreeNode::new("README.md"),
    ]
}

fn deep_roots() -> Vec<TreeNode> {
    vec![TreeNode::with_children(
        "src",
        vec![
            TreeNode::with_children("lib", vec![TreeNode::new("leaf.rs")]),
            TreeNode::new("main.rs"),
        ],
    )]
}

struct FlatAutoApp {
    roots: Vec<TreeNode>,
    state: TreeState,
}

impl App for FlatAutoApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .w(300.0)
            .h(300.0)
            .child(tree_auto(&Theme::light(), &self.roots, &self.state, true))
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Activate { label, .. } = e
            && let Some(label) = label
        {
            match label.as_str() {
                "src" => {
                    self.state.toggle(&[0]);
                }
                "lib" => {
                    self.state.toggle(&[0, 0]);
                }
                _ => {}
            }
            return Update::Rebuild;
        }
        Update::None
    }
}

struct FlatStyledApp {
    roots: Vec<TreeNode>,
    state: TreeState,
}

impl App for FlatStyledApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .w(300.0)
            .h(300.0)
            .child(tree(&Theme::light(), &self.roots, &self.state, |_| {
                InteractionState::IDLE
            }))
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn expanded_auto_app() -> Runtime<FlatAutoApp> {
    let mut state = TreeState::new();
    state.expand(&[0]);
    Runtime::new(
        FlatAutoApp {
            roots: sample_roots(),
            state,
        },
        Size::new(300.0, 300.0),
    )
}

#[test]
fn right_on_expanded_flat_row_focuses_first_child() {
    let mut rt = expanded_auto_app();
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("src".to_owned()));
    key(&mut rt, Key::ArrowRight);
    assert_eq!(
        rt.focused_label(),
        Some("main.rs".to_owned()),
        "Right on an expanded flat row focuses its first child row"
    );
}

#[test]
fn left_on_flat_child_focuses_parent() {
    let mut rt = expanded_auto_app();
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("src".to_owned()));
    key(&mut rt, Key::ArrowDown);
    assert_eq!(rt.focused_label(), Some("main.rs".to_owned()));
    key(&mut rt, Key::ArrowLeft);
    assert_eq!(
        rt.focused_label(),
        Some("src".to_owned()),
        "Left on a flat child row focuses its parent row"
    );
}

#[test]
fn left_on_second_child_skips_same_level_sibling_to_parent() {
    let mut rt = expanded_auto_app();
    frame(&mut rt);
    tab(&mut rt);
    key(&mut rt, Key::ArrowDown);
    key(&mut rt, Key::ArrowDown);
    assert_eq!(rt.focused_label(), Some("other.rs".to_owned()));
    key(&mut rt, Key::ArrowLeft);
    assert_eq!(
        rt.focused_label(),
        Some("src".to_owned()),
        "Left finds the nearest previous row one level up"
    );
}

#[test]
fn left_on_deep_flat_child_focuses_immediate_parent() {
    let mut state = TreeState::new();
    state.expand(&[0]);
    state.expand(&[0, 0]);
    let mut rt = Runtime::new(
        FlatAutoApp {
            roots: deep_roots(),
            state,
        },
        Size::new(300.0, 300.0),
    );
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("src".to_owned()));
    key(&mut rt, Key::ArrowDown);
    assert_eq!(rt.focused_label(), Some("lib".to_owned()));
    key(&mut rt, Key::ArrowDown);
    assert_eq!(rt.focused_label(), Some("leaf.rs".to_owned()));
    key(&mut rt, Key::ArrowLeft);
    assert_eq!(rt.focused_label(), Some("lib".to_owned()));
    // Right on the now-focused expanded branch descends again.
    key(&mut rt, Key::ArrowRight);
    assert_eq!(rt.focused_label(), Some("leaf.rs".to_owned()));
}

#[test]
fn left_on_top_level_collapsed_flat_row_stays() {
    let mut rt = Runtime::new(
        FlatAutoApp {
            roots: sample_roots(),
            state: TreeState::new(),
        },
        Size::new(300.0, 300.0),
    );
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("src".to_owned()));
    key(&mut rt, Key::ArrowLeft);
    assert_eq!(
        rt.focused_label(),
        Some("src".to_owned()),
        "Left on a top-level collapsed row stays put"
    );
}

#[test]
fn right_on_flat_leaf_stays() {
    let mut rt = expanded_auto_app();
    frame(&mut rt);
    tab(&mut rt);
    key(&mut rt, Key::ArrowDown);
    assert_eq!(rt.focused_label(), Some("main.rs".to_owned()));
    key(&mut rt, Key::ArrowRight);
    assert_eq!(
        rt.focused_label(),
        Some("main.rs".to_owned()),
        "Right on a leaf row stays put"
    );
}

#[test]
fn right_on_collapsed_flat_row_expands_then_descends() {
    let mut rt = Runtime::new(
        FlatAutoApp {
            roots: sample_roots(),
            state: TreeState::new(),
        },
        Size::new(300.0, 300.0),
    );
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("src".to_owned()));
    key(&mut rt, Key::ArrowRight);
    assert!(
        rt.app().state.is_expanded(&[0]),
        "Right on a collapsed flat row expands it via Activate"
    );
    assert_eq!(rt.focused_label(), Some("src".to_owned()));
    frame(&mut rt);
    key(&mut rt, Key::ArrowRight);
    assert_eq!(
        rt.focused_label(),
        Some("main.rs".to_owned()),
        "Right on the now-expanded row focuses its first child"
    );
}

fn flat_row(label: &'static str, level: u32, expanded: Option<bool>, disabled: bool) -> El {
    let mut row = El::new()
        .role(SemanticRole::TreeItem)
        .key(label)
        .label(label)
        .level(level)
        .focusable(!disabled)
        .disabled(disabled)
        .w(150.0)
        .h(20.0);
    if let Some(expanded) = expanded {
        row = row.expanded(expanded);
    }
    row
}

struct DisabledParentApp;

impl App for DisabledParentApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(300.0).h(200.0).children([
            flat_row("A", 1, Some(true), false),
            flat_row("B", 1, Some(true), true),
            flat_row("b1", 2, None, false),
        ])
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn left_on_child_of_disabled_flat_parent_stays() {
    let mut rt = Runtime::new(DisabledParentApp, Size::new(300.0, 200.0));
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("A".to_owned()));
    key(&mut rt, Key::ArrowDown);
    assert_eq!(rt.focused_label(), Some("b1".to_owned()));
    key(&mut rt, Key::ArrowLeft);
    assert_eq!(
        rt.focused_label(),
        Some("b1".to_owned()),
        "Left must not skip the disabled parent row B and land on A"
    );
}

#[test]
fn styled_flat_tree_right_and_left_move_between_parent_and_child() {
    let mut state = TreeState::new();
    state.expand(&[0]);
    let mut rt = Runtime::new(
        FlatStyledApp {
            roots: sample_roots(),
            state,
        },
        Size::new(300.0, 300.0),
    );
    frame(&mut rt);
    tab(&mut rt);
    assert_eq!(rt.focused_label(), Some("src".to_owned()));
    key(&mut rt, Key::ArrowRight);
    assert_eq!(
        rt.focused_label(),
        Some("main.rs".to_owned()),
        "styled tree: Right on expanded row focuses first child"
    );
    key(&mut rt, Key::ArrowLeft);
    assert_eq!(
        rt.focused_label(),
        Some("src".to_owned()),
        "styled tree: Left on child focuses parent"
    );
}

//! T28e tree level: tree rows announce their zero-based depth on the
//! node (`Node.level`), in both the styled and the `*_auto` forms, so
//! the AccessKit mapping can publish `aria-level`. Rows that never set
//! a level leave it unset.

use zelo_core::{Arena, FramePhase, Size, compute_layout};
use zelo_kit::{El, InteractionState, Theme, TreeNode, TreeState, tree, tree_auto};

fn mount(el: El) -> Result<Arena, Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = el.w(480.0).h(480.0).mount(&mut arena)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(480.0, 480.0))?;
    Ok(arena)
}

fn level_of(arena: &Arena, label: &str) -> Option<Option<u32>> {
    arena
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some(label))
        .map(|(_, node)| node.level)
}

fn sample_tree() -> Vec<TreeNode> {
    vec![TreeNode::with_children(
        "src",
        vec![TreeNode::with_children(
            "lib",
            vec![TreeNode::new("leaf.rs")],
        )],
    )]
}

#[test]
fn styled_tree_rows_carry_their_depth_as_level() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    let roots = sample_tree();
    let mut state = TreeState::new();
    state.expand(&[0]);
    state.expand(&[0, 0]);
    let arena = mount(tree(&theme, &roots, &state, |_| InteractionState::IDLE))?;
    assert_eq!(level_of(&arena, "src"), Some(Some(0)), "roots are level 0");
    assert_eq!(
        level_of(&arena, "lib"),
        Some(Some(1)),
        "children are level 1"
    );
    assert_eq!(
        level_of(&arena, "leaf.rs"),
        Some(Some(2)),
        "grandchildren are level 2 (leaves announce level too)"
    );
    Ok(())
}

#[test]
fn auto_tree_rows_carry_their_depth_as_level() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    let roots = sample_tree();
    let mut state = TreeState::new();
    state.expand(&[0]);
    state.expand(&[0, 0]);
    let arena = mount(tree_auto(&theme, &roots, &state, true))?;
    assert_eq!(level_of(&arena, "src"), Some(Some(0)));
    assert_eq!(level_of(&arena, "lib"), Some(Some(1)));
    assert_eq!(level_of(&arena, "leaf.rs"), Some(Some(2)));
    Ok(())
}

#[test]
fn collapsed_rows_still_announce_level() -> Result<(), Box<dyn std::error::Error>> {
    // Level is structural, not visibility-of-children: a collapsed
    // root announces level 0 even though its child never mounts.
    let theme = Theme::dark();
    let roots = sample_tree();
    let arena = mount(tree(&theme, &roots, &TreeState::new(), |_| {
        InteractionState::IDLE
    }))?;
    assert_eq!(level_of(&arena, "src"), Some(Some(0)));
    assert_eq!(
        level_of(&arena, "lib"),
        None,
        "collapsed child never mounts"
    );
    Ok(())
}

#[test]
fn el_level_builder_sets_the_node_level() -> Result<(), Box<dyn std::error::Error>> {
    let arena = mount(El::new().level(3).label("deep"))?;
    assert_eq!(level_of(&arena, "deep"), Some(Some(3)));
    let arena = mount(El::new().label("plain"))?;
    assert_eq!(
        level_of(&arena, "plain"),
        Some(None),
        "unset level stays None"
    );
    Ok(())
}

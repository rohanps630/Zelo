//! Deep-tree hardening: element trees built from nested data (file trees,
//! org charts) must neither overflow the stack on drop nor recurse without
//! bound in plan/mount. Depth is capped at `MAX_EL_DEPTH` (truncation is
//! documented on `El::into_plan`); teardown is iterative.

use zelo_core::Arena;
use zelo_kit::{El, col};

fn deep_chain(depth: usize) -> El {
    let mut el = El::new();
    for _ in 0..depth {
        el = col().child(el);
    }
    el
}

#[test]
fn dropping_a_deep_element_tree_does_not_overflow_the_stack() {
    let el = deep_chain(8192);
    drop(el);
}

#[test]
fn deep_plans_truncate_at_the_depth_cap_and_mount_cleanly() -> Result<(), Box<dyn std::error::Error>>
{
    let plan = deep_chain(8192).into_plan();
    let count = plan.node_count();
    assert!(
        count <= zelo_kit::MAX_EL_DEPTH + 1,
        "plan truncated at the cap, got {count} nodes"
    );
    let mut arena = Arena::new();
    let root = plan.mount(&mut arena)?;
    assert_eq!(arena.len(), count);
    assert!(arena.get(root).is_some());
    Ok(())
}

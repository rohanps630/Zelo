//! Deep-view stack safety (T10c): stages of the pipeline on a 2 MiB
//! debug test thread, plus the full runtime at depth 512 and 600.

use zelo::prelude::*;

fn deep_el(depth: usize) -> El {
    let mut el = text("leaf");
    for _ in 0..depth {
        el = col().child(el);
    }
    el
}

struct DeepApp {
    depth: usize,
}

impl App for DeepApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        deep_el(self.depth)
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn on_small_stack<F: FnOnce() + Send + 'static>(f: F) -> bool {
    let handle = std::thread::Builder::new().stack_size(2 << 20).spawn(f);
    match handle {
        Ok(h) => h.join().is_ok(),
        Err(_) => false,
    }
}

#[test]
fn stage_plan_and_mount_on_small_stack() {
    let ok = on_small_stack(|| {
        let plan = deep_el(512).into_plan();
        let mut arena = Arena::new();
        let root = plan.mount(&mut arena);
        assert!(root.is_ok(), "mount at depth 512 must succeed: {root:?}");
    });
    assert!(ok, "plan+mount overflowed a 2 MiB stack");
}

#[test]
fn stage_layout_on_small_stack() {
    let ok = on_small_stack(|| {
        let plan = deep_el(512).into_plan();
        let mut arena = Arena::new();
        let root = plan.mount(&mut arena);
        let Ok(root) = root else {
            return;
        };
        assert!(
            arena
                .transition_phase(zelo_core::FramePhase::LayoutFlush)
                .is_ok()
        );
        let mut engine = zelo_core::LayoutEngine::new();
        let result = engine.compute(&mut arena, root, Size::new(200.0, 200.0));
        assert!(result.is_ok(), "layout at depth 512: {result:?}");
    });
    assert!(ok, "layout overflowed a 2 MiB stack");
}

#[test]
fn stage_emit_hit_focus_access_on_small_stack() {
    let ok = on_small_stack(|| {
        let plan = deep_el(512).into_plan();
        let mut arena = Arena::new();
        let Ok(root) = plan.mount(&mut arena) else {
            return;
        };
        assert!(
            arena
                .transition_phase(zelo_core::FramePhase::LayoutFlush)
                .is_ok()
        );
        let mut engine = zelo_core::LayoutEngine::new();
        let _ = engine.compute(&mut arena, root, Size::new(200.0, 200.0));
        assert!(
            arena
                .transition_phase(zelo_core::FramePhase::PaintReadOnly)
                .is_ok()
        );
        let mut paint_arena = zelo::paint::PaintArena::new();
        let mut dirty = zelo::paint::DirtyRegions::new();
        let mut list = paint_arena.begin_frame(1.0);
        zelo::paint::emit_arena(&arena, root, &mut list, &mut dirty);
        let _ = zelo_core::hit_test(&arena, root, Point::new(5.0, 5.0));
        let _ = zelo_core::collect_focusable(&arena, root);
        let _ = zelo_paint::access::build_tree_update(&arena, root, 1.0, None);
        assert!(
            arena
                .transition_phase(zelo_core::FramePhase::InputMutation)
                .is_ok()
        );
        let _ = arena.remove_subtree(root);
    });
    assert!(ok, "emit/hit/focus/access/remove overflowed a 2 MiB stack");
}

#[test]
fn deep_view_512_renders_on_small_stack() {
    let ok = on_small_stack(|| {
        let mut rt = Runtime::new(DeepApp { depth: 512 }, Size::new(200.0, 200.0));
        rt.frame_with_dt(200, 200, 1.0 / 60.0);
        assert!(
            rt.last_error().is_none(),
            "depth 512: {:?}",
            rt.last_error()
        );
    });
    assert!(ok, "depth-512 runtime frame overflowed a 2 MiB stack");
}

#[test]
fn deep_view_600_truncates_and_reports_on_small_stack() {
    let ok = on_small_stack(|| {
        let mut rt = Runtime::new(DeepApp { depth: 600 }, Size::new(200.0, 200.0));
        rt.frame_with_dt(200, 200, 1.0 / 60.0);
        assert!(
            rt.last_error().is_some(),
            "depth 600 must report truncation, not silently drop"
        );
    });
    assert!(ok, "depth-600 runtime frame overflowed a 2 MiB stack");
}

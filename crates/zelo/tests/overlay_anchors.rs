//! P2-11 anchored-overlay coordinate tests: the overlay and its anchor
//! resolve in the same effective (offset-carrying) space, so a translated
//! parent, nested offsets and a moving anchor all stay aligned.

use zelo::core::OverlaySide;
use zelo::harness::Agent;
use zelo::prelude::*;

struct TranslateApp {
    parent_offset: f32,
    nested_offset: f32,
    anchor_offset: f32,
    anchored: bool,
    tip_offset: f32,
}

impl TranslateApp {
    fn new() -> Self {
        Self {
            parent_offset: 24.0,
            nested_offset: 8.0,
            anchor_offset: 0.0,
            anchored: true,
            tip_offset: 0.0,
        }
    }
}

impl App for TranslateApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let anchor_button = button("Anchor")
            .key("anchor")
            .w(90.0)
            .h(28.0)
            .offset(Point::new(self.anchor_offset, 0.0));
        let inner = row()
            .key("inner")
            .w(240.0)
            .h(60.0)
            .offset(Point::new(self.nested_offset, 0.0))
            .child(anchor_button);
        let mut tip = col()
            .key("tip")
            .w(120.0)
            .h(40.0)
            .bg(Color::rgb(220, 220, 220))
            .offset(Point::new(self.tip_offset, 0.0));
        if self.anchored {
            tip = tip.anchor(
                NodeKey::path(&["root", "parent", "inner", "anchor"]),
                OverlaySide::Below,
            );
        }
        let parent = row()
            .key("parent")
            .w(240.0)
            .h(60.0)
            .offset(Point::new(self.parent_offset, self.parent_offset))
            .child(inner);
        col().key("root").w(400.0).h(300.0).children([parent, tip])
    }
}

fn bounds(agent: &Agent<Runtime<TranslateApp>>, key: NodeKey) -> Option<Rect> {
    let (id, _) = agent
        .arena()
        .iter()
        .find(|(_, node)| node.key == Some(key))?;
    zelo::core::effective_bounds(agent.arena(), id)
}

#[test]
fn anchored_overlay_in_translated_parent() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(TranslateApp::new(), Size::new(400.0, 300.0)),
        1.0,
    );
    agent.wait_until_quiescent(8)?;
    let anchor = bounds(
        &agent,
        NodeKey::path(&["root", "parent", "inner", "anchor"]),
    );
    let tip = bounds(&agent, NodeKey::path(&["root", "tip"]));
    assert!(anchor.is_some() && tip.is_some());
    if let (Some(anchor), Some(tip)) = (anchor, tip) {
        assert!(
            (tip.x - anchor.x).abs() <= 1.5,
            "the overlay aligns under a translated parent: tip {tip:?} anchor {anchor:?}"
        );
        assert!(
            (tip.y - (anchor.bottom() + 4.0)).abs() <= 1.5,
            "the overlay sits 4px below its anchor: tip {tip:?} anchor {anchor:?}"
        );
    }
    Ok(())
}

#[test]
fn nested_offsets_keep_anchor_alignment() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = TranslateApp::new();
    app.nested_offset = 40.0;
    let mut agent = Agent::new(Runtime::new(app, Size::new(400.0, 300.0)), 1.0);
    agent.wait_until_quiescent(8)?;
    let anchor = bounds(
        &agent,
        NodeKey::path(&["root", "parent", "inner", "anchor"]),
    );
    let tip = bounds(&agent, NodeKey::path(&["root", "tip"]));
    if let (Some(anchor), Some(tip)) = (anchor, tip) {
        assert!(
            (tip.x - anchor.x).abs() <= 1.5,
            "nested offsets keep the overlay aligned: tip {tip:?} anchor {anchor:?}"
        );
    }
    Ok(())
}

#[test]
fn moving_anchor_updates_without_drift() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(TranslateApp::new(), Size::new(400.0, 300.0)),
        1.0,
    );
    agent.wait_until_quiescent(8)?;
    for step in [10.0_f32, 30.0, 60.0] {
        agent.target_mut().app_mut().anchor_offset = step;
        agent.target_mut().rebuild();
        agent.wait_until_quiescent(8)?;
        let anchor = bounds(
            &agent,
            NodeKey::path(&["root", "parent", "inner", "anchor"]),
        );
        let tip = bounds(&agent, NodeKey::path(&["root", "tip"]));
        if let (Some(anchor), Some(tip)) = (anchor, tip) {
            assert!(
                (tip.x - anchor.x).abs() <= 1.5,
                "step {step}: overlay follows without drift: tip {tip:?} anchor {anchor:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn translated_anchor_and_overlay_remain_aligned() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = TranslateApp::new();
    app.tip_offset = 20.0;
    app.parent_offset = 60.0;
    let mut agent = Agent::new(Runtime::new(app, Size::new(400.0, 300.0)), 1.0);
    agent.wait_until_quiescent(8)?;
    let anchor = bounds(
        &agent,
        NodeKey::path(&["root", "parent", "inner", "anchor"]),
    );
    let tip = bounds(&agent, NodeKey::path(&["root", "tip"]));
    if let (Some(anchor), Some(tip)) = (anchor, tip) {
        // The overlay's own paint offset shifts it from the resolved
        // anchor position: the placement is exact before that offset.
        assert!(
            (tip.x - (anchor.x + 20.0)).abs() <= 1.5,
            "a translated overlay still lands on its anchor: tip {tip:?} anchor {anchor:?}"
        );
    }
    Ok(())
}

#[test]
fn anchor_removal_does_not_retain_stale_geometry() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(TranslateApp::new(), Size::new(400.0, 300.0)),
        1.0,
    );
    agent.wait_until_quiescent(8)?;
    agent.target_mut().app_mut().anchored = false;
    agent.target_mut().rebuild();
    agent.wait_until_quiescent(8)?;
    let tip = bounds(&agent, NodeKey::path(&["root", "tip"]));
    let anchor = bounds(
        &agent,
        NodeKey::path(&["root", "parent", "inner", "anchor"]),
    )
    .unwrap_or(Rect::ZERO);
    if let Some(tip) = tip {
        assert!(
            (tip.x - anchor.x).abs() > 1.5 || (tip.y - anchor.bottom()).abs() > 1.5,
            "after removal the overlay is laid out normally, not stuck on the anchor"
        );
    }
    Ok(())
}

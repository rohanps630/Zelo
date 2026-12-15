//! B8/ADR 0010: anchored overlays resolve after layout — a long tooltip
//! near the right edge clamps inside the viewport, settled frames run no
//! extra layout pass, and frame phases stay legal.

use zelo::core::OverlaySide;
use zelo::harness::Agent;
use zelo::prelude::*;

struct AnchorApp {
    anchored: bool,
}

impl App for AnchorApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let mut tip = col()
            .key("tip")
            .w(220.0)
            .h(60.0)
            .bg(theme.surface_elevated)
            .child(text("A fairly long tooltip text that needs room").fg(theme.text));
        if self.anchored {
            tip = tip.anchor(
                NodeKey::path(&["root", "bar", "anchor-btn"]),
                OverlaySide::Below,
            );
        }
        col().key("root").w(300.0).h(200.0).children([
            row()
                .key("bar")
                .w(300.0)
                .justify(JustifyContent::End)
                .child(button("Tip").key("anchor-btn")),
            tip,
        ])
    }
}

fn node(agent: &Agent<Runtime<AnchorApp>>, path: &[&str]) -> Option<zelo::core::Node> {
    let key = NodeKey::path(path);
    agent
        .arena()
        .iter()
        .find(|(_, node)| node.key == Some(key))
        .map(|(_, node)| node.clone())
}

#[test]
fn anchored_tooltip_clamps_inside_the_viewport() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(AnchorApp { anchored: true }, Size::new(300.0, 200.0)),
        1.0,
    );
    agent.wait_until_quiescent(8)?;

    let anchor = node(&agent, &["root", "bar", "anchor-btn"]).ok_or("anchor mounted")?;
    let tip = node(&agent, &["root", "tip"]).ok_or("tooltip mounted")?;
    assert!(
        tip.bounds.right() <= 300.5 && tip.bounds.x >= -0.5,
        "tooltip clamped inside the viewport: {:?}",
        tip.bounds
    );
    assert!(
        tip.bounds.y >= anchor.bounds.bottom() - 0.5,
        "tooltip sits below its anchor: tip {:?} anchor {:?}",
        tip.bounds,
        anchor.bounds
    );
    assert!(
        agent.target().last_error().is_none(),
        "frame phases stayed legal: {:?}",
        agent.target().last_error()
    );

    // Settled: further frames run no extra layout pass.
    let settled_passes = agent.target().layout_passes();
    agent.frame();
    agent.frame();
    assert_eq!(
        agent.target().layout_passes(),
        settled_passes,
        "no second layout pass once the anchor position settled"
    );
    Ok(())
}

#[test]
fn no_anchored_overlay_means_no_extra_pass() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(AnchorApp { anchored: false }, Size::new(300.0, 200.0)),
        1.0,
    );
    agent.frame();
    let first = agent.target().layout_passes();
    agent.frame();
    agent.frame();
    assert_eq!(
        agent.target().layout_passes(),
        first,
        "fresh frames skip layout entirely without anchors"
    );
    Ok(())
}

//! B6/ADR 0008: `text_direction(Rtl)` mirrors row flow (first child
//! rightmost), LTR is unchanged, and nested rows inherit the direction.

use zelo::harness::Agent;
use zelo::prelude::*;

struct DirApp {
    rtl: bool,
}

impl App for DirApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let direction = if self.rtl {
            Direction::Rtl
        } else {
            Direction::Ltr
        };
        col()
            .key("root")
            .w(300.0)
            .h(120.0)
            .text_direction(direction)
            .children([
                row().key("main").text_direction(direction).children([
                    text("one").key("b1").w(50.0).h(20.0),
                    text("two").key("b2").w(50.0).h(20.0),
                    text("three").key("b3").w(50.0).h(20.0),
                ]),
                row().key("nested").children([
                    text("a").key("c1").w(40.0).h(20.0),
                    text("b").key("c2").w(40.0).h(20.0),
                ]),
            ])
    }
}

fn x_of(agent: &Agent<Runtime<DirApp>>, path: &[&str]) -> f32 {
    let key = NodeKey::path(path);
    agent
        .arena()
        .iter()
        .find(|(_, node)| node.key == Some(key))
        .map(|(_, node)| node.bounds.x)
        .unwrap_or(f32::NAN)
}

fn settled(rtl: bool) -> Result<Agent<Runtime<DirApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(Runtime::new(DirApp { rtl }, Size::new(320.0, 200.0)), 1.0);
    agent.wait_until_quiescent(8)?;
    Ok(agent)
}

#[test]
fn rtl_rows_flow_right_to_left_and_nested_rows_inherit() -> Result<(), Box<dyn std::error::Error>> {
    let agent = settled(true)?;
    let b1 = x_of(&agent, &["root", "main", "b1"]);
    let b2 = x_of(&agent, &["root", "main", "b2"]);
    let b3 = x_of(&agent, &["root", "main", "b3"]);
    assert!(
        b1 > b2 && b2 > b3,
        "RTL: first child rightmost ({b1} > {b2} > {b3})"
    );
    let c1 = x_of(&agent, &["root", "nested", "c1"]);
    let c2 = x_of(&agent, &["root", "nested", "c2"]);
    assert!(c1 > c2, "nested row inherits RTL ({c1} > {c2})");
    Ok(())
}

#[test]
fn ltr_rows_are_unchanged() -> Result<(), Box<dyn std::error::Error>> {
    let agent = settled(false)?;
    let b1 = x_of(&agent, &["root", "main", "b1"]);
    let b2 = x_of(&agent, &["root", "main", "b2"]);
    let b3 = x_of(&agent, &["root", "main", "b3"]);
    assert!(
        b1 < b2 && b2 < b3,
        "LTR: first child leftmost ({b1} < {b2} < {b3})"
    );
    Ok(())
}

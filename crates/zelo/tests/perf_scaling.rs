//! Reproducible scaling measurement (V6-5): hover cost at four tree sizes
//! on both hover paths, as one `scale ...` line per count.
//!
//! The declarative path (`hover_bg`, view never reads interaction state)
//! carries a real release budget (10k rows <= 3 ms). The rebuild path
//! (view reads `cx.hovered_label()`) is measured and printed only —
//! Phase 6 owns its target. Debug builds print nothing (the numbers
//! would be meaningless); the budget runs in release CI.

use std::time::Instant;

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo_core::{Color, Point, Size};
use zelo_harness::{Agent, HarnessTarget};
use zelo_kit::{El, button, col};

const ROW_HEIGHT: f32 = 20.0;
const COUNTS: [usize; 4] = [100, 1_000, 4_000, 10_000];
const SAMPLES: u32 = 12;

/// Declarative hover: the view never reads interaction state, so hover
/// repaints only the entered row.
struct DeclarativeGrid {
    count: usize,
}

impl App for DeclarativeGrid {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().children((0..self.count).map(|index| {
            button(format!("Row {index}"))
                .h(ROW_HEIGHT)
                .bg(Color::rgb(30, 32, 38))
                .hover_bg(Color::rgb(52, 58, 70))
        }))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

/// Rebuild hover: the view reads interaction state, so every hover
/// rebuilds the whole tree.
struct RebuildGrid {
    count: usize,
}

impl App for RebuildGrid {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let hovered = cx.hovered_label();
        col().children((0..self.count).map(|index| {
            let label = format!("Row {index}");
            let bg = if hovered.as_deref() == Some(label.as_str()) {
                Color::rgb(52, 58, 70)
            } else {
                Color::rgb(30, 32, 38)
            };
            button(label).h(ROW_HEIGHT).bg(bg)
        }))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn row_center(index: usize) -> Point {
    Point::new(20.0, (index as f32 + 0.5) * ROW_HEIGHT)
}

/// Mean milliseconds of `SAMPLES` alternating hover frames (rows 5/6).
fn alternating_hover<A: App>(mut agent: Agent<Runtime<A>>) -> f64 {
    let warm = agent.wait_until_quiescent(8);
    assert!(warm.is_ok(), "grid must settle: {warm:?}");
    let start = Instant::now();
    for step in 0..SAMPLES {
        let row = if step % 2 == 0 { 5 } else { 6 };
        agent.target_mut().pointer_move(row_center(row));
        let _ = agent.frame();
    }
    start.elapsed().as_secs_f64() * 1.0e3 / f64::from(SAMPLES)
}

#[test]
fn hover_cost_scales_with_tree_size() -> Result<(), Box<dyn std::error::Error>> {
    if cfg!(debug_assertions) {
        return Ok(());
    }
    let mut declarative_10k_ms = 0.0_f64;
    for &count in &COUNTS {
        let declarative = alternating_hover(Agent::new(
            Runtime::new(DeclarativeGrid { count }, Size::new(400.0, 800.0)),
            1.0,
        ));
        let rebuild = alternating_hover(Agent::new(
            Runtime::new(RebuildGrid { count }, Size::new(400.0, 800.0)),
            1.0,
        ));
        println!("scale count={count} declarative_ms={declarative:.3} rebuild_ms={rebuild:.3}");
        if count == 10_000 {
            declarative_10k_ms = declarative;
        }
    }
    assert!(
        declarative_10k_ms <= 3.0,
        "declarative hover at 10k rows took {declarative_10k_ms:.3} ms (limit 3 ms)"
    );
    Ok(())
}

//! Hover perf budget, extracted from `perf_budgets.rs` for the
//! per-file LOC ratchet (pure move): rows paint hover purely from
//! declarative styles, so hover transitions at any scale must skip
//! rebuilds and stay within the per-frame budget (median timing).

use std::time::{Duration, Instant};

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo_core::{Color, Point, Size};
use zelo_harness::{Agent, HarnessTarget};
use zelo_kit::{El, button, col};

/// Rows paint hover purely from declarative styles: zero rebuilds at any scale.
struct HoverGrid {
    count: usize,
    row_height: f32,
    views: u32,
}

impl App for HoverGrid {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        self.views = self.views.saturating_add(1);
        col().children((0..self.count).map(|index| {
            button(format!("Row {index}"))
                .h(self.row_height)
                .bg(Color::rgb(30, 32, 38))
                .hover_bg(Color::rgb(52, 58, 70))
                .focus_bg(Color::rgb(52, 58, 70))
                .focus_border_width(2.0)
                .focus_border_color(Color::rgb(110, 168, 254))
        }))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn row_center(index: usize, row_height: f32) -> Point {
    Point::new(20.0, (index as f32 + 0.5) * row_height)
}

#[test]
fn hover_transitions_skip_rebuilds_at_every_scale() -> Result<(), Box<dyn std::error::Error>> {
    // 16 px rows leave each label a zero-height text box (8 px padding):
    // the renderer must still cull those runs outside the hover repaint.
    let cases = [100_usize, 1_000, 4_000, 10_000]
        .into_iter()
        .flat_map(|count| [(count, 20.0_f32), (count, 16.0)]);
    for (count, row_height) in cases {
        let mut agent = Agent::new(
            Runtime::new(
                HoverGrid {
                    count,
                    row_height,
                    views: 0,
                },
                Size::new(400.0, 800.0),
            ),
            1.0,
        );
        agent.wait_until_quiescent(8)?;
        let settled_views = agent.target().app().views;

        // Hover in: exactly the entered row repaints, no rebuild.
        agent.target_mut().pointer_move(row_center(5, row_height));
        assert!(agent.frame(), "hover-in repaints the row");
        assert_eq!(
            agent.target().app().views,
            settled_views,
            "{count} nodes: hover-in must not rebuild the view"
        );
        assert!(
            agent.target().last_dirty().as_slice().len() <= 1,
            "{count} nodes: hover-in dirties one region, got {:?}",
            agent.target().last_dirty().as_slice()
        );

        // Hover across: old + new rows only, still no rebuild.
        agent.target_mut().pointer_move(row_center(6, row_height));
        assert!(agent.frame(), "hover-across repaints both rows");
        assert_eq!(
            agent.target().app().views,
            settled_views,
            "{count} nodes: hover-across must not rebuild the view"
        );
        assert!(
            agent.target().last_dirty().as_slice().len() <= 2,
            "{count} nodes: hover-across dirties at most two regions"
        );

        // Timed alternating hovers (steady-state cost per transition).
        // Median, not mean (same rationale as the idle budget): on a
        // loaded shared CI runner a single scheduling spike inflates
        // the mean past budget while the median stays representative
        // — observed remotely 2026-12-17 (mean 3.050ms vs 3ms budget
        // at 10000 nodes, all other scales well under).
        let samples = 20_usize;
        let mut times: Vec<Duration> = Vec::with_capacity(samples);
        for step in 0..samples {
            let row = if step % 2 == 0 { 5 } else { 6 };
            agent.target_mut().pointer_move(row_center(row, row_height));
            let hop_start = Instant::now();
            let _ = agent.frame();
            times.push(hop_start.elapsed());
        }
        times.sort_unstable();
        let per_frame = times[samples / 2];
        println!(
            "hover_scale count={count} row_height={row_height} per_frame_ms={:.3}",
            per_frame.as_secs_f64() * 1.0e3
        );
        assert_eq!(
            agent.target().app().views,
            settled_views,
            "{count} nodes: no hover ever rebuilt the view"
        );
        let budget = if cfg!(debug_assertions) {
            Duration::from_millis(50)
        } else if count <= 1_000 {
            Duration::from_millis(1)
        } else if count <= 4_000 {
            Duration::from_millis(2)
        } else {
            Duration::from_millis(3)
        };
        assert!(
            per_frame <= budget,
            "{count} nodes: hover frame {per_frame:?} exceeds {budget:?}"
        );
    }
    Ok(())
}

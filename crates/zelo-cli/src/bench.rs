//! `zelo bench`: catalog cold/hover/scroll/idle frames plus the Phase 6
//! grid scaling rows, measured headlessly through the harness Agent.

use std::time::Instant;

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo::catalog::Catalog;
use zelo::kit::{El, Theme, VirtualList, col, text};
use zelo_core::{Color, Point, Size};
use zelo_harness::{Agent, BenchOptions, HOVER_SPARKLINE_BUDGET_MS, HarnessTarget, bench_app};

use crate::{BENCH_ROW_HEIGHT, BENCH_ROWS, CATALOG_VIEWPORT};

/// A 100,000-row virtualized list: the hardest scroll case in the docs.
struct ListBench {
    list: zelo_kit::VirtualList,
}

impl App for ListBench {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        self.list.set_viewport_height(CATALOG_VIEWPORT.height);
        let list = &self.list;
        let range = list.visible_range();
        let lead = list.lead_offset();
        let trailing = list.trailing_height();
        let rows: Vec<El> = range
            .map(|index| {
                text(format!("Row {index}"))
                    .font_size(13.0)
                    .fg(theme.text)
                    .px(12.0, 6.0)
                    .h(BENCH_ROW_HEIGHT)
            })
            .collect();
        col()
            .w(CATALOG_VIEWPORT.width)
            .h(CATALOG_VIEWPORT.height)
            .p(0.0)
            .gap(0.0)
            .bg(theme.bg)
            .overflow(zelo_core::Overflow::Hidden)
            .child(
                col()
                    .p(0.0)
                    .gap(0.0)
                    .scroll_offset(lead)
                    .children(rows)
                    .child(col().p(0.0).gap(0.0).h(trailing)),
            )
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Scroll { delta_y, .. } = event {
            let before = self.list.offset();
            self.list.wheel(delta_y / BENCH_ROW_HEIGHT);
            if self.list.offset() != before {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

/// Measures the catalog through the shared harness bench core
/// (`bench_app`), plus the Phase 6 grid scaling rows this CLI owns.
pub fn run_bench(dpr: f32, json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let dpr = dpr.max(1.0);
    let options = BenchOptions::new().viewport(CATALOG_VIEWPORT).dpr(dpr);
    let catalog = bench_app(
        |opts| Agent::new(Runtime::new(Catalog::new(), opts.viewport), opts.dpr),
        &options,
    )?;
    // 100k-row list: the scroll case through the same core.
    let list_report = bench_app(
        |opts| {
            Agent::new(
                Runtime::new(
                    ListBench {
                        list: VirtualList::new(BENCH_ROWS, BENCH_ROW_HEIGHT).with_overscan(2),
                    },
                    opts.viewport,
                ),
                opts.dpr,
            )
        },
        &options,
    )?;

    // Phase 6 grid scaling rows (1.0 DPR grid agents at 400x800, median of
    // 9 alternating hover frames): the cases the README scaling table
    // claims, measured by the same command that prints them.
    let (scale_1k_declarative, _) = grid_hover_median_ms(1_000, true)?;
    let (scale_1k_rebuild, _) = grid_hover_median_ms(1_000, false)?;
    let (scale_10k_declarative, scale_10k_nodes) = grid_hover_median_ms(10_000, true)?;
    let (scale_10k_rebuild, _) = grid_hover_median_ms(10_000, false)?;

    let report = serde_json::json!({
        "status": "ok",
        "dpr": dpr,
        "viewport": {"width": CATALOG_VIEWPORT.width, "height": CATALOG_VIEWPORT.height},
        "catalog_cold_frame_ms": catalog.cold_frame_ms,
        "catalog_hover_frame_ms": catalog.hover_frame_ms,
        "catalog_hover_p50_ms": catalog.hover_ring.p50(),
        "catalog_hover_p95_ms": catalog.hover_ring.p95(),
        "catalog_hover_sparkline": catalog.hover_ring.sparkline(HOVER_SPARKLINE_BUDGET_MS, 60),
        "catalog_hover_dirty_percent": catalog.hover_dirty_percent,
        "virtual_list_100k_scroll_ms": list_report.scroll_frame_ms,
        "virtual_list_100k_nodes": list_report.nodes,
        "idle_frame_us": catalog.idle_frame_us,
        "scale_grid_dpr": 1.0,
        "scale_1000_declarative_hover_ms": scale_1k_declarative,
        "scale_1000_rebuild_hover_ms": scale_1k_rebuild,
        "scale_10000_declarative_hover_ms": scale_10k_declarative,
        "scale_10000_rebuild_hover_ms": scale_10k_rebuild,
        "scale_10000_nodes": scale_10k_nodes,
    });

    if json {
        println!("{report}");
        return Ok(());
    }
    println!(
        "zelo bench ({} dpr, {}x{} logical)",
        dpr, CATALOG_VIEWPORT.width, CATALOG_VIEWPORT.height
    );
    println!("  catalog cold frame      {:8.3} ms", catalog.cold_frame_ms);
    println!(
        "  catalog hover frame     {:8.3} ms  ({:.2}% dirty, p95 {:.3} ms)",
        catalog.hover_frame_ms,
        catalog.hover_dirty_percent,
        catalog.hover_ring.p95()
    );
    println!(
        "  hover sparkline (16.7ms budget) {}",
        catalog.hover_ring.sparkline(HOVER_SPARKLINE_BUDGET_MS, 60)
    );
    println!(
        "  virtual list 100k scroll{:8.3} ms  ({} mounted nodes)",
        list_report.scroll_frame_ms, list_report.nodes
    );
    println!(
        "  idle frame              {:8.3} us  (0 dirty regions)",
        catalog.idle_frame_us
    );
    println!(
        "  grid 1k hover decl/rebuild {:8.3} / {:8.3} ms",
        scale_1k_declarative, scale_1k_rebuild
    );
    println!(
        "  grid 10k hover decl/rebuild {:8.3} / {:8.3} ms  ({} nodes, 1.0 dpr grid)",
        scale_10k_declarative, scale_10k_rebuild, scale_10k_nodes
    );
    Ok(())
}

/// Grid scaling probe app: declarative styles, or a hover-reading view
/// that rebuilds the whole tree on every hover transition.
struct GridBench {
    count: usize,
    declarative: bool,
}

impl App for GridBench {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        if self.declarative {
            col().children(
                (0..self.count).map(|index| button_hover_row(index, Color::rgb(30, 32, 38))),
            )
        } else {
            let hovered = cx.hovered_label();
            col().children((0..self.count).map(|index| {
                let label = format!("Row {index}");
                let bg = if hovered.as_deref() == Some(label.as_str()) {
                    Color::rgb(52, 58, 70)
                } else {
                    Color::rgb(30, 32, 38)
                };
                zelo::kit::button(label).h(20.0).bg(bg)
            }))
        }
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn button_hover_row(index: usize, bg: Color) -> El {
    zelo::kit::button(format!("Row {index}"))
        .h(20.0)
        .bg(bg)
        .hover_bg(Color::rgb(52, 58, 70))
}

/// Median hover-frame ms (9 samples) and the live node count for one grid.
fn grid_hover_median_ms(
    count: usize,
    declarative: bool,
) -> Result<(f64, usize), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(GridBench { count, declarative }, Size::new(400.0, 800.0)),
        1.0,
    );
    agent.wait_until_quiescent(8)?;
    let nodes = agent.arena().len();
    let row_center = |index: usize| Point::new(20.0, (index as f32 + 0.5) * 20.0);
    for step in 0..3 {
        let row = if step % 2 == 0 { 5 } else { 6 };
        agent.target_mut().pointer_move(row_center(row));
        let _ = agent.frame();
    }
    let mut samples: Vec<f64> = Vec::with_capacity(9);
    for step in 0..9 {
        let row = if step % 2 == 0 { 5 } else { 6 };
        agent.target_mut().pointer_move(row_center(row));
        let start = Instant::now();
        let _ = agent.frame();
        samples.push(start.elapsed().as_secs_f64() * 1.0e3);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Ok((samples.get(4).copied().unwrap_or(0.0), nodes))
}

//! `zelo bench`: catalog cold/hover/scroll/idle frames plus the Phase 6
//! grid scaling rows, measured headlessly through the harness Agent.

use std::time::{Duration, Instant};

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo::catalog::{Catalog, PageId};
use zelo::kit::{El, Theme, VirtualList, col, text};
use zelo_core::{Color, Point, Size};
use zelo_harness::{Agent, HarnessTarget};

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

/// Fraction of the viewport the last frame repainted, in `0.0..=1.0`.
fn dirty_fraction<A: App>(runtime: &Runtime<A>) -> f32 {
    let viewport = runtime.viewport();
    let area = viewport.width * viewport.height;
    if area <= 0.0 {
        return 1.0;
    }
    let dirtied: f32 = runtime
        .last_dirty()
        .as_slice()
        .iter()
        .map(|rect| rect.width * rect.height)
        .sum();
    (dirtied / area).clamp(0.0, 1.0)
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1.0e3
}

/// Measures the four headline frames and prints a reproducible report.
pub fn run_bench(dpr: f32, json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let dpr = dpr.max(1.0);
    // Cold frame: construction (init + mount) plus the first frame at the
    // real DPR, measured end to end through the harness Agent.
    let start = Instant::now();
    let mut cold_agent = Agent::new(Runtime::new(Catalog::new(), CATALOG_VIEWPORT), dpr);
    let _ = cold_agent.frame();
    let cold = start.elapsed();

    // Hover frame: leave and re-enter the same control, so only it repaints.
    let mut agent = Agent::new(
        Runtime::new(Catalog::with_page(PageId::Button, true), CATALOG_VIEWPORT),
        dpr,
    );
    agent.wait_until_quiescent(8)?;
    let primary = agent
        .label_center("Primary")
        .ok_or("the catalog's Button page has a Primary button")?;
    for _ in 0..3 {
        agent.target_mut().pointer_move(primary);
        let _ = agent.frame();
        agent
            .target_mut()
            .pointer_move(zelo_core::Point::new(4.0, 4.0));
        let _ = agent.frame();
    }
    let samples = 30u32;
    let start = Instant::now();
    for _ in 0..samples {
        agent.target_mut().pointer_move(primary);
        let _ = agent.frame();
        agent
            .target_mut()
            .pointer_move(zelo_core::Point::new(4.0, 4.0));
        let _ = agent.frame();
    }
    let hover = start.elapsed() / (samples * 2);
    let hover_dirty = dirty_fraction(agent.target());

    // 100k-row list: 50 wheel scrolls at the real DPR, mean frame time.
    let mut list = Agent::new(
        Runtime::new(
            ListBench {
                list: VirtualList::new(BENCH_ROWS, BENCH_ROW_HEIGHT).with_overscan(2),
            },
            CATALOG_VIEWPORT,
        ),
        dpr,
    );
    let _ = list.frame();
    let scrolls = 50u32;
    let mut scroll = Duration::ZERO;
    for _ in 0..scrolls {
        HarnessTarget::scroll(list.target_mut(), 0.0, BENCH_ROW_HEIGHT * 3.0);
        let start = Instant::now();
        let _ = list.frame();
        scroll += start.elapsed();
    }
    let virtual_list_scroll = scroll / scrolls;
    let list_nodes = list.target().arena().len();

    // Idle frame: a settled catalog repaints nothing.
    let mut idle = Agent::new(Runtime::new(Catalog::new(), CATALOG_VIEWPORT), dpr);
    idle.wait_until_quiescent(8)?;
    let idles = 100u32;
    let start = Instant::now();
    for _ in 0..idles {
        assert!(!idle.frame(), "an idle frame repaints nothing");
    }
    let idle_frame = start.elapsed() / idles;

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
        "catalog_cold_frame_ms": millis(cold),
        "catalog_hover_frame_ms": millis(hover),
        "catalog_hover_dirty_percent": f64::from(hover_dirty) * 100.0,
        "virtual_list_100k_scroll_ms": millis(virtual_list_scroll),
        "virtual_list_100k_nodes": list_nodes,
        "idle_frame_us": idle_frame.as_secs_f64() * 1.0e6,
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
    println!("  catalog cold frame      {:8.3} ms", millis(cold));
    println!(
        "  catalog hover frame     {:8.3} ms  ({:.2}% dirty)",
        millis(hover),
        f64::from(hover_dirty) * 100.0
    );
    println!(
        "  virtual list 100k scroll{:8.3} ms  ({} mounted nodes)",
        millis(virtual_list_scroll),
        list_nodes
    );
    println!(
        "  idle frame              {:8.3} us  (0 dirty regions)",
        idle_frame.as_secs_f64() * 1.0e6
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

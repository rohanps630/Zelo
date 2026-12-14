//! Phase 6 scaling curve and the 10k rebuild budget (V6-4).
//!
//! Measures, in release, the median hover-frame cost at 1k/2k/5k/10k/20k
//! nodes on both hover paths, plus typing/toggle rebuild medians at 10k.
//! The declarative path (`hover_bg`, view never reads interaction state)
//! must stay fast; the rebuild path (view reads `cx.hovered_label()`) is
//! budgeted at <= 16.6 ms at 10k — the 60 fps target itself, so the
//! net survives CI-runner load (measured ~6-7 ms after the Phase 6
//! `reorder_children` quadratic fix; the pre-fix scan measures
//! ~18.5-20 ms and still fails; see `docs/PERFORMANCE.md`).
//!
//! Run: `cargo test --release -p zelo --test perf_scale -- --nocapture`
//! (Apple M4, 1.0 DPR, 400x800 logical viewport, medians of 15 samples).
//! Debug builds run only the structural assertions: timing there is noise.

use std::time::Instant;

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo_core::{Color, Point, Size};
use zelo_harness::{Agent, HarnessTarget};
use zelo_kit::{El, button, col, text};

const ROW_HEIGHT: f32 = 20.0;
const COUNTS: [usize; 5] = [1_000, 2_000, 5_000, 10_000, 20_000];
const SAMPLES: usize = 15;
const VIEWPORT: Size = Size::new(400.0, 800.0);

/// Declarative hover: the view never reads interaction state.
struct DeclarativeGrid {
    count: usize,
    views: u32,
}

impl App for DeclarativeGrid {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        self.views = self.views.saturating_add(1);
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

/// Rebuild hover: the view reads interaction state, so hover rebuilds.
struct RebuildGrid {
    count: usize,
    views: u32,
}

impl App for RebuildGrid {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        self.views = self.views.saturating_add(1);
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

/// Toggle rebuild: a text event re-selects a row, forcing a rebuild.
struct ToggleGrid {
    count: usize,
    selected: usize,
    views: u32,
}

impl App for ToggleGrid {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        self.views = self.views.saturating_add(1);
        let resting = Color::rgb(30, 32, 38);
        let highlighted = Color::rgb(110, 168, 254);
        col().children((0..self.count).map(|index| {
            button(format!("Row {index}"))
                .h(ROW_HEIGHT)
                .bg(if index == self.selected {
                    highlighted
                } else {
                    resting
                })
        }))
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Text(text) = event
            && let Ok(index) = text.parse::<usize>()
        {
            self.selected = index.min(self.count.saturating_sub(1));
        }
        Update::Rebuild
    }
}

/// Typing rebuild: each typed character appends to the label and rebuilds
/// the whole tree behind it.
struct TypingGrid {
    count: usize,
    typed: String,
    views: u32,
}

impl App for TypingGrid {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        self.views = self.views.saturating_add(1);
        let mut root = col().child(text(self.typed.clone()).h(ROW_HEIGHT));
        root = root.children((0..self.count).map(|index| {
            button(format!("Row {index}"))
                .h(ROW_HEIGHT)
                .bg(Color::rgb(30, 32, 38))
        }));
        root
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Text(text) = event {
            self.typed.push_str(&text);
        }
        Update::Rebuild
    }
}

fn row_center(index: usize) -> Point {
    Point::new(20.0, (index as f32 + 0.5) * ROW_HEIGHT)
}

fn median_ms(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = samples.len() / 2;
    if samples.len() % 2 == 1 {
        samples.get(mid).copied().unwrap_or(0.0)
    } else {
        let lo = samples.get(mid.saturating_sub(1)).copied().unwrap_or(0.0);
        let hi = samples.get(mid).copied().unwrap_or(0.0);
        (lo + hi) / 2.0
    }
}

/// Median hover-frame ms over `SAMPLES` alternating frames (rows 5/6),
/// after a warmup so atlas/pools are hot.
fn hover_median<A: App>(mut agent: Agent<Runtime<A>>) -> Result<f64, Box<dyn std::error::Error>> {
    agent.wait_until_quiescent(8)?;
    for step in 0..3 {
        let row = if step % 2 == 0 { 5 } else { 6 };
        agent.target_mut().pointer_move(row_center(row));
        let _ = agent.frame();
    }
    let mut samples = Vec::with_capacity(SAMPLES);
    for step in 0..SAMPLES {
        let row = if step % 2 == 0 { 5 } else { 6 };
        agent.target_mut().pointer_move(row_center(row));
        let start = Instant::now();
        let _ = agent.frame();
        samples.push(start.elapsed().as_secs_f64() * 1.0e3);
    }
    Ok(median_ms(samples))
}

fn declarative(count: usize) -> Agent<Runtime<DeclarativeGrid>> {
    Agent::new(
        Runtime::new(DeclarativeGrid { count, views: 0 }, VIEWPORT),
        1.0,
    )
}

fn rebuild(count: usize) -> Agent<Runtime<RebuildGrid>> {
    Agent::new(Runtime::new(RebuildGrid { count, views: 0 }, VIEWPORT), 1.0)
}

/// The Phase 6 curve plus the 10k rebuild budget (release evidence).
#[test]
fn scaling_curve_medians_and_the_10k_rebuild_budget() -> Result<(), Box<dyn std::error::Error>> {
    if cfg!(debug_assertions) {
        return Ok(());
    }
    let mut rebuild_10k_ms = 0.0_f64;
    let mut rebuild_5k_ms = 0.0_f64;
    let mut declarative_10k_ms = 0.0_f64;
    let mut rebuild_20k_ms = 0.0_f64;
    for &count in &COUNTS {
        let declarative_agent = declarative(count);
        let nodes = declarative_agent.arena().len();
        let declarative_ms = hover_median(declarative_agent)?;
        let rebuild_ms = hover_median(rebuild(count))?;
        println!(
            "scale count={count} nodes={nodes} declarative_median_ms={declarative_ms:.3} \
             rebuild_median_ms={rebuild_ms:.3}"
        );
        if count == 5_000 {
            rebuild_5k_ms = rebuild_ms;
        }
        if count == 20_000 {
            rebuild_20k_ms = rebuild_ms;
        }
        if count == 10_000 {
            rebuild_10k_ms = rebuild_ms;
            declarative_10k_ms = declarative_ms;
        }
    }
    // Phase 6 targets (docs/PERFORMANCE.md): 5k rebuild <= 8 ms and
    // 10k rebuild <= 16.6 ms (60 fps), measured ~2.5 / ~5-7 ms on an
    // Apple M4. Shared CI runners measure 2-4x slower on the same code
    // (dcd4a68: 6.1 / 20.5 ms with a linear 20k/10k step of 1.84), so
    // under `CI` the absolute budgets double. The machine-independent
    // guard is the growth ratio: linear rebuild work keeps 20k/5k near
    // 4 (M4 4.3, CI runner 6.2 with cache effects) while the pre-fix
    // quadratic `reorder_children` scan measures ~11 (the linear parts
    // dilute it), so `<= 8` fails it on any machine.
    let machine = if std::env::var_os("CI").is_some() {
        2.0
    } else {
        1.0
    };
    let growth = rebuild_20k_ms / rebuild_5k_ms.max(f64::EPSILON);
    assert!(
        growth <= 8.0,
        "rebuild cost grew {growth:.2}x from 5k to 20k nodes (linear ~4-6, quadratic ~11; limit 8)"
    );
    assert!(
        rebuild_5k_ms <= 8.0 * machine,
        "5k rebuild-path hover median took {rebuild_5k_ms:.3} ms (budget {} ms)",
        8.0 * machine
    );
    assert!(
        rebuild_10k_ms <= 16.6 * machine,
        "10k rebuild-path hover median took {rebuild_10k_ms:.3} ms (budget {} ms)",
        16.6 * machine
    );
    assert!(
        declarative_10k_ms <= 3.0 * machine,
        "10k declarative hover median took {declarative_10k_ms:.3} ms (budget {} ms)",
        3.0 * machine
    );
    Ok(())
}

/// Typing and toggle rebuilds at 10k (print-only medians; the same rebuild
/// path the hover budget covers, driven by state changes instead).
#[test]
fn typing_and_toggle_rebuild_medians_at_10k() -> Result<(), Box<dyn std::error::Error>> {
    if cfg!(debug_assertions) {
        return Ok(());
    }
    // Toggle: type a new selection index, time the frame it rebuilds in.
    let mut toggle = Agent::new(
        Runtime::new(
            ToggleGrid {
                count: 10_000,
                selected: 0,
                views: 0,
            },
            VIEWPORT,
        ),
        1.0,
    );
    toggle.wait_until_quiescent(8)?;
    let mut toggle_samples = Vec::with_capacity(SAMPLES);
    for step in 0..SAMPLES {
        let next = if step % 2 == 0 { 100 } else { 200 };
        // Queue the committed text without settling: the timed frame is
        // the one that dispatches it and rebuilds (type_text settles first).
        toggle.target_mut().text(&next.to_string());
        let start = Instant::now();
        let _ = toggle.frame();
        toggle_samples.push(start.elapsed().as_secs_f64() * 1.0e3);
    }
    let toggle_ms = median_ms(toggle_samples);
    let stats = toggle.target().last_reconcile_stats();
    println!(
        "scale10k toggle_median_ms={toggle_ms:.3} reused={} inserted={} removed={} dirty={}",
        stats.reused, stats.inserted, stats.removed, stats.dirty
    );
    assert_eq!(stats.inserted, 0, "a toggle rebuild mounts nothing new");
    assert!(
        stats.reused >= 10_000,
        "a toggle reuses every node: {stats:?}"
    );

    // Rebuild-only cost (view + plan + reconcile, no layout/paint/raster):
    // a direct rebuild() on a toggled selection.
    let mut direct = Runtime::new(
        ToggleGrid {
            count: 10_000,
            selected: 0,
            views: 0,
        },
        VIEWPORT,
    );
    direct.frame(400, 800);
    let mut rebuild_only = Vec::with_capacity(SAMPLES);
    for next in [100_usize, 200].into_iter().cycle().take(SAMPLES) {
        direct.app_mut().selected = next;
        let start = Instant::now();
        direct.rebuild();
        rebuild_only.push(start.elapsed().as_secs_f64() * 1.0e3);
    }
    println!(
        "scale10k toggle_rebuild_only_median_ms={:.3}",
        median_ms(rebuild_only)
    );

    // Typing: one character per frame, each rebuilding the 10k tree.
    let mut typing = Agent::new(
        Runtime::new(
            TypingGrid {
                count: 10_000,
                typed: String::new(),
                views: 0,
            },
            VIEWPORT,
        ),
        1.0,
    );
    typing.wait_until_quiescent(8)?;
    let mut typing_samples = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        typing.target_mut().text("x");
        let start = Instant::now();
        let _ = typing.frame();
        typing_samples.push(start.elapsed().as_secs_f64() * 1.0e3);
    }
    println!(
        "scale10k typing_median_ms={:.3} typed_chars={}",
        median_ms(typing_samples),
        typing.target().app().typed.len()
    );
    assert_eq!(
        typing.target().app().typed.len(),
        SAMPLES,
        "every typed character rebuilds and lands"
    );
    Ok(())
}

/// Structural scale contract (all profiles): a 10k declarative hover
/// rebuilds nothing and dirties one region; a state-reading hover does
/// rebuild. Live-node counts are printed for the record.
#[test]
fn ten_thousand_nodes_keep_the_hover_contract() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = declarative(10_000);
    agent.wait_until_quiescent(8)?;
    let nodes = agent.arena().len();
    println!("scale10k structural nodes={nodes}");
    assert!(nodes >= 10_001, "every row is mounted: {nodes} nodes");
    let settled_views = agent.target().app().views;
    agent.target_mut().pointer_move(row_center(5));
    assert!(agent.frame(), "hover-in repaints the row");
    assert_eq!(
        agent.target().app().views,
        settled_views,
        "declarative hover at 10k must not rebuild the view"
    );
    assert!(
        agent.target().last_dirty().as_slice().len() <= 1,
        "declarative hover dirties at most one region, got {:?}",
        agent.target().last_dirty().as_slice()
    );

    let mut reading = rebuild(10_000);
    reading.wait_until_quiescent(8)?;
    let settled_views = reading.target().app().views;
    reading.target_mut().pointer_move(row_center(5));
    assert!(
        reading.frame(),
        "state-reading hover repaints through rebuild"
    );
    assert!(
        reading.target().app().views > settled_views,
        "a view that read hover state rebuilds (backwards compatibility)"
    );
    Ok(())
}

/// Builds the RebuildGrid view body with a fixed hovered label, so the
/// view-construction and `into_plan` costs can be timed apart from
/// reconcile (which `Runtime::rebuild` bundles them with).
fn build_rebuild_el(count: usize, hovered: Option<&str>) -> El {
    col().children((0..count).map(|index| {
        let label = format!("Row {index}");
        let bg = if hovered == Some(label.as_str()) {
            Color::rgb(52, 58, 70)
        } else {
            Color::rgb(30, 32, 38)
        };
        button(label).h(ROW_HEIGHT).bg(bg)
    }))
}

/// Phase split at 10k (print-only): view construction (app code) and
/// `into_plan` timed separately; reconcile is the remainder against the
/// `toggle_rebuild_only` median measured above.
#[test]
fn view_plan_reconcile_split_at_10k() {
    if cfg!(debug_assertions) {
        return;
    }
    let mut build_samples = Vec::with_capacity(SAMPLES);
    let mut plan_samples = Vec::with_capacity(SAMPLES);
    for step in 0..SAMPLES {
        let hovered = if step % 2 == 0 { "Row 5" } else { "Row 6" };
        let start = Instant::now();
        let el = build_rebuild_el(10_000, Some(hovered));
        build_samples.push(start.elapsed().as_secs_f64() * 1.0e3);
        let start = Instant::now();
        let plan = el.into_plan();
        plan_samples.push(start.elapsed().as_secs_f64() * 1.0e3);
        std::hint::black_box(plan.key);
    }
    println!(
        "scale10k view_build_median_ms={:.3} into_plan_median_ms={:.3}",
        median_ms(build_samples),
        median_ms(plan_samples)
    );
}

/// Dirty-rect coalescing at 10k disjoint rects (Phase 6): the grid
/// merge stays linear (~0.6 ms measured); the pre-fix insertion scan
/// was quadratic (~38 ms) and fails this budget.
#[test]
fn coalescing_10k_disjoint_rects_stays_linear() {
    if cfg!(debug_assertions) {
        return;
    }
    use zelo::paint::DirtyRegions;
    use zelo_core::Rect;

    let mut base = DirtyRegions::new();
    for index in 0..10_000_usize {
        let gx = (index % 100) as f32;
        let gy = (index / 100) as f32;
        base.push(Rect::new(gx * 20.0, gy * 20.0, 10.0, 10.0));
    }
    let mut samples = Vec::with_capacity(9);
    for _ in 0..9 {
        let mut dirty = base.clone();
        let start = Instant::now();
        dirty.coalesce();
        samples.push(start.elapsed().as_secs_f64() * 1.0e3);
        assert_eq!(dirty.len(), 10_000, "disjoint rects are never dropped");
    }
    let median = median_ms(samples);
    println!("scale10k coalesce_disjoint_median_ms={median:.3}");
    assert!(
        median <= 5.0,
        "coalescing 10k disjoint rects took {median:.3} ms (budget 5 ms)"
    );
}

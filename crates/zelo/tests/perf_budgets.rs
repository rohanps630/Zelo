//! Perf budgets: the regression net for the dirty-rect and reconciliation model.
//!
//! Timings are measured on this machine and asserted with generous headroom so a
//! slow CI runner still passes; the point is to catch a return to full-window
//! repaints and full-tree remounts, not to pin an exact figure.

use std::time::{Duration, Instant};

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo::gallery::Gallery;
use zelo_core::{Color, Point, Size};
use zelo_harness::{Agent, HarnessTarget};
use zelo_kit::{El, button, col};

const GALLERY_VIEWPORT: Size = Size::new(1280.0, 800.0);

/// Fraction of the viewport the last frame repainted, in `0.0..=1.0`.
fn dirty_fraction(runtime: &Runtime<Gallery>) -> f32 {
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

fn gallery(scale_factor: f32) -> Agent<Runtime<Gallery>> {
    Agent::new(Runtime::new(Gallery::new(), GALLERY_VIEWPORT), scale_factor)
}

/// A flat page of `count` buttons with one highlighted, so a rebuild touches a
/// handful of nodes out of thousands.
struct ManyButtons {
    count: usize,
    selected: usize,
}

impl App for ManyButtons {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let resting = Color::rgb(30, 32, 38);
        let highlighted = Color::rgb(110, 168, 254);
        col().children((0..self.count).map(|index| {
            button(format!("Row {index}")).bg(if index == self.selected {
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

fn many_buttons(count: usize) -> Runtime<ManyButtons> {
    Runtime::new(
        ManyButtons { count, selected: 0 },
        Size::new(1280.0, 40.0 * count as f32),
    )
}

#[test]
fn idle_frames_repaint_nothing_and_emit_no_commands() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(2.0);
    agent.wait_until_quiescent(8)?;
    assert!(!agent.frame(), "a settled frame repaints nothing");

    let start = Instant::now();
    for _ in 0..100 {
        assert!(!agent.frame(), "an idle frame repaints nothing");
    }
    let per_frame = start.elapsed() / 100;
    let runtime = agent.target();
    assert!(
        runtime.last_dirty().is_empty(),
        "an idle frame has no dirty regions"
    );
    assert!(
        runtime
            .arena()
            .iter()
            .all(|(_, node)| node.dirty.is_empty()),
        "an idle frame leaves every node clean"
    );
    println!("idle_frame_us={:.3}", per_frame.as_secs_f64() * 1.0e6);
    assert!(
        per_frame <= Duration::from_micros(400),
        "an idle frame took {per_frame:?}"
    );
    Ok(())
}

#[test]
fn a_hover_frame_repaints_only_the_hovered_control() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(2.0);
    agent.wait_until_quiescent(8)?;
    let primary = agent
        .label_center("Primary")
        .ok_or("the gallery has a Primary button")?;

    agent.target_mut().pointer_move(primary);
    assert!(agent.frame(), "the first hover paints the control");

    // Moving inside the same control changes nothing, so nothing repaints.
    agent
        .target_mut()
        .pointer_move(Point::new(primary.x + 2.0, primary.y + 1.0));
    assert!(!agent.frame(), "moving inside the control repaints nothing");

    // Leaving and re-entering the control repaints exactly that control.
    agent.target_mut().pointer_move(Point::new(4.0, 4.0));
    assert!(agent.frame(), "leaving the control repaints it");
    agent.target_mut().pointer_move(primary);
    assert!(agent.frame(), "the hover fill repaints");

    let runtime = agent.target();
    let fraction = dirty_fraction(runtime);
    let regions = runtime.last_dirty().len();
    let stats = runtime.last_reconcile_stats();
    println!(
        "hover_dirty_fraction={fraction:.4} regions={regions} \
         reused={} inserted={} removed={} dirty_nodes={}",
        stats.reused, stats.inserted, stats.removed, stats.dirty
    );

    assert!(
        fraction <= 0.05,
        "a hover repaints {:.1}% of the viewport",
        fraction * 100.0
    );
    assert_eq!(stats.inserted, 0, "a hover mounts no node");
    assert_eq!(stats.removed, 0, "a hover unmounts no node");
    assert!(stats.reused > 50, "the whole tree is reused: {stats:?}");
    assert_eq!(stats.dirty, 1, "exactly one node changed");
    assert_eq!(regions, 1, "a hover repaints one region");

    // The renderer's per-frame scratch buffers never reallocate across hovers.
    let (clips, transforms) = runtime.renderer().scratch_capacity();
    for _ in 0..20 {
        agent.target_mut().pointer_move(Point::new(4.0, 4.0));
        let _ = agent.frame();
        agent.target_mut().pointer_move(primary);
        let _ = agent.frame();
    }
    assert_eq!(
        agent.target().renderer().scratch_capacity(),
        (clips, transforms),
        "the paint scratch buffers keep their capacity"
    );
    Ok(())
}

#[test]
fn a_hover_frame_meets_the_interactive_budget() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = gallery(2.0);
    agent.wait_until_quiescent(8)?;
    let primary = agent
        .label_center("Primary")
        .ok_or("the gallery has a Primary button")?;
    let away = Point::new(4.0, 4.0);

    // Warm the glyph atlas and the allocation pools before timing.
    for _ in 0..3 {
        agent.target_mut().pointer_move(primary);
        let _ = agent.frame();
        agent.target_mut().pointer_move(away);
        let _ = agent.frame();
    }

    let samples = 30u32;
    let start = Instant::now();
    for _ in 0..samples {
        agent.target_mut().pointer_move(primary);
        let _ = agent.frame();
        agent.target_mut().pointer_move(away);
        let _ = agent.frame();
    }
    let per_frame = start.elapsed() / (samples * 2);
    println!("hover_frame_ms={:.3}", per_frame.as_secs_f64() * 1.0e3);

    let limit = if cfg!(debug_assertions) {
        Duration::from_millis(60)
    } else {
        Duration::from_millis(3)
    };
    assert!(
        per_frame <= limit,
        "a hover frame took {per_frame:?} (limit {limit:?})"
    );
    Ok(())
}

#[test]
fn a_four_thousand_node_rebuild_reuses_every_node() {
    let mut runtime = many_buttons(4_000);
    // A small physical surface keeps the pixel buffer cheap; the logical
    // viewport stays tall enough to lay out every row.
    runtime.frame(1_280, 800);
    let nodes = runtime.arena().len();
    assert!(nodes >= 4_001, "every button is mounted: {nodes}");

    runtime.app_mut().selected = 2_000;
    let start = Instant::now();
    runtime.rebuild();
    let rebuild = start.elapsed();
    let start = Instant::now();
    runtime.frame(1_280, 800);
    let frame = start.elapsed();
    let stats = runtime.last_reconcile_stats();
    println!(
        "rebuild_4000_ms={:.3} frame_4000_ms={:.3} reused={} inserted={} removed={} dirty={}",
        rebuild.as_secs_f64() * 1.0e3,
        frame.as_secs_f64() * 1.0e3,
        stats.reused,
        stats.inserted,
        stats.removed,
        stats.dirty
    );

    assert_eq!(stats.inserted, 0, "a rebuild mounts nothing new");
    assert!(stats.reused >= nodes, "every node is reused: {stats:?}");
    assert!(
        stats.dirty <= 3,
        "only the changed buttons dirty: {stats:?}"
    );
    let limit = if cfg!(debug_assertions) {
        Duration::from_millis(250)
    } else {
        Duration::from_millis(10)
    };
    assert!(
        rebuild <= limit,
        "a 4,000-node rebuild took {rebuild:?} (limit {limit:?})"
    );
}

/// A 100,000-row virtualized list: only the viewport rows are ever mounted.
struct ListBench {
    list: zelo_kit::VirtualList,
}

impl App for ListBench {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        self.list.set_viewport_height(GALLERY_VIEWPORT.height);
        let theme = zelo_kit::Theme::dark();
        let range = self.list.visible_range();
        let lead = self.list.lead_offset();
        let trailing = self.list.trailing_height();
        let rows: Vec<El> = range
            .map(|index| {
                zelo_kit::text(format!("Row {index}"))
                    .font_size(13.0)
                    .fg(theme.text)
                    .px(12.0, 6.0)
                    .h(24.0)
            })
            .collect();
        col()
            .w(GALLERY_VIEWPORT.width)
            .h(GALLERY_VIEWPORT.height)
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
            self.list.wheel(delta_y / 24.0);
            if self.list.offset() != before {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

#[test]
fn scrolling_a_hundred_thousand_rows_stays_viewport_bounded() {
    let mut runtime = Runtime::new(
        ListBench {
            list: zelo_kit::VirtualList::new(100_000, 24.0).with_overscan(2),
        },
        GALLERY_VIEWPORT,
    );
    let (width, height) = (2_560, 1_600);
    runtime.frame(width, height);
    let warm_nodes = runtime.arena().len();
    assert!(warm_nodes <= 96, "only viewport rows mount: {warm_nodes}");

    let scrolls = 50u32;
    let mut total = Duration::ZERO;
    let mut worst = Duration::ZERO;
    for _ in 0..scrolls {
        HarnessTarget::scroll(&mut runtime, 0.0, 72.0);
        let start = Instant::now();
        runtime.frame(width, height);
        let elapsed = start.elapsed();
        total += elapsed;
        worst = worst.max(elapsed);
        assert!(
            runtime.arena().len() <= 96,
            "the arena stays viewport-sized: {}",
            runtime.arena().len()
        );
    }
    let mean = total / scrolls;
    println!(
        "virtual_list_scroll_ms={:.3} worst_ms={:.3} nodes={}",
        mean.as_secs_f64() * 1.0e3,
        worst.as_secs_f64() * 1.0e3,
        runtime.arena().len()
    );

    let limit = if cfg!(debug_assertions) {
        Duration::from_millis(250)
    } else {
        Duration::from_millis(6)
    };
    assert!(
        mean <= limit,
        "a 100k-row scroll frame took {mean:?} (limit {limit:?})"
    );
}

/// An app that keeps the frame loop awake and records the step it is handed.
struct Ticker {
    ticks: u32,
    total_dt: f32,
}

impl App for Ticker {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().child(button("Ticker"))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }

    fn on_tick(&mut self, dt_secs: f32, _cx: &mut Cx<'_>) -> Update {
        if self.ticks >= 30 {
            return Update::None;
        }
        self.ticks = self.ticks.saturating_add(1);
        self.total_dt += dt_secs;
        Update::Rebuild
    }
}

#[test]
fn the_frame_loop_passes_measured_time_to_the_app() {
    let mut runtime = Runtime::new(
        Ticker {
            ticks: 0,
            total_dt: 0.0,
        },
        Size::new(320.0, 200.0),
    );
    runtime.frame(320, 200);

    // A deliberate 2 ms gap per frame must show up as ~2 ms of simulated time.
    // The old constant `1/120` step would report 8.3 ms over these frames.
    let ticks = 20u32;
    let pause = Duration::from_millis(2);
    let start = Instant::now();
    while runtime.app().ticks < ticks {
        std::thread::sleep(pause);
        runtime.frame(320, 200);
    }
    let wall = start.elapsed().as_secs_f32();
    let simulated = runtime.app().total_dt;
    println!("dt_wall_s={wall:.4} dt_simulated_s={simulated:.4}");

    let floor = pause.as_secs_f32() * (ticks - 2) as f32;
    assert!(
        simulated >= floor,
        "the app is handed real time: {simulated:.4} s, expected at least {floor:.4} s"
    );
    // Each step is capped at `1/30`, so a stalled frame can never jump an animation.
    assert!(
        simulated <= wall + 1.0 / 30.0,
        "steps never exceed wall time: {simulated:.4} vs {wall:.4}"
    );
}

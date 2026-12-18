//! One-call frame benchmarking for any app (B2): cold, hover, scroll and
//! idle frames measured through the headless `Agent`, the same core
//! `zelo bench` uses for the catalog.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use zelo_core::{Point, Size};

use crate::HarnessError;
use crate::driver::{Agent, HarnessTarget};
use crate::sparkline::FrameRing;

/// Frame budget (ms) the hover sparkline normalizes against (~60 fps).
pub const HOVER_SPARKLINE_BUDGET_MS: f32 = 16.7;

/// Measurement knobs for [`bench_app`].
#[derive(Debug, Clone, PartialEq)]
pub struct BenchOptions {
    /// Logical viewport the factory sizes the runtime to.
    pub viewport: Size,
    /// Pixel density (clamped to at least 1.0).
    pub dpr: f32,
    /// Alternating hover moves per timed sample round (warmup excluded).
    pub hover_samples: u32,
    /// Wheel scroll steps averaged into the scroll frame time.
    pub scroll_steps: u32,
    /// Wheel delta per scroll step (logical pixels).
    pub scroll_delta: f32,
    /// Idle frames averaged into the idle time.
    pub idle_frames: u32,
}

impl BenchOptions {
    /// Desktop defaults: 1280×800 at DPR 2.0.
    #[must_use]
    pub fn new() -> Self {
        Self {
            viewport: Size::new(1280.0, 800.0),
            dpr: 2.0,
            hover_samples: 30,
            scroll_steps: 50,
            scroll_delta: 72.0,
            idle_frames: 100,
        }
    }

    /// Sets the viewport.
    #[must_use]
    pub fn viewport(mut self, viewport: Size) -> Self {
        self.viewport = viewport;
        self
    }

    /// Sets the pixel density.
    #[must_use]
    pub fn dpr(mut self, dpr: f32) -> Self {
        self.dpr = dpr;
        self
    }
}

impl Default for BenchOptions {
    fn default() -> Self {
        Self::new()
    }
}

/// Headline frame timings for one app at one viewport/DPR.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BenchReport {
    /// Construction + first frame, end to end.
    pub cold_frame_ms: f64,
    /// Mean frame time alternating the pointer over/under one control.
    pub hover_frame_ms: f64,
    /// Per-frame hover samples (warmup excluded), oldest-first.
    pub hover_ring: FrameRing,
    /// Share of viewport area repainted by the last hover frame, percent.
    pub hover_dirty_percent: f64,
    /// Mean frame time per wheel scroll step.
    pub scroll_frame_ms: f64,
    /// Mean settled idle frame time, microseconds.
    pub idle_frame_us: f64,
    /// Live arena nodes after settling.
    pub nodes: usize,
}

impl BenchReport {
    /// The report as a JSON object (same shape `zelo bench --json`
    /// embeds for these keys).
    #[must_use]
    pub fn to_json(self) -> String {
        let value = self.value();
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_owned())
    }

    fn value(&self) -> Value {
        json!({
            "cold_frame_ms": self.cold_frame_ms,
            "hover_frame_ms": self.hover_frame_ms,
            "hover_p50_ms": f64::from(self.hover_ring.p50()),
            "hover_p95_ms": f64::from(self.hover_ring.p95()),
            "hover_max_ms": f64::from(self.hover_ring.max()),
            "hover_sparkline": self.hover_ring.sparkline(HOVER_SPARKLINE_BUDGET_MS, 60),
            "hover_dirty_percent": self.hover_dirty_percent,
            "scroll_frame_ms": self.scroll_frame_ms,
            "idle_frame_us": self.idle_frame_us,
            "nodes": self.nodes,
        })
    }
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1.0e3
}

/// Fraction of the viewport the last frame repainted, in `0.0..=1.0`.
fn dirty_fraction<T: HarnessTarget>(target: &T, viewport: Size) -> f64 {
    let area = f64::from(viewport.width * viewport.height);
    if area <= 0.0 {
        return 1.0;
    }
    let dirtied: f64 = target
        .last_dirty()
        .iter()
        .map(|rect| f64::from(rect.width * rect.height))
        .sum();
    (dirtied / area).clamp(0.0, 1.0)
}

/// Fails when the runtime reports a terminal frame failure (A13): a
/// broken app must never produce a normal-looking timing report.
fn reject_failure<T: HarnessTarget>(agent: &Agent<T>) -> Result<(), HarnessError> {
    if let Some(error) = agent
        .first_error
        .clone()
        .or_else(|| agent.target().terminal_frame_error())
    {
        return Err(HarnessError::RuntimeFailure(error));
    }
    Ok(())
}

/// Measures cold/hover/scroll/idle frames for the app `factory` builds
/// (sized from `options`). The hover target is the first visible
/// focusable node's center (or the top-left corner when there is none),
/// alternated with `(4, 4)` so only that control repaints.
///
/// Fallible (A13): a resize, settle or recorded frame failure returns
/// `Err` instead of measuring a failed or unsettled target.
pub fn bench_app<T, F>(factory: F, options: &BenchOptions) -> Result<BenchReport, HarnessError>
where
    T: HarnessTarget,
    F: Fn(&BenchOptions) -> Agent<T>,
{
    let dpr = options.dpr.max(1.0);
    let start = Instant::now();
    let mut agent = factory(options);
    agent.resize(options.viewport, dpr)?;
    let _ = agent.frame();
    reject_failure(&agent)?;
    let cold = start.elapsed();

    agent.wait_until_quiescent(8)?;
    let hover_point = agent
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.focusable && !node.bounds.is_empty())
        .and_then(|(id, _)| zelo_core::effective_bounds(agent.arena(), id))
        .map_or_else(
            || Point::new(4.0, 4.0),
            |bounds| {
                Point::new(
                    bounds.x + bounds.width / 2.0,
                    bounds.y + bounds.height / 2.0,
                )
            },
        );
    let corner = Point::new(4.0, 4.0);
    for _ in 0..3 {
        agent.target_mut().pointer_move(hover_point);
        let _ = agent.frame();
        reject_failure(&agent)?;
        agent.target_mut().pointer_move(corner);
        let _ = agent.frame();
        reject_failure(&agent)?;
    }
    let samples = options.hover_samples.max(1);
    let mut hover_ring = FrameRing::new();
    for _ in 0..samples {
        agent.target_mut().pointer_move(hover_point);
        let started = Instant::now();
        let _ = agent.frame();
        hover_ring.push(millis(started.elapsed()) as f32);
        reject_failure(&agent)?;
        agent.target_mut().pointer_move(corner);
        let started = Instant::now();
        let _ = agent.frame();
        hover_ring.push(millis(started.elapsed()) as f32);
        reject_failure(&agent)?;
    }
    let hover_dirty = dirty_fraction(agent.target(), options.viewport);

    let steps = options.scroll_steps.max(1);
    let mut scroll = Duration::ZERO;
    for _ in 0..steps {
        HarnessTarget::scroll(agent.target_mut(), 0.0, options.scroll_delta);
        let start = Instant::now();
        let _ = agent.frame();
        scroll += start.elapsed();
        reject_failure(&agent)?;
    }
    let scroll_frame = scroll / steps;

    agent.wait_until_quiescent(8)?;
    let idles = options.idle_frames.max(1);
    let start = Instant::now();
    for _ in 0..idles {
        let _ = agent.frame();
        reject_failure(&agent)?;
    }
    let idle_frame = start.elapsed() / idles;

    Ok(BenchReport {
        cold_frame_ms: millis(cold),
        hover_frame_ms: f64::from(hover_ring.mean()),
        hover_ring,
        hover_dirty_percent: hover_dirty * 100.0,
        scroll_frame_ms: millis(scroll_frame),
        idle_frame_us: idle_frame.as_secs_f64() * 1.0e6,
        nodes: agent.arena().len(),
    })
}

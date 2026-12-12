//! Headless scale stress probe (Phase 6): measures hover/typing/toggle
//! frame medians on a grid of N button rows against the real runtime.
//!
//! ```bash
//! cargo run --release -p zelo --example stress -- --count 10000
//! cargo run --release -p zelo --example stress -- --count 5000
//! # RSS sampling: mount, settle, then idle until killed / N seconds:
//! cargo run --release -p zelo --example stress -- --count 10000 --hold 60
//! ```
//!
//! Output lines are `stress count=N declarative_median_ms=...` etc.
//! Medians are over 15 alternating hover frames (rows 5/6) after a
//! warmup, 1.0 DPR, 400x800 logical viewport. This is a measurement
//! tool, not a windowed app; the budgeted regression net lives in
//! `crates/zelo/tests/perf_scale.rs`.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo_core::{Color, Point, Size};
use zelo_harness::{Agent, HarnessTarget};
use zelo_kit::{El, button, col, text};

const ROW_HEIGHT: f32 = 20.0;
const VIEWPORT: Size = Size::new(400.0, 800.0);
const SAMPLES: usize = 15;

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

struct ToggleGrid {
    count: usize,
    selected: usize,
}

impl App for ToggleGrid {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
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

struct TypingGrid {
    count: usize,
    typed: String,
}

impl App for TypingGrid {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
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

fn measure(count: usize) -> Result<(), Box<dyn std::error::Error>> {
    let declarative = Agent::new(Runtime::new(DeclarativeGrid { count }, VIEWPORT), 1.0);
    let nodes = declarative.arena().len();
    let declarative_ms = hover_median(declarative)?;
    let rebuild_ms = hover_median(Agent::new(
        Runtime::new(RebuildGrid { count }, VIEWPORT),
        1.0,
    ))?;

    let mut toggle = Agent::new(
        Runtime::new(ToggleGrid { count, selected: 0 }, VIEWPORT),
        1.0,
    );
    toggle.wait_until_quiescent(8)?;
    let mut toggle_samples = Vec::with_capacity(SAMPLES);
    for step in 0..SAMPLES {
        let next = if step % 2 == 0 { 100 } else { 200 };
        toggle.target_mut().text(&next.to_string());
        let start = Instant::now();
        let _ = toggle.frame();
        toggle_samples.push(start.elapsed().as_secs_f64() * 1.0e3);
    }
    let toggle_ms = median_ms(toggle_samples);

    let mut typing = Agent::new(
        Runtime::new(
            TypingGrid {
                count,
                typed: String::new(),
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
    let typing_ms = median_ms(typing_samples);

    println!(
        "stress count={count} nodes={nodes} declarative_median_ms={declarative_ms:.3} \
         rebuild_median_ms={rebuild_ms:.3} toggle_median_ms={toggle_ms:.3} \
         typing_median_ms={typing_ms:.3}"
    );
    Ok(())
}

fn hold(count: usize, secs: u64) -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(Runtime::new(DeclarativeGrid { count }, VIEWPORT), 1.0);
    agent.wait_until_quiescent(8)?;
    println!(
        "stress pid={} count={} nodes={} holding {}s",
        std::process::id(),
        count,
        agent.arena().len(),
        secs
    );
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        let _ = agent.frame();
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

fn parse_args() -> (usize, u64) {
    let mut count = 10_000_usize;
    let mut hold_secs = 0_u64;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--count" => {
                if let Some(value) = args.next()
                    && let Ok(parsed) = value.parse()
                {
                    count = parsed;
                }
            }
            "--hold" => {
                if let Some(value) = args.next()
                    && let Ok(parsed) = value.parse()
                {
                    hold_secs = parsed;
                }
            }
            _ => {}
        }
    }
    (count, hold_secs)
}

fn main() -> ExitCode {
    let (count, hold_secs) = parse_args();
    let result = if hold_secs > 0 {
        hold(count, hold_secs)
    } else {
        measure(count)
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("zelo stress error: {error}");
            ExitCode::FAILURE
        }
    }
}

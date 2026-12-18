//! A13: `bench_app` rejects targets that fail terminally instead of
//! producing a normal-looking timing report.

use zelo_core::{Arena, Key, Modifiers, Point, Size};
use zelo_cpu::SurfaceBuffer;
use zelo_harness::{Agent, BenchOptions, HarnessError, HarnessTarget, bench_app};

/// Fake target that never fails frames, but reports a terminal failure.
struct FailingTarget {
    frame_index: usize,
    fault: Option<(usize, bool)>,
    arena: Arena,
    surface: SurfaceBuffer,
    failure: &'static str,
}

impl FailingTarget {
    fn new(failure: &'static str) -> Self {
        Self {
            frame_index: 0,
            fault: None,
            arena: Arena::new(),
            surface: SurfaceBuffer::new(4, 4),
            failure,
        }
    }
}

impl HarnessTarget for FailingTarget {
    fn pointer_move(&mut self, _position: Point) {}
    fn pointer_down(&mut self, _position: Point) {}
    fn pointer_up(&mut self, _position: Point) {}
    fn scroll(&mut self, _delta_x: f32, _delta_y: f32) {}
    fn key(&mut self, _key: Key, _modifiers: Modifiers) {}
    fn text(&mut self, _text: &str) {}
    fn resize(&mut self, _size: Size, _scale_factor: f32) {}
    fn set_scale_factor(&mut self, _scale_factor: f32) {}
    fn frame(&mut self) -> bool {
        self.frame_index += 1;
        self.failure == "never settles"
    }
    fn arena(&self) -> &Arena {
        &self.arena
    }
    fn surface(&self) -> &SurfaceBuffer {
        &self.surface
    }
    fn settle(&mut self) {}
    fn terminal_frame_error(&self) -> Option<String> {
        (self.fault.is_none() || self.fault == Some((self.frame_index, true)))
            .then(|| self.failure.to_owned())
    }
    fn last_error(&self) -> Option<&str> {
        (self.fault == Some((self.frame_index, false))).then_some(self.failure)
    }
}

fn options() -> BenchOptions {
    BenchOptions {
        hover_samples: 2,
        scroll_steps: 2,
        idle_frames: 2,
        ..BenchOptions::new()
    }
}

#[test]
fn bench_rejects_terminal_layout_and_render_failure() {
    for failure in ["layout recovery exhausted", "render recovery exhausted"] {
        let result = bench_app(
            |opts| Agent::new(FailingTarget::new(failure), opts.dpr),
            &options(),
        );
        assert!(
            matches!(result, Err(HarnessError::RuntimeFailure(_))),
            "{failure} must be rejected, got {result:?}"
        );
        if let Err(HarnessError::RuntimeFailure(message)) = result {
            assert!(
                message.contains(failure),
                "failure message preserved: {message}"
            );
        }
    }
}

fn transient(frame: usize, terminal: bool, message: &'static str) {
    let result = bench_app(
        |opts| {
            let mut target = FailingTarget::new(message);
            target.fault = Some((frame, terminal));
            Agent::new(target, opts.dpr)
        },
        &options(),
    );
    assert!(
        matches!(&result, Err(HarnessError::RuntimeFailure(e)) if e == message),
        "{result:?}"
    );
}

#[test]
fn bench_rejects_recovered_render_failure() {
    transient(1, false, "render failed during resize");
}

#[test]
fn bench_rejects_transient_hover_layout_failure() {
    transient(11, false, "hover layout failed");
}

#[test]
fn bench_rejects_failure_cleared_before_phase_end() {
    transient(11, true, "hover recovery exhausted");
}

#[test]
fn bench_rejects_unsettled_target() {
    let result = bench_app(
        |opts| {
            let mut target = FailingTarget::new("never settles");
            target.fault = Some((0, false));
            Agent::new(target, opts.dpr)
        },
        &options(),
    );
    assert!(matches!(
        result,
        Err(HarnessError::QuiescenceTimeout { .. })
    ));
}

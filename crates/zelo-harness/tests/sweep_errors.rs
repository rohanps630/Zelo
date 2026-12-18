//! A03: the sweep records the first pipeline error across resize and every
//! settle frame, even when a later frame recovers and clears `last_error`.

use std::cell::Cell;
use std::rc::Rc;

use zelo_core::{Arena, Key, Modifiers, Point, Size};
use zelo_cpu::SurfaceBuffer;
use zelo_harness::{Agent, HarnessTarget, ViewportSpec};

/// Fake target whose `frame()` raises one error and then clears it, like
/// the real runtime recovering on the next frame.
struct TransientTarget {
    arena: Arena,
    surface: SurfaceBuffer,
    frame_count: Rc<Cell<u32>>,
    error: String,
}

impl TransientTarget {
    fn new(frame_count: Rc<Cell<u32>>, error: &str) -> Self {
        Self {
            arena: Arena::new(),
            surface: SurfaceBuffer::new(4, 4),
            frame_count,
            error: error.to_owned(),
        }
    }
}

impl HarnessTarget for TransientTarget {
    fn pointer_move(&mut self, _position: Point) {}
    fn pointer_down(&mut self, _position: Point) {}
    fn pointer_up(&mut self, _position: Point) {}
    fn scroll(&mut self, _delta_x: f32, _delta_y: f32) {}
    fn key(&mut self, _key: Key, _modifiers: Modifiers) {}
    fn text(&mut self, _text: &str) {}
    fn resize(&mut self, _size: Size, _scale_factor: f32) {}
    fn set_scale_factor(&mut self, _scale_factor: f32) {}

    fn frame(&mut self) -> bool {
        let count = self.frame_count.get();
        self.frame_count.set(count + 1);
        false
    }

    fn arena(&self) -> &Arena {
        &self.arena
    }

    fn surface(&self) -> &SurfaceBuffer {
        &self.surface
    }

    fn settle(&mut self) {}

    /// Error on the first frame only; later frames recover.
    fn last_error(&self) -> Option<&str> {
        (self.frame_count.get() == 1).then_some(self.error.as_str())
    }
}

fn sweep_transient(error: &str) -> Result<zelo_harness::SweepReport, Box<dyn std::error::Error>> {
    let spec = ViewportSpec::new("cell", Size::new(64.0, 64.0), 1.0);
    let frames = Rc::new(Cell::new(0));
    Ok(zelo_harness::sweep(
        |_spec| Agent::new(TransientTarget::new(Rc::clone(&frames), error), 1.0),
        std::slice::from_ref(&spec),
        3,
    )?)
}

#[test]
fn sweep_preserves_transient_layout_failure() -> Result<(), Box<dyn std::error::Error>> {
    let report = sweep_transient("layout failure on frame one")?;
    assert_eq!(report.frame_errors, 1, "transient error must be counted");
    assert!(
        report
            .first_frame_error
            .as_deref()
            .is_some_and(|error| error.contains("layout failure")),
        "first error preserved: {:?}",
        report.first_frame_error
    );
    assert_eq!(
        report.results[0].frame_error.as_deref(),
        Some("layout failure on frame one")
    );
    Ok(())
}

#[test]
fn sweep_preserves_transient_render_failure() -> Result<(), Box<dyn std::error::Error>> {
    let report = sweep_transient("render failure on frame one")?;
    assert_eq!(report.frame_errors, 1);
    assert!(
        report.results[0]
            .frame_error
            .as_deref()
            .is_some_and(|error| error.contains("render failure")),
        "per-cell error preserved: {:?}",
        report.results[0].frame_error
    );
    Ok(())
}

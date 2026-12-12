//! Sweep viewport contract (V6-18): `sweep_items` must apply the spec's
//! size/scale to the agent instead of trusting the factory to build it
//! that way. A factory that ignores the spec must still be resized.

use std::cell::RefCell;
use std::rc::Rc;

use zelo_core::{Arena, Key, Modifiers, Point, Size};
use zelo_cpu::SurfaceBuffer;
use zelo_harness::{Agent, HarnessTarget, ViewportSpec};

type ResizeLog = Rc<RefCell<Vec<(Size, f32)>>>;

/// Minimal fake target: empty arena/surface, records every `resize`.
struct FakeTarget {
    arena: Arena,
    surface: SurfaceBuffer,
    resizes: ResizeLog,
}

impl FakeTarget {
    fn new(resizes: ResizeLog) -> Self {
        Self {
            arena: Arena::new(),
            surface: SurfaceBuffer::new(64, 64),
            resizes,
        }
    }
}

impl HarnessTarget for FakeTarget {
    fn pointer_move(&mut self, _position: Point) {}
    fn pointer_down(&mut self, _position: Point) {}
    fn pointer_up(&mut self, _position: Point) {}
    fn scroll(&mut self, _delta_x: f32, _delta_y: f32) {}
    fn key(&mut self, _key: Key, _modifiers: Modifiers) {}
    fn text(&mut self, _text: &str) {}

    fn resize(&mut self, size: Size, scale_factor: f32) {
        self.resizes.borrow_mut().push((size, scale_factor));
    }

    fn set_scale_factor(&mut self, _scale_factor: f32) {}

    fn frame(&mut self) -> bool {
        false
    }

    fn arena(&self) -> &Arena {
        &self.arena
    }

    fn surface(&self) -> &SurfaceBuffer {
        &self.surface
    }

    fn settle(&mut self) {}
}

#[test]
fn sweep_resizes_an_agent_that_ignores_the_spec() -> Result<(), Box<dyn std::error::Error>> {
    let resizes: ResizeLog = Rc::new(RefCell::new(Vec::new()));
    let spec = ViewportSpec::new("spec", Size::new(640.0, 480.0), 2.0);
    let recorded = Rc::clone(&resizes);
    // The factory ignores the spec entirely: always a 1.0-scale fake.
    let report = zelo_harness::sweep_items(
        std::slice::from_ref(&spec),
        move |_item| Agent::new(FakeTarget::new(Rc::clone(&recorded)), 1.0),
        |item| *item,
        2,
    )?;
    assert_eq!(report.results.len(), 1);
    assert_eq!(
        resizes.borrow().as_slice(),
        [(Size::new(640.0, 480.0), 2.0_f32)],
        "sweep must resize the agent to the spec size/scale"
    );
    Ok(())
}

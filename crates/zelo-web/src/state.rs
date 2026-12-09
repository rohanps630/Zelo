//! Shared web state: the runtime + presenter pair, frame scheduling, and
//! canvas sizing.

use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_time::Instant;
use zelo::app::{App, Runtime};
use zelo_core::{Rect, Size};

use crate::presenter::{CanvasPresenter, js_err, log_error};

/// Hard cap on canvas backing-store dimensions (hostile CSS/DPR guard).
pub(super) const MAX_CANVAS_DIM: u32 = 16384;

/// Clamped physical canvas size for a CSS size at `dpr`, or `None` if the
/// result would be non-finite or exceed [`MAX_CANVAS_DIM`].
pub(super) fn physical_dims(client_w: f32, client_h: f32, dpr: f32) -> Option<(u32, u32)> {
    let w = client_w * dpr;
    let h = client_h * dpr;
    if !w.is_finite() || !h.is_finite() || w > MAX_CANVAS_DIM as f32 || h > MAX_CANVAS_DIM as f32 {
        return None;
    }
    Some((w.max(1.0) as u32, h.max(1.0) as u32))
}

pub(crate) struct WebState<A: App> {
    pub(super) runtime: Runtime<A>,
    pub(super) presenter: CanvasPresenter,
    pub(super) window: web_sys::Window,
    pub(super) last_tick: Instant,
    pub(super) frame_callback: Option<Rc<Closure<dyn FnMut()>>>,
}

impl<A: App> WebState<A> {
    fn physical_size(&self) -> (u32, u32) {
        (
            self.presenter.canvas().width().clamp(1, MAX_CANVAS_DIM),
            self.presenter.canvas().height().clamp(1, MAX_CANVAS_DIM),
        )
    }

    pub(super) fn wants_more_frames(&self) -> bool {
        self.runtime.wants_frame()
    }

    pub(super) fn frame(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick);
        self.last_tick = now;
        if self.runtime.next_timer_in().is_some() {
            let _ = self.runtime.advance_timers(dt);
        }
        let (width, height) = self.physical_size();
        let dt_secs = dt.as_secs_f32();
        self.runtime.frame_with_dt(width, height, dt_secs);
        if let Err(error) = self.present_dirty() {
            log_error("zelo-web present failed", &error);
        }
        if self.wants_more_frames() {
            self.schedule();
        }
    }

    fn present_dirty(&mut self) -> Result<(), String> {
        let dirty = self.runtime.last_dirty();
        if dirty.is_empty() {
            // Nothing repainted this frame: presenting again would only copy
            // the whole surface into JS for a no-op blit.
            return Ok(());
        }
        let scale = self.runtime.scale_factor().max(1.0);
        let surface = self.runtime.renderer().surface();
        // One cropped upload per coalesced region (the runtime coalesces
        // after every emit), so distant changes never upload the clean
        // span between them. Regions are disjoint, so no pixel uploads twice.
        for region in dirty.as_slice() {
            let Some(crop) = dirty_region(*region, scale) else {
                continue;
            };
            self.presenter.present(surface, Some(crop))?;
        }
        Ok(())
    }

    fn schedule(&mut self) {
        let Some(callback) = self.frame_callback.clone() else {
            return;
        };
        let function: &js_sys::Function = (*callback).as_ref().unchecked_ref();
        if let Err(error) = self.window.request_animation_frame(function) {
            log_error("zelo-web requestAnimationFrame failed", &js_err(error));
        }
    }
}

/// Physical dims to resize the backing store to, or `None` when it
/// already has exactly those dims. Distinct from "resize anyway":
/// assigning `canvas.width`/`height` — even the same value — clears the
/// canvas, and the ResizeObserver fires once on observe, so an
/// unconditional resize wipes the first presented frame and the runtime
/// (quiescent, nothing dirty) never repaints it.
pub(super) fn resized_canvas_dims(
    current_w: u32,
    current_h: u32,
    client_w: f32,
    client_h: f32,
    dpr: f32,
) -> Option<(u32, u32)> {
    let (w, h) = physical_dims(client_w, client_h, dpr)?;
    (w != current_w || h != current_h).then_some((w, h))
}

/// Re-sizes the canvas backing store and logical viewport to the element's
/// current CSS size at the window's DPR. Returns `true` when size applied.
pub(super) fn apply_canvas_size<A: App>(state: &mut WebState<A>) -> bool {
    let canvas = state.presenter.canvas().clone();
    let dpr = state.window.device_pixel_ratio().max(1.0) as f32;
    let client_w = canvas.client_width().max(1) as f32;
    let client_h = canvas.client_height().max(1) as f32;
    let size = Size::new(client_w, client_h);
    let dims = resized_canvas_dims(canvas.width(), canvas.height(), client_w, client_h, dpr);
    if dims.is_none() && state.runtime.viewport() == size && state.runtime.scale_factor() == dpr {
        return false;
    }
    if let Some((w, h)) = dims {
        canvas.set_width(w);
        canvas.set_height(h);
    }
    state.runtime.set_viewport(size, dpr);
    true
}

/// Physical-pixel dirty rect for a logical region at `scale` (floor origin,
/// ceil extent), clamped to non-negative origin and at least 1px extent.
pub(super) fn dirty_region(bounds: Rect, scale: f32) -> Option<(i32, i32, u32, u32)> {
    let scale = scale.max(1.0);
    if bounds.is_empty() || !bounds.x.is_finite() || !bounds.y.is_finite() {
        return None;
    }
    let x = (bounds.x * scale).floor() as i32;
    let y = (bounds.y * scale).floor() as i32;
    let w = (bounds.width * scale).ceil() as u32;
    let h = (bounds.height * scale).ceil() as u32;
    Some((x.max(0), y.max(0), w.max(1), h.max(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_canvas_dims_skip_the_resize_that_would_clear_it() {
        assert_eq!(resized_canvas_dims(800, 600, 800.0, 600.0, 1.0), None);
        assert_eq!(resized_canvas_dims(1600, 1200, 800.0, 600.0, 2.0), None);
        assert_eq!(
            resized_canvas_dims(800, 600, 400.0, 600.0, 1.0),
            Some((400, 600))
        );
        assert_eq!(resized_canvas_dims(800, 600, 800.0, 600.0, f32::NAN), None);
    }
}

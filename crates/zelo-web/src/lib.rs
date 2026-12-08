//! Opt-in WebAssembly backend: the CPU rasterizer presented on a 2D
//! `<canvas>`, with DOM pointer/wheel/keyboard bridging and a
//! `requestAnimationFrame` loop that only runs while the app wants frames.
//!
//! This crate is a leaf: desktop builds never compile it, and it pulls in no
//! windowing stack — `Runtime::handle_app_event` is the whole input seam.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use web_sys::Event;
use zelo::app::App;

mod mount;
mod presenter;
mod state;

pub use mount::mount;
pub use presenter::CanvasPresenter;
pub(crate) use state::WebState;

#[cfg(all(target_arch = "wasm32", feature = "catalog"))]
use zelo::catalog::Catalog;

/// Bundled SIL-OFL font (Inter; see `assets/Inter-OFL.txt`).
const INTER_FONT: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");
/// Canvas element id the harness page provides.
const CANVAS_ID: &str = "zelo-canvas";

/// Live web handle: keeps the runtime, listeners, and frame loop alive.
///
/// Mounting is once-per-page: listeners are never removed (there is no
/// unmount), and dropping the handle without forgetting it leaks the loop
/// by design — the closures keep the state alive. The catalog `start`
/// entry point forgets the handle for exactly this reason.
pub struct WebHandle<A: App> {
    state: Rc<RefCell<WebState<A>>>,
    listeners: Vec<Closure<dyn FnMut(Event)>>,
    /// Kept alive so canvas CSS resizes keep firing (see `mount`).
    resize_observer: Option<web_sys::ResizeObserver>,
}

impl<A: App> WebHandle<A> {
    /// True while the shared web state is still referenced by the page loop.
    #[must_use]
    pub fn is_alive(&self) -> bool {
        Rc::strong_count(&self.state) > 0 && !self.listeners.is_empty()
    }
}

impl<A: App> std::fmt::Debug for WebHandle<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebHandle")
            .field("resize_observer", &self.resize_observer.is_some())
            .finish_non_exhaustive()
    }
}

/// Browser entry point: mounts the component catalog on `#zelo-canvas`.
#[cfg(all(target_arch = "wasm32", feature = "catalog"))]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    match mount(Catalog::new()) {
        Ok(handle) => {
            // The handle owns the frame loop; forgetting it keeps the app
            // alive for the page's lifetime.
            std::mem::forget(handle);
        }
        Err(error) => {
            web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&error));
        }
    }
}

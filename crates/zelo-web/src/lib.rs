//! Opt-in WebAssembly backend: the CPU rasterizer presented on a 2D
//! `<canvas>`, with DOM pointer/wheel/keyboard bridging and a
//! `requestAnimationFrame` loop that only runs while the app wants frames.
//!
//! This crate is a leaf: desktop builds never compile it, and it pulls in no
//! windowing stack — `Runtime::handle_app_event` is the whole input seam.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use zelo::app::App;

mod access;
mod font_loader;
mod listeners;
mod mount;
mod presenter;
mod state;

pub use mount::mount;
pub use presenter::CanvasPresenter;
pub(crate) use state::WebState;

#[cfg(all(target_arch = "wasm32", feature = "catalog"))]
use zelo::catalog::Catalog;

/// Canvas element id the harness page provides.
const CANVAS_ID: &str = "zelo-canvas";

/// Live web handle: keeps the runtime, listeners, and frame loop alive.
///
/// Dropping the handle (or calling [`WebHandle::unmount`]) removes every
/// registered DOM listener, disconnects the `ResizeObserver`, and drops
/// the frame-loop state (T36b/c). The catalog `start` entry point
/// intentionally forgets its handle for the page's lifetime.
pub struct WebHandle<A: App> {
    // Held for lifetime only: the closures keep the state alive.
    _state: Rc<RefCell<WebState<A>>>,
    _listeners: listeners::MountListeners,
    /// Kept alive so canvas CSS resizes keep firing (see `mount`).
    resize_observer: Option<web_sys::ResizeObserver>,
    /// Owned ResizeObserver callback (T36c; was `mem::forget`-leaked).
    _resize_callback: Option<Closure<dyn FnMut(wasm_bindgen::JsValue, web_sys::ResizeObserver)>>,
}

impl<A: App> WebHandle<A> {
    /// Unmounts the app: removes all DOM listeners, disconnects the
    /// resize observer, and stops the frame loop (T36b). Consumes the
    /// handle; dropping it without calling this does the same.
    pub fn unmount(self) {
        // Drop runs the teardown below.
    }
}

impl<A: App> Drop for WebHandle<A> {
    fn drop(&mut self) {
        if let Some(observer) = &self.resize_observer {
            observer.disconnect();
        }
        self._listeners.remove_all();
        // resize_callback / _state drop with the fields: the closures'
        // captured state clones release the runtime and frame loop.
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

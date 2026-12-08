//! On-demand AccessKit publishing bridge with action forwarding to the app.

use std::sync::{Arc, Mutex};

#[cfg(not(target_arch = "wasm32"))]
use crate::PlatformWindow;

use accesskit::ActionRequest;
#[cfg(not(target_arch = "wasm32"))]
use accesskit::{ActionHandler, ActivationHandler, DeactivationHandler, TreeUpdate};
#[cfg(not(target_arch = "wasm32"))]
use accesskit_winit::Adapter;
#[cfg(not(target_arch = "wasm32"))]
use winit::event_loop::ActiveEventLoop;
#[cfg(not(target_arch = "wasm32"))]
use winit::window::Window;

/// Shared bridge between AccessKit callbacks (which run on platform threads)
/// and the window runner, so no `unsafe` and no panics are required.
#[derive(Debug, Default)]
pub struct AccessBridge {
    state: Mutex<BridgeState>,
}

#[derive(Debug, Default)]
struct BridgeState {
    wants_tree: bool,
    active: bool,
    actions: Vec<ActionRequest>,
}

impl AccessBridge {
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn with_state<R>(&self, f: impl FnOnce(&mut BridgeState) -> R) -> Option<R> {
        self.state.lock().ok().map(|mut guard| f(&mut guard))
    }

    /// True when assistive technology asked for a tree that has not been sent yet.
    #[must_use]
    pub fn wants_tree(&self) -> bool {
        self.with_state(|state| state.wants_tree).unwrap_or(false)
    }

    /// True once assistive technology activated the tree at least once.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.with_state(|state| state.active).unwrap_or(false)
    }

    /// Marks the requested tree as published until the next request.
    pub fn mark_published(&self) {
        let _ = self.with_state(|state| state.wants_tree = false);
    }

    /// Drains pending AccessKit action requests for the app to handle.
    #[must_use]
    pub fn take_actions(&self) -> Vec<ActionRequest> {
        self.with_state(|state| std::mem::take(&mut state.actions))
            .unwrap_or_default()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn request_tree(&self) {
        let _ = self.with_state(|state| {
            state.wants_tree = true;
            state.active = true;
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn push_action(&self, request: ActionRequest) {
        let _ = self.with_state(|state| state.actions.push(request));
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn deactivate(&self) {
        let _ = self.with_state(|state| state.active = false);
    }
}

#[derive(Debug)]
#[cfg(not(target_arch = "wasm32"))]
struct Activation {
    bridge: Arc<AccessBridge>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        // Publishing happens on the next presented frame from the live app state.
        self.bridge.request_tree();
        None
    }
}

#[derive(Debug)]
#[cfg(not(target_arch = "wasm32"))]
struct Actions {
    bridge: Arc<AccessBridge>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        self.bridge.push_action(request);
    }
}

#[derive(Debug)]
#[cfg(not(target_arch = "wasm32"))]
struct Deactivation {
    bridge: Arc<AccessBridge>,
}

#[cfg(not(target_arch = "wasm32"))]
impl DeactivationHandler for Deactivation {
    fn deactivate_accessibility(&mut self) {
        self.bridge.deactivate();
    }
}

/// Creates the AccessKit adapter for `window`.
///
/// The caller must create the window invisible, because the platform adapter
/// must attach before the window is first shown.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn create_adapter(
    event_loop: &ActiveEventLoop,
    window: &Window,
    bridge: &Arc<AccessBridge>,
) -> Adapter {
    Adapter::with_direct_handlers(
        event_loop,
        window,
        Activation {
            bridge: Arc::clone(bridge),
        },
        Actions {
            bridge: Arc::clone(bridge),
        },
        Deactivation {
            bridge: Arc::clone(bridge),
        },
    )
}

#[cfg(not(target_arch = "wasm32"))]
impl<A: crate::PlatformApp> crate::winit_backend::WinitRunner<A> {
    pub(crate) fn publish_access(&mut self) {
        let Some(adapter) = self.access.as_mut() else {
            return;
        };
        if !self.bridge.wants_tree() && !self.bridge.is_active() {
            return;
        }
        let scale = self
            .active
            .as_ref()
            .map_or(1.0_f32, PlatformWindow::scale_factor);
        let Some(update) = self.app.access_tree(scale) else {
            return;
        };
        adapter.update_if_active(move || update);
        self.bridge.mark_published();
    }

    pub(crate) fn drain_access_actions(&mut self) -> bool {
        let mut redraw = false;
        for request in self.bridge.take_actions() {
            redraw |= self.app.on_access_action(request);
        }
        redraw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_tracks_tree_requests_and_is_poison_safe() {
        let bridge = AccessBridge::new();
        assert!(!bridge.wants_tree());
        assert!(!bridge.is_active());

        bridge.request_tree();
        assert!(bridge.wants_tree());
        assert!(bridge.is_active());

        bridge.mark_published();
        assert!(!bridge.wants_tree());
        bridge.deactivate();
        assert!(!bridge.is_active());
        assert!(bridge.take_actions().is_empty());
    }
}

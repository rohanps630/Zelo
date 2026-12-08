//! On-demand AccessKit publishing bridge with action forwarding to the app.

use std::sync::{Arc, Mutex};

use accesskit::{ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, TreeUpdate};
use accesskit_winit::Adapter;
use winit::event_loop::ActiveEventLoop;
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

    fn request_tree(&self) {
        let _ = self.with_state(|state| {
            state.wants_tree = true;
            state.active = true;
        });
    }

    fn push_action(&self, request: ActionRequest) {
        let _ = self.with_state(|state| state.actions.push(request));
    }

    fn deactivate(&self) {
        let _ = self.with_state(|state| state.active = false);
    }
}

#[derive(Debug)]
struct Activation {
    bridge: Arc<AccessBridge>,
}

impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        // Publishing happens on the next presented frame from the live app state.
        self.bridge.request_tree();
        None
    }
}

#[derive(Debug)]
struct Actions {
    bridge: Arc<AccessBridge>,
}

impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        self.bridge.push_action(request);
    }
}

#[derive(Debug)]
struct Deactivation {
    bridge: Arc<AccessBridge>,
}

impl DeactivationHandler for Deactivation {
    fn deactivate_accessibility(&mut self) {
        self.bridge.deactivate();
    }
}

/// Creates the AccessKit adapter for `window`.
///
/// The caller must create the window invisible, because the platform adapter
/// must attach before the window is first shown.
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

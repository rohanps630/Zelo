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
///
/// Phase 6 wake path: an activation (or an action) arriving on an idle
/// window only set `wants_tree` and returned `None`, and the runner —
/// parked in `ControlFlow::Wait` — never woke to publish, so a fresh
/// client saw window chrome only (6 elements) until the user pressed a
/// key. The bridge now carries a wake callback (the runner installs an
/// `EventLoopProxy::send_event`): `request_tree`/`push_action` queue
/// their work, release the lock, then wake the loop, and the runner's
/// `user_event` publishes the current retained tree. The request stays
/// queued (`wants_tree`, `frame_presented == false`) until the first
/// content frame has been presented, so a client connecting during
/// startup receives the laid-out tree from that first frame instead of
/// an empty-bounds snapshot.
pub struct AccessBridge {
    state: Mutex<BridgeState>,
    waker: Mutex<Option<crate::WakeCallback>>,
}

impl std::fmt::Debug for AccessBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccessBridge").finish_non_exhaustive()
    }
}

impl Default for AccessBridge {
    fn default() -> Self {
        Self {
            state: Mutex::new(BridgeState::default()),
            waker: Mutex::new(None),
        }
    }
}

#[derive(Debug, Default)]
struct BridgeState {
    wants_tree: bool,
    active: bool,
    /// A content frame has been presented at least once; publishing
    /// before that would snapshot an unlaid-out arena.
    frame_presented: bool,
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

    /// Installs the thread-safe callback that wakes a sleeping event loop
    /// (the runner passes its `EventLoopProxy` sender).
    pub fn set_waker(&self, waker: crate::WakeCallback) {
        if let Ok(mut slot) = self.waker.lock() {
            *slot = Some(waker);
        }
    }

    // Only the native runner wakes the loop; wasm has no sleeping loop.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn wake(&self) {
        let waker = self.waker.lock().ok().and_then(|slot| slot.clone());
        if let Some(waker) = waker {
            waker();
        }
    }

    /// True when assistive technology asked for a tree that has not been sent yet.
    #[must_use]
    pub fn wants_tree(&self) -> bool {
        self.with_state(|state| state.wants_tree).unwrap_or(false)
    }

    /// True once the runner has presented a first content frame; a queued
    /// tree request must not be published before this lands.
    #[must_use]
    pub fn has_frame_presented(&self) -> bool {
        self.with_state(|state| state.frame_presented)
            .unwrap_or(false)
    }

    /// Records that a content frame reached the screen, releasing any
    /// tree request queued during startup.
    pub fn mark_frame_presented(&self) {
        let _ = self.with_state(|state| state.frame_presented = true);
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
        // Wake after releasing the lock: the callback posts a user event
        // to the (possibly idle) loop, whose handler publishes once a
        // frame has been presented.
        self.wake();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn push_action(&self, request: ActionRequest) {
        let _ = self.with_state(|state| state.actions.push(request));
        self.wake();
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
        // No synchronous build here: this callback runs inside the
        // platform AX query and cannot reach the retained arena. Queue +
        // wake instead; the runner publishes the full current tree (or,
        // during startup, right after the first presented frame).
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
        // Never snapshot an unlaid-out arena: a request queued before the
        // first presented frame stays queued and this same call succeeds
        // from the first `RedrawRequested` publish.
        if !self.bridge.has_frame_presented() {
            return;
        }
        // F07: never publish accessibility state from a failed frame.
        if !self.app.frame_committed() {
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

    #[test]
    fn tree_and_action_requests_wake_the_loop_exactly_once_each() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let bridge = AccessBridge::new();
        let wakes = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&wakes);
        bridge.set_waker(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }));

        bridge.request_tree();
        assert_eq!(wakes.load(Ordering::SeqCst), 1, "activation wakes the loop");

        bridge.push_action(ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: accesskit::NodeId(7),
            data: None,
        });
        assert_eq!(
            wakes.load(Ordering::SeqCst),
            2,
            "an AX action wakes the loop"
        );
        assert_eq!(bridge.take_actions().len(), 1);

        // Bookkeeping alone never wakes: only new platform work does.
        bridge.mark_published();
        bridge.deactivate();
        bridge.mark_frame_presented();
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn request_before_the_first_frame_stays_queued_until_presented() {
        let bridge = AccessBridge::new();
        assert!(!bridge.has_frame_presented());

        bridge.request_tree();
        assert!(bridge.wants_tree(), "the request is queued, not dropped");
        assert!(
            !bridge.has_frame_presented(),
            "no frame yet: publishing now would snapshot empty bounds"
        );

        bridge.mark_frame_presented();
        assert!(bridge.has_frame_presented());
        assert!(
            bridge.wants_tree(),
            "presentation releases the queued request"
        );

        bridge.mark_published();
        assert!(!bridge.wants_tree());
        assert!(
            bridge.has_frame_presented(),
            "later requests publish immediately"
        );
    }
}

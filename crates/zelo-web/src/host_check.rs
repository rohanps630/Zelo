//! Minimal host app for the browser checklist steps that need a
//! retained handle (steps 10/11/16 in `docs/WEB_CHECKLIST.md`): the
//! catalog `start` forgets its handle for the page's lifetime, so
//! unmount cannot be exercised there. This module (`host-check`
//! feature, off by default, never combined with `catalog`) mounts a
//! one-button app — the button covers the whole canvas and its label
//! is the click count (`count N`), so a scripted page can drive it
//! through the mirror or through canvas pointer coordinates and read
//! the result back from the mirror label. `zeloUnmount` (exported to
//! JS) unmounts for real: listeners removed, observer disconnected,
//! mirror container dropped with the state.

use std::cell::RefCell;

use wasm_bindgen::prelude::wasm_bindgen;
use zelo::app::{App, Cx, Update};
use zelo::prelude::*;

use crate::{WebHandle, mount};

/// The one action the host app handles.
const CLICK: ActionId = ActionId::new("host-check.click");

#[derive(Default)]
struct HostApp {
    clicks: u32,
}

impl App for HostApp {
    fn theme(&self) -> Theme {
        Theme::dark()
    }

    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        // Oversized on purpose: the button covers the canvas at any
        // viewport/DPR, so canvas-coordinate clicks always land on it.
        col().key("root").child(
            button_auto(
                &theme,
                &format!("count {}", self.clicks),
                ButtonVariant::Primary,
                true,
            )
            .action(CLICK)
            .w(10000.0)
            .h(10000.0),
        )
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        if action == CLICK {
            self.clicks = self.clicks.saturating_add(1);
            Update::Rebuild
        } else {
            Update::None
        }
    }

    fn background(&self) -> Color {
        Theme::dark().bg
    }
}

thread_local! {
    /// The retained handle, taken by [`unmount_host`].
    static HANDLE: RefCell<Option<WebHandle<HostApp>>> = const { RefCell::new(None) };
}

/// Mounts the host app on `#zelo-canvas` and retains its handle.
#[wasm_bindgen(start)]
pub fn start() {
    match mount(HostApp::default()) {
        Ok(handle) => {
            HANDLE.with(|slot| {
                *slot.borrow_mut() = Some(handle);
            });
        }
        Err(error) => {
            web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&error));
        }
    }
}

/// Unmounts the host app (drops the handle): every DOM listener is
/// removed, the resize observer disconnects, and the mirror goes.
#[wasm_bindgen(js_name = "zeloUnmount")]
pub fn unmount_host() {
    HANDLE.with(|slot| {
        if let Some(handle) = slot.borrow_mut().take() {
            handle.unmount();
        }
    });
}

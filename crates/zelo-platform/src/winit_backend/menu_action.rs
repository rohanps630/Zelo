//! Pure decision for whether a native menu action should exit the
//! event loop, extracted from `present.rs` so the close-veto path is
//! testable without a window.

/// Returns `Some(exit)` for the window commands that may end the app
/// (`"window.quit"` / `"window.close"`), where `exit` is the result of
/// `allow_close` — callers pass the app's veto-able
/// `PlatformEvent::CloseRequested` handler. Returns `None` for every
/// other action, without invoking `allow_close`.
pub(super) fn menu_requests_exit(name: &str, allow_close: impl FnOnce() -> bool) -> Option<bool> {
    match name {
        "window.quit" | "window.close" => Some(allow_close()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "menu_action_tests.rs"]
mod tests;

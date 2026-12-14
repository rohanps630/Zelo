//! Host-run tests for [`super::menu_requests_exit`].
//!
//! Regression proof for the Cmd+Q veto defect: `"window.quit"` used to
//! exit the loop unconditionally, so an app vetoing
//! `PlatformEvent::CloseRequested` (e.g. unsaved changes) was quit
//! anyway. If quit again ignores `allow_close`, the veto test fails —
//! the falsifier. Quit must route exactly like close.

use super::menu_requests_exit;

#[test]
fn quit_vetoed_by_app_does_not_exit() {
    assert_eq!(
        menu_requests_exit("window.quit", || false),
        Some(false),
        "a vetoing app must not be quit by Cmd+Q"
    );
}

#[test]
fn quit_allowed_by_app_exits() {
    assert_eq!(menu_requests_exit("window.quit", || true), Some(true));
}

#[test]
fn close_vetoed_by_app_does_not_exit() {
    assert_eq!(menu_requests_exit("window.close", || false), Some(false));
}

#[test]
fn close_allowed_by_app_exits() {
    assert_eq!(menu_requests_exit("window.close", || true), Some(true));
}

#[test]
fn other_actions_do_not_consult_allow_close() {
    // The closure must not run for non-exit actions: apps should not
    // receive a spurious CloseRequested for e.g. Minimize.
    let consulted = std::cell::Cell::new(false);
    assert_eq!(
        menu_requests_exit("window.minimize", || {
            consulted.set(true);
            true
        }),
        None
    );
    assert!(!consulted.get(), "allow_close must not run for minimize");
    assert_eq!(menu_requests_exit("window.zoom", || true), None);
    assert_eq!(menu_requests_exit("edit.undo", || true), None);
}

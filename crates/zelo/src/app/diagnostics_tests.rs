//! D14/D16: the runtime keeps a per-frame diagnostics list (deduplicated,
//! capped) and hands each new entry to `App::on_diagnostic` after the frame.
//!
//! These live in-crate because the interesting cases (several notes in one
//! frame, the 64-entry cap, delivery timing) are runtime internals; the public
//! surface is covered by `Runtime::diagnostics()`.

use zelo_core::{Diagnostic, Size};
use zelo_kit::{El, col, text};

use super::{App, Cx, Runtime};

struct HookApp {
    in_view: bool,
    calls: Vec<&'static str>,
    hook_during_view: bool,
    duplicate_keys: bool,
}

impl HookApp {
    fn new() -> Self {
        Self {
            in_view: false,
            calls: Vec::new(),
            hook_during_view: false,
            duplicate_keys: false,
        }
    }
}

impl App for HookApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        self.in_view = true;
        let mut root = col().key("root");
        if self.duplicate_keys {
            root = root
                .child(text("first").key("dup"))
                .child(text("second").key("dup"));
        }
        self.in_view = false;
        root
    }

    fn on_diagnostic(&mut self, diagnostic: &Diagnostic, _cx: &mut Cx<'_>) {
        if self.in_view {
            self.hook_during_view = true;
        }
        self.calls.push(diagnostic.code);
    }
}

#[test]
fn two_notes_in_one_frame_both_appear_and_last_error_is_the_newer() {
    let mut rt = Runtime::new(HookApp::new(), Size::new(200.0, 150.0));
    rt.note_once("alpha", "alpha: first problem".to_owned());
    rt.note_once("beta", "beta: second problem".to_owned());

    assert_eq!(rt.diagnostics().len(), 2, "both notes are kept");
    assert_eq!(rt.diagnostics()[0].code, "ZELO-014");
    assert_eq!(rt.last_error(), Some("beta: second problem"));
}

#[test]
fn a_duplicate_note_is_recorded_once() {
    let mut rt = Runtime::new(HookApp::new(), Size::new(200.0, 150.0));
    rt.note_once("timer queue full", "timer queue full: dropped".to_owned());
    rt.note_once("timer queue full", "timer queue full: dropped".to_owned());

    assert_eq!(rt.diagnostics().len(), 1);
    assert_eq!(rt.last_error(), Some("timer queue full: dropped"));
}

#[test]
fn the_cap_drops_the_oldest_and_counts_the_drop() {
    let mut rt = Runtime::new(HookApp::new(), Size::new(200.0, 150.0));
    for index in 0..70 {
        rt.note_once(
            &format!("marker {index}"),
            format!("note {index}: cap check"),
        );
    }
    assert_eq!(rt.diagnostics().len(), 64, "the list is capped at 64");
    assert_eq!(
        rt.diagnostics_dropped(),
        6,
        "six oldest entries were dropped"
    );
    assert_eq!(
        rt.diagnostics()[0].message,
        "note 6: cap check",
        "the oldest survivors start after the dropped prefix"
    );
    assert_eq!(rt.diagnostics()[63].message, "note 69: cap check");
}

#[test]
fn on_diagnostic_is_called_once_per_new_entry_and_never_during_view() {
    let mut app = HookApp::new();
    app.duplicate_keys = true;
    let mut rt = Runtime::new(app, Size::new(200.0, 150.0));

    rt.frame(200, 150);
    assert_eq!(rt.diagnostics().len(), 1, "one duplicate-key report");
    assert_eq!(rt.app().calls.len(), 1, "delivered once, after the frame");
    assert_eq!(rt.app().calls[0], "ZELO-001");
    assert!(
        !rt.app().hook_during_view,
        "the hook runs after view, never inside it"
    );

    // A second delivery with no new entry delivers nothing.
    rt.deliver_diagnostics();
    assert_eq!(rt.app().calls.len(), 1);
}

#[test]
fn a_frame_reset_clears_the_list_like_last_error() {
    let mut rt = Runtime::new(HookApp::new(), Size::new(200.0, 150.0));
    rt.note_once("before", "before: a stale note".to_owned());
    assert_eq!(rt.diagnostics().len(), 1);
    rt.frame(200, 150);
    assert!(
        rt.diagnostics().is_empty(),
        "a clean frame starts with an empty list"
    );
    assert!(rt.last_error().is_none());
}

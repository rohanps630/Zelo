//! Every platform decision the catalog makes, in one place.
//!
//! Pages never see a `cfg`: shortcut labels, clipboard wording, and whether
//! the worker demo may spawn a thread all come from here, so the four
//! targets (macOS, Linux, Windows native; wasm browser) differ only in
//! these answers. The pure functions take their inputs explicitly so the
//! Mac and non-Mac branches are both unit-testable on any host.

/// How the worker demo runs its steps on this target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WorkerCapability {
    /// `std::thread::spawn` is available (native targets).
    Thread,
    /// Spawning panics (`wasm32-unknown-unknown`); drive steps with timers.
    Timers,
}

/// Worker capability for the target this build runs on.
#[must_use]
pub(super) const fn worker_capability() -> WorkerCapability {
    #[cfg(target_arch = "wasm32")]
    {
        WorkerCapability::Timers
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        WorkerCapability::Thread
    }
}

/// Whether the primary modifier is Cmd on this target at compile time.
/// True only on native macOS: on wasm `target_os` is never `macos`, even
/// in a Mac browser — the Catalog's `mac_primary` field is overwritten
/// in `init` from the keymap's runtime-probed primary.
#[must_use]
pub(super) const fn is_mac_primary() -> bool {
    #[cfg(target_os = "macos")]
    {
        true
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Shortcut text for one key under a primary-modifier choice:
/// `shortcut_text(true, "K")` is `"⌘K"`, `(false, "K")` is `"Ctrl+K"`.
#[must_use]
pub(super) fn shortcut_text(mac_primary: bool, key: &str) -> String {
    if mac_primary {
        format!("⌘{key}")
    } else {
        format!("Ctrl+{key}")
    }
}

/// The catalog's primary-shortcut hint for a single key (e.g. `"K"`),
/// under the runtime-resolved primary the Catalog captured from its
/// keymap in `init` (Cmd in a Mac browser, where the compile-time
/// answer would wrongly say Ctrl).
#[must_use]
pub(super) fn shortcut_hint(key: &str, mac_primary: bool) -> String {
    shortcut_text(mac_primary, key)
}

/// Label of the code panel's copy button. Where the async browser
/// clipboard is reachable it is real; only the in-memory fallback says
/// "(in-app)" instead of lying.
#[must_use]
pub(super) fn copy_label() -> &'static str {
    if clipboard_is_system() {
        "Copy code"
    } else {
        "Copy code (in-app)"
    }
}

/// Confirmation shown after Copy, naming the clipboard that got the text.
#[must_use]
pub(super) fn clipboard_note() -> &'static str {
    if clipboard_is_system() {
        "Copied to the system clipboard"
    } else {
        "Copied to the in-app clipboard (the browser clipboard is not reachable)"
    }
}

fn clipboard_is_system() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        zelo_platform::system_clipboard_available()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_text_covers_both_primary_modifiers() {
        assert_eq!(shortcut_text(true, "K"), "⌘K");
        assert_eq!(shortcut_text(false, "K"), "Ctrl+K");
        assert_eq!(shortcut_text(true, "["), "⌘[");
        assert_eq!(shortcut_text(false, "]"), "Ctrl+]");
    }

    #[test]
    fn copy_wording_matches_clipboard_reachability() {
        // Label and note must always agree about which clipboard got
        // the text; on native that is unconditionally the system one.
        assert_eq!(
            copy_label().contains("in-app"),
            clipboard_note().contains("in-app")
        );
        #[cfg(not(target_arch = "wasm32"))]
        {
            assert_eq!(copy_label(), "Copy code");
            assert!(clipboard_note().contains("system clipboard"));
        }
    }

    #[test]
    fn worker_capability_matches_the_target() {
        #[cfg(target_arch = "wasm32")]
        assert_eq!(worker_capability(), WorkerCapability::Timers);
        #[cfg(not(target_arch = "wasm32"))]
        assert_eq!(worker_capability(), WorkerCapability::Thread);
    }

    #[test]
    fn mac_primary_agrees_with_the_host_os() {
        assert_eq!(is_mac_primary(), cfg!(target_os = "macos"));
    }
}

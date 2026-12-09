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

/// Whether the primary modifier is Cmd on this target. True only on native
/// macOS: on wasm `target_os` is never `macos`, even in a Mac browser, so
/// the browser path asks [`is_mac_browser`] at runtime instead.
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

/// The catalog's primary-shortcut hint for a single key (e.g. `"K"`).
#[must_use]
pub(super) fn shortcut_hint(key: &str) -> String {
    shortcut_text(label_uses_mac_primary(), key)
}

/// Primary-modifier answer for labels on this target. NOTE: on wasm the
/// *keymap* still binds Ctrl (compile-time `cfg!(target_os)` in
/// `zelo-core`), so a Mac-browser label of ⌘K would lie about what works.
/// Until the keymap learns a runtime Mac answer (which needs a
/// browser-platform probe in `zelo-web`/`zelo-core` — recorded as a
/// finding, not done here), labels follow Ctrl on wasm. Native builds use
/// the compile-time OS.
#[must_use]
pub(super) const fn label_uses_mac_primary() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        // Referenced so native/wasm share one definition (and no
        // dead-code warning under `-D warnings` on wasm).
        let _ = is_mac_primary();
        false
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        is_mac_primary()
    }
}

/// Label of the code panel's copy button. On the web the platform
/// clipboard is in-memory only, so the label says so instead of lying.
#[must_use]
pub(super) const fn copy_label() -> &'static str {
    #[cfg(target_arch = "wasm32")]
    {
        "Copy code (in-app)"
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        "Copy code"
    }
}

/// Confirmation shown after Copy, naming the clipboard that got the text.
#[must_use]
pub(super) const fn clipboard_note() -> &'static str {
    #[cfg(target_arch = "wasm32")]
    {
        "Copied to the in-app clipboard (the browser clipboard is not reachable)"
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        "Copied to the system clipboard"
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
    fn copy_wording_never_claims_the_system_clipboard_on_wasm() {
        #[cfg(target_arch = "wasm32")]
        {
            assert!(copy_label().contains("in-app"));
            assert!(clipboard_note().contains("in-app"));
        }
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
        assert_eq!(
            label_uses_mac_primary(),
            cfg!(all(not(target_arch = "wasm32"), target_os = "macos"))
        );
    }
}

//! Native clipboard bridge backed by `arboard`, degrading cleanly when headless.

#[cfg(not(target_arch = "wasm32"))]
use arboard::Clipboard as Arboard;

use zelo_core::Modifiers;

use crate::PlatformError;

/// The primary accelerator for this runtime platform: Cmd where the
/// platform treats it as primary (native macOS; Mac browsers), Control
/// elsewhere.
#[must_use]
pub fn primary_modifier() -> Modifiers {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Modifiers::primary()
    }
    #[cfg(target_arch = "wasm32")]
    {
        primary_for_platform_string(&navigator_platform())
    }
}

/// Maps a `navigator.platform` string to a primary modifier. Pure so both
/// branches are testable on any host.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn primary_for_platform_string(platform: &str) -> Modifiers {
    if platform.contains("Mac") {
        Modifiers::META
    } else {
        Modifiers::CTRL
    }
}

/// Whether a real system clipboard is reachable (native: yes; web: only
/// in a secure context with the async Clipboard API present).
#[must_use]
pub fn system_clipboard_available() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
    #[cfg(target_arch = "wasm32")]
    {
        system_clipboard().is_some()
    }
}

/// `navigator.platform`, or empty outside a browser (falls back to Ctrl).
#[cfg(target_arch = "wasm32")]
fn navigator_platform() -> String {
    web_sys::window().map_or_else(String::new, |window| {
        window.navigator().platform().unwrap_or_default()
    })
}

/// The async Clipboard API object in a secure context, if present.
#[cfg(target_arch = "wasm32")]
fn system_clipboard() -> Option<web_sys::Clipboard> {
    let window = web_sys::window()?;
    if !window.is_secure_context() {
        return None;
    }
    Some(window.navigator().clipboard())
}

#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Debug for Clipboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Clipboard")
            .field("created", &self.inner.is_some())
            .field("failed", &self.failed)
            .finish()
    }
}

/// Lazily created system clipboard handle.
///
/// Construction never fails: a headless or sandboxed session simply reports
/// [`PlatformError::ClipboardUnavailable`] from `get`/`set` instead of panicking.
#[derive(Default)]
#[cfg(not(target_arch = "wasm32"))]
pub struct Clipboard {
    inner: Option<Arboard>,
    failed: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl Clipboard {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn handle(&mut self) -> Result<&mut Arboard, PlatformError> {
        if self.failed {
            return Err(PlatformError::ClipboardUnavailable(
                "clipboard backend unavailable".to_owned(),
            ));
        }
        if self.inner.is_none() {
            match Arboard::new() {
                Ok(clipboard) => self.inner = Some(clipboard),
                Err(err) => {
                    self.failed = true;
                    return Err(PlatformError::ClipboardUnavailable(err.to_string()));
                }
            }
        }
        self.inner.as_mut().ok_or_else(|| {
            PlatformError::ClipboardUnavailable("clipboard backend missing".to_owned())
        })
    }

    /// Reads the clipboard as text.
    pub fn get(&mut self) -> Result<String, PlatformError> {
        let clipboard = self.handle()?;
        clipboard
            .get_text()
            .map_err(|err| PlatformError::ClipboardUnavailable(err.to_string()))
    }

    /// Writes `text` to the clipboard.
    pub fn set(&mut self, text: &str) -> Result<(), PlatformError> {
        let clipboard = self.handle()?;
        clipboard
            .set_text(text.to_owned())
            .map_err(|err| PlatformError::ClipboardUnavailable(err.to_string()))
    }
}

/// Browser clipboard for the web target, backed by the async Clipboard
/// API (`navigator.clipboard`) where a secure context offers it, with an
/// in-memory cache as the synchronous face of it.
///
/// The platform `get`/`set` API is synchronous while the browser API is
/// promise-based, so: `set` updates the cache immediately and kicks off
/// `writeText`; `get` returns the cache and kicks off a `readText` that
/// refreshes it when it resolves. A paste right after copying *outside*
/// the app can therefore lag one read behind — the next `get` is exact.
/// Without the async API (insecure context) this degrades to the old
/// in-memory clipboard. Permission rejections are swallowed quietly:
/// the cache stays authoritative.
#[cfg(target_arch = "wasm32")]
#[derive(Debug, Default)]
pub struct Clipboard {
    cache: std::sync::Arc<std::sync::Mutex<String>>,
}

#[cfg(target_arch = "wasm32")]
impl Clipboard {
    #[must_use]
    pub fn new() -> Self {
        let clipboard = Self::default();
        clipboard.kick_read();
        clipboard
    }

    pub fn get(&mut self) -> Result<String, PlatformError> {
        self.kick_read();
        self.cache
            .lock()
            .map(|text| text.clone())
            .map_err(|_| PlatformError::ClipboardUnavailable("clipboard locked".to_owned()))
    }

    pub fn set(&mut self, text: &str) -> Result<(), PlatformError> {
        self.cache
            .lock()
            .map(|mut slot| *slot = text.to_owned())
            .map_err(|_| PlatformError::ClipboardUnavailable("clipboard locked".to_owned()))?;
        self.kick_write(text);
        Ok(())
    }

    fn kick_read(&self) {
        let Some(clipboard) = system_clipboard() else {
            return;
        };
        let promise = clipboard.read_text();
        let cache = std::sync::Arc::clone(&self.cache);
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(value) = wasm_bindgen_futures::JsFuture::from(promise).await
                && let Some(text) = value.as_string()
                && let Ok(mut slot) = cache.lock()
            {
                *slot = text;
            }
        });
    }

    fn kick_write(&self, text: &str) {
        let Some(clipboard) = system_clipboard() else {
            return;
        };
        let promise = clipboard.write_text(text);
        wasm_bindgen_futures::spawn_local(async move {
            // Fire-and-forget: the cache already holds the text, and a
            // rejected write (permissions lost) must not surface.
            let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_core::Modifiers;

    #[test]
    fn navigator_platform_string_selects_the_primary_modifier() {
        assert_eq!(
            primary_for_platform_string("MacIntel"),
            Modifiers::META,
            "Mac browsers use Cmd"
        );
        assert_eq!(primary_for_platform_string("MacARM64"), Modifiers::META);
        assert_eq!(primary_for_platform_string("Win32"), Modifiers::CTRL);
        assert_eq!(primary_for_platform_string("Linux x86_64"), Modifiers::CTRL);
        assert_eq!(primary_for_platform_string(""), Modifiers::CTRL);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_primary_matches_the_compile_time_const() {
        assert_eq!(primary_modifier(), Modifiers::primary());
        assert!(
            system_clipboard_available(),
            "native has a system clipboard"
        );
    }
}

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
    if !clipboard_reachable(window.is_secure_context(), true) {
        return None;
    }
    Some(window.navigator().clipboard())
}

/// Whether the browser clipboard can be driven: secure context *and*
/// API present. Pure so the matrix is testable on any host.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn clipboard_reachable(secure_context: bool, has_api: bool) -> bool {
    secure_context && has_api
}

/// Cap on cached clipboard text (bytes): enough for any paste, bounded
/// against a hostile clipboard payload pinning memory.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) const MAX_CLIPBOARD_CACHE_BYTES: usize = 1024 * 1024;

/// The wasm clipboard's synchronous face: a capped text cache the async
/// reads refresh and `get` reads. Extracted so the semantics (set→get
/// round-trip, cap, one-read lag) are testable on the host.
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, Default)]
pub(crate) struct ClipboardCache {
    text: std::sync::Mutex<String>,
}

#[cfg(any(target_arch = "wasm32", test))]
impl ClipboardCache {
    pub(crate) fn get(&self) -> String {
        self.text
            .lock()
            .map(|slot| slot.clone())
            .unwrap_or_default()
    }

    pub(crate) fn set(&self, text: &str) {
        if let Ok(mut slot) = self.text.lock() {
            *slot = truncate_to_cap(text);
        }
    }
}

/// Truncates `text` to [`MAX_CLIPBOARD_CACHE_BYTES`] on a char boundary.
#[cfg(any(target_arch = "wasm32", test))]
fn truncate_to_cap(text: &str) -> String {
    if text.len() <= MAX_CLIPBOARD_CACHE_BYTES {
        return text.to_owned();
    }
    let mut end = MAX_CLIPBOARD_CACHE_BYTES;
    while !text.is_char_boundary(end) && end > 0 {
        end -= 1;
    }
    text[..end].to_owned()
}

/// Cooldown after a failed lazy init before the next attempt (T37f):
/// a transiently unavailable backend (sandbox warm-up, headless churn)
/// recovers on a later call instead of latching failed forever.
#[cfg(not(target_arch = "wasm32"))]
const INIT_RETRY_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(1);

/// Lazily-initialised handle with bounded retry (T37f). `now` is passed
/// in so tests drive the cooldown deterministically.
#[cfg(not(target_arch = "wasm32"))]
struct LazyHandle<T> {
    inner: Option<T>,
    failures: u32,
    retry_after: Option<std::time::Instant>,
}

#[cfg(not(target_arch = "wasm32"))]
impl<T> Default for LazyHandle<T> {
    fn default() -> Self {
        Self {
            inner: None,
            failures: 0,
            retry_after: None,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl<T> LazyHandle<T> {
    fn get_or_init(
        &mut self,
        init: impl FnOnce() -> Result<T, String>,
        now: std::time::Instant,
    ) -> Result<&mut T, String> {
        if self.inner.is_some() {
            return self
                .inner
                .as_mut()
                .ok_or("clipboard backend missing".to_owned());
        }
        if let Some(retry_after) = self.retry_after
            && now < retry_after
        {
            return Err("clipboard backend unavailable (retry pending)".to_owned());
        }
        match init() {
            Ok(handle) => {
                self.failures = 0;
                self.retry_after = None;
                self.inner = Some(handle);
                Ok(self.inner.as_mut().ok_or("clipboard backend missing")?)
            }
            Err(error) => {
                self.failures = self.failures.saturating_add(1);
                self.retry_after = Some(now + INIT_RETRY_COOLDOWN);
                Err(error)
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Debug for Clipboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Clipboard")
            .field("created", &self.inner.inner.is_some())
            .field("failures", &self.inner.failures)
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
    inner: LazyHandle<Arboard>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Clipboard {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn handle(&mut self) -> Result<&mut Arboard, PlatformError> {
        // Failed inits retry after a cooldown (T37f) instead of latching.
        self.inner
            .get_or_init(
                || Arboard::new().map_err(|err| err.to_string()),
                std::time::Instant::now(),
            )
            .map_err(PlatformError::ClipboardUnavailable)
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
    cache: std::sync::Arc<ClipboardCache>,
}

#[cfg(target_arch = "wasm32")]
impl Clipboard {
    #[must_use]
    pub fn new() -> Self {
        // Lazy: no read until the first get(), so merely constructing a
        // runtime never touches the user's clipboard.
        Self::default()
    }

    pub fn get(&mut self) -> Result<String, PlatformError> {
        self.kick_read();
        Ok(self.cache.get())
    }

    pub fn set(&mut self, text: &str) -> Result<(), PlatformError> {
        self.cache.set(text);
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
            {
                cache.set(&text);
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

    #[test]
    fn clipboard_cache_round_trips_and_caps() {
        let cache = ClipboardCache::default();
        assert_eq!(cache.get(), "", "starts empty");
        cache.set("hello");
        assert_eq!(cache.get(), "hello", "set then get round-trips");

        let big = "é".repeat(MAX_CLIPBOARD_CACHE_BYTES);
        cache.set(&big);
        let stored = cache.get();
        assert!(
            stored.len() <= MAX_CLIPBOARD_CACHE_BYTES,
            "cache is capped: {} bytes",
            stored.len()
        );
        assert!(
            stored.is_char_boundary(stored.len()),
            "cap lands on a boundary"
        );
    }

    #[test]
    fn clipboard_reachable_requires_secure_context_and_api() {
        assert!(clipboard_reachable(true, true));
        assert!(
            !clipboard_reachable(false, true),
            "insecure degrades to in-memory"
        );
        assert!(
            !clipboard_reachable(true, false),
            "no API degrades to in-memory"
        );
        assert!(!clipboard_reachable(false, false));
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

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn failed_init_retries_after_cooldown() {
        use std::cell::Cell;
        use std::time::{Duration, Instant};

        let mut handle: LazyHandle<String> = LazyHandle::default();
        let attempts = Cell::new(0_u32);
        let now = Instant::now();
        macro_rules! init {
            () => {{
                let n = attempts.get() + 1;
                attempts.set(n);
                if n == 1 {
                    Err("backend down".to_owned())
                } else {
                    Ok("ready".to_owned())
                }
            }};
        }
        // First attempt fails and arms the cooldown...
        assert!(handle.get_or_init(|| init!(), now).is_err());
        assert_eq!(attempts.get(), 1);
        // ...an immediate retry is refused WITHOUT re-calling init...
        assert!(handle.get_or_init(|| init!(), now).is_err());
        assert_eq!(attempts.get(), 1, "cooldown suppresses the retry");
        // ...and after the cooldown the retry succeeds (T37f).
        let later = now + Duration::from_secs(2);
        let value = handle.get_or_init(|| init!(), later);
        assert!(matches!(value, Ok(v) if v == "ready"));
        assert_eq!(attempts.get(), 2);
        assert_eq!(handle.failures, 0, "success resets the failure count");
    }
}

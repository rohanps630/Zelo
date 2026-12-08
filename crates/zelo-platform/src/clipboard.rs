//! Native clipboard bridge backed by `arboard`, degrading cleanly when headless.

#[cfg(not(target_arch = "wasm32"))]
use arboard::Clipboard as Arboard;

use crate::PlatformError;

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

/// In-memory clipboard for the web target: no OS clipboard exists there.
#[cfg(target_arch = "wasm32")]
#[derive(Debug, Default)]
pub struct Clipboard {
    text: std::sync::Mutex<String>,
}

#[cfg(target_arch = "wasm32")]
impl Clipboard {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&mut self) -> Result<String, PlatformError> {
        self.text
            .lock()
            .map(|text| text.clone())
            .map_err(|_| PlatformError::ClipboardUnavailable("clipboard locked".to_owned()))
    }

    pub fn set(&mut self, text: &str) -> Result<(), PlatformError> {
        self.text
            .lock()
            .map(|mut slot| *slot = text.to_owned())
            .map_err(|_| PlatformError::ClipboardUnavailable("clipboard locked".to_owned()))
    }
}

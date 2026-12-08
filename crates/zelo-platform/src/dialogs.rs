//! Native open/save file dialogs backed by `rfd`, never blocking a headless run.
//!
//! When a dialog *does* show it is synchronous: the call blocks the calling
//! (UI) thread until the user dismisses it, and no parent window is passed
//! (stacking/focus is the platform's default). The chosen path is returned
//! as data — the framework performs no file IO on it.

use std::path::PathBuf;

use crate::PlatformError;

/// True when no interactive desktop session is available (CI, headless shells).
#[must_use]
pub fn is_headless() -> bool {
    let forced = std::env::var_os("CI").is_some() || std::env::var_os("ZELO_HEADLESS").is_some();
    #[cfg(target_os = "macos")]
    {
        forced
    }
    #[cfg(not(target_os = "macos"))]
    {
        forced
            || (std::env::var_os("DISPLAY").is_none()
                && std::env::var_os("WAYLAND_DISPLAY").is_none())
    }
}

fn unavailable() -> PlatformError {
    #[cfg(target_arch = "wasm32")]
    {
        PlatformError::DialogUnavailable("no dialogs on web".to_owned())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        PlatformError::DialogUnavailable("no interactive desktop session".to_owned())
    }
}

/// Opens the native "open file" dialog, returning the chosen path.
pub fn open_file_dialog(title: &str) -> Result<Option<PathBuf>, PlatformError> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = title;
        Err(unavailable())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if is_headless() {
            Err(unavailable())
        } else {
            Ok(rfd::FileDialog::new().set_title(title).pick_file())
        }
    }
}

/// Opens the native "save file" dialog, returning the chosen path.
pub fn save_file_dialog(title: &str, file_name: &str) -> Result<Option<PathBuf>, PlatformError> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (title, file_name);
        Err(unavailable())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if is_headless() {
            Err(unavailable())
        } else {
            Ok(rfd::FileDialog::new()
                .set_title(title)
                .set_file_name(file_name)
                .save_file())
        }
    }
}

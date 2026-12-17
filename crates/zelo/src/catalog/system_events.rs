//! Phase 7 system-event handling for the catalog (extracted from
//! `events.rs` for the LOC ratchet): OS theme following (J6),
//! accessibility display options (J7), and the drag-and-drop cue +
//! consumer (J13). Returns `None` for events this is not responsible
//! for, leaving the main dispatch untouched.

use super::Catalog;
#[cfg(not(target_arch = "wasm32"))]
use super::rebuild_if;
use crate::app::{AppEvent, Update};

#[cfg(not(target_arch = "wasm32"))]
fn dropped_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

impl Catalog {
    /// Phase 8: wasm now has a `prefers-color-scheme` producer in the
    /// mount layer, so the ThemeChanged arm (J6) runs on every target.
    /// The remaining arms have no web producer (no a11y probe or drag
    /// listeners) and stay gated out there for the gz budget.
    pub(super) fn system_event(&mut self, event: &AppEvent) -> Option<Update> {
        match event {
            // J6: follow the OS theme until the user picks one explicitly.
            AppEvent::ThemeChanged(dark) => {
                if self.theme_override.is_none() && self.dark != *dark {
                    // PLANTED FAULT
                    self.dark = *dark;
                    Some(Update::Rebuild)
                } else {
                    Some(Update::None)
                }
            }
            #[cfg(target_arch = "wasm32")]
            _ => None,
            // J7: OS accessibility display options reshape the theme.
            #[cfg(not(target_arch = "wasm32"))]
            AppEvent::AccessibilityChanged(settings) => {
                let changed = self.display != *settings;
                self.display = *settings;
                Some(rebuild_if(changed))
            }
            // J13: drag-hover cue (toast) + dropped-file consumer.
            #[cfg(not(target_arch = "wasm32"))]
            AppEvent::HoveredFile(path) => {
                let changed = self.drop_hover.as_ref() != Some(path);
                self.drop_hover = Some(path.clone());
                if changed {
                    self.toast = Some(format!("Drop to open: {}", dropped_name(path)));
                }
                Some(rebuild_if(changed))
            }
            #[cfg(not(target_arch = "wasm32"))]
            AppEvent::HoveredFileCancelled => {
                self.drop_hover = None;
                let cleared = self
                    .toast
                    .as_ref()
                    .is_some_and(|t| t.starts_with("Drop to open:"));
                if cleared {
                    self.toast = None;
                }
                Some(rebuild_if(cleared))
            }
            #[cfg(not(target_arch = "wasm32"))]
            AppEvent::FileDropped(path) => {
                self.drop_hover = None;
                self.toast = Some(format!("Dropped: {}", dropped_name(path)));
                Some(Update::Rebuild)
            }
            #[cfg(not(target_arch = "wasm32"))]
            _ => None,
        }
    }
}

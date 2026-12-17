//! Native titlebar chrome and theme application (pure move from
//! `winit_backend.rs` for the per-file LOC ratchet).

use winit::dpi::LogicalSize;
#[cfg(target_os = "macos")]
use winit::platform::macos::WindowAttributesExtMacOS;
use winit::window::{Theme as WinitTheme, WindowAttributes};

use crate::{WindowChrome, WindowOptions, WindowTheme};

/// Applies the requested titlebar treatment and colour scheme at creation.
#[must_use]
pub(super) fn apply(mut attrs: WindowAttributes, options: &WindowOptions) -> WindowAttributes {
    // J9: enforce the minimum in the window manager, so too-small resizes
    // are rejected instead of clipping content.
    if let Some(min) = options.min_size {
        attrs = attrs.with_min_inner_size(LogicalSize::new(
            f64::from(min.width),
            f64::from(min.height),
        ));
    }
    #[cfg(target_os = "macos")]
    if let WindowChrome::UnifiedTitlebar { height: _ } = options.chrome {
        attrs = attrs
            .with_titlebar_transparent(true)
            .with_fullsize_content_view(true)
            .with_title_hidden(true);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = options.chrome;

    match options.theme {
        WindowTheme::Dark => attrs = attrs.with_theme(Some(WinitTheme::Dark)),
        WindowTheme::Light => attrs = attrs.with_theme(Some(WinitTheme::Light)),
        WindowTheme::System => {}
    }
    attrs
}

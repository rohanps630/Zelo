//! Pure physical-to-logical window geometry for the winit adapter.
//!
//! Extracted from `winit_backend.rs` so the resize/DPI mapping is
//! headless-testable without a window (Phase 9). The subtle case is
//! `ScaleFactorChanged`: during that callback `Window::inner_size()` is
//! still the *old* physical size on Windows/X11/Wayland (winit applies
//! the suggested new size only after the handler returns, then sends
//! `Resized`), while on macOS it already reflects the new backing scale
//! (logical frame × new scale). Dividing `inner_size()` by the new
//! scale therefore halves/doubles the logical size transiently on every
//! platform except macOS. The logical size is the invariant across a
//! pure scale change (winit's OS-suggested new physical size preserves
//! it, and Zelo never requests a different one via `InnerSizeWriter`),
//! so the backend tracks the last logical size it sent and reuses it;
//! the following `Resized` event then delivers the exact
//! physical/new-scale size.

use zelo_core::Size;

use crate::PlatformEvent;

/// Logical size corresponding to a physical pixel size at `scale_factor`.
#[must_use]
pub(super) fn logical_size(physical_width: u32, physical_height: u32, scale_factor: f32) -> Size {
    Size::new(
        physical_width as f32 / scale_factor,
        physical_height as f32 / scale_factor,
    )
}

/// The `Resized` platform event for a winit physical resize at the
/// window's current scale factor.
#[must_use]
pub(super) fn resized_event(
    physical_width: u32,
    physical_height: u32,
    scale_factor: f32,
) -> PlatformEvent {
    PlatformEvent::Resized {
        size: logical_size(physical_width, physical_height, scale_factor),
        scale_factor,
    }
}

/// The platform event for a winit scale-factor change (moving a window
/// between monitors, or an OS DPI change): the logical size is
/// preserved and only the scale factor is replaced — never combined
/// with a stale physical size. The exact size at the new scale arrives
/// with the `Resized` event winit sends next on every backend.
#[must_use]
pub(super) fn scale_factor_changed_event(
    previous_logical: Size,
    new_scale_factor: f32,
) -> PlatformEvent {
    PlatformEvent::Resized {
        size: previous_logical,
        scale_factor: new_scale_factor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resized(size: Size, scale_factor: f32) -> PlatformEvent {
        PlatformEvent::Resized { size, scale_factor }
    }

    #[test]
    fn logical_size_divides_physical_by_scale_at_fractional_dpr() {
        // The same 800×600 logical surface at each DPR a monitor move
        // can land on; no rounding drift back to a different logical size.
        assert_eq!(logical_size(800, 600, 1.0), Size::new(800.0, 600.0));
        assert_eq!(logical_size(1000, 750, 1.25), Size::new(800.0, 600.0));
        assert_eq!(logical_size(1200, 900, 1.5), Size::new(800.0, 600.0));
        assert_eq!(logical_size(1600, 1200, 2.0), Size::new(800.0, 600.0));
        // Odd physical sizes keep the exact fraction (paint-only snapping
        // handles physical rounding downstream; layout stays logical).
        assert_eq!(logical_size(801, 601, 2.0), Size::new(400.5, 300.5));
    }

    #[test]
    fn resized_event_carries_logical_size_and_current_scale() {
        assert_eq!(
            resized_event(1200, 900, 1.5),
            resized(Size::new(800.0, 600.0), 1.5)
        );
        assert_eq!(
            resized_event(1000, 750, 1.25),
            resized(Size::new(800.0, 600.0), 1.25)
        );
    }

    #[test]
    fn scale_factor_change_preserves_logical_size_at_fractional_dpr() {
        // Regression pin (Phase 9): the pre-fix mapping divided the
        // not-yet-resized inner size by the new scale, so a 1.0 → 2.0
        // monitor move transiently reported half the logical size.
        let logical = Size::new(800.0, 600.0);
        for new_scale in [1.25, 1.5, 2.0] {
            assert_eq!(
                scale_factor_changed_event(logical, new_scale),
                resized(logical, new_scale),
                "scale {new_scale} must replace the scale, not resize the surface"
            );
        }
        // And back down (2.0 → 1.0 must not double the surface either).
        assert_eq!(
            scale_factor_changed_event(logical, 1.0),
            resized(logical, 1.0)
        );
    }

    #[test]
    fn scale_changes_chain_without_stale_scale_or_size_drift() {
        // A window dragged across mixed-DPI monitors: each change
        // replaces the scale outright, and the logical size after the
        // chain is exactly where it started.
        let logical = Size::new(800.0, 600.0);
        let mut current = 1.0_f32;
        let mut size = logical;
        for new_scale in [1.25_f32, 1.5, 2.0, 1.5, 1.25, 1.0] {
            let event = scale_factor_changed_event(size, new_scale);
            assert!(
                matches!(event, PlatformEvent::Resized { .. }),
                "a scale change must map to a Resized event"
            );
            let PlatformEvent::Resized {
                size: next_size,
                scale_factor: next_scale,
            } = event
            else {
                return;
            };
            assert_eq!(next_scale, new_scale, "stale scale after change");
            assert_eq!(next_size, logical, "logical size drifted");
            current = next_scale;
            size = next_size;
        }
        assert_eq!(current, 1.0);
        assert_eq!(size, logical);
    }
}
